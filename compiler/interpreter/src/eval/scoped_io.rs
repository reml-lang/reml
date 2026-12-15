use super::*;
use crate::{TestIoBehavior, TestIoOperation};
use reml_runtime_core::audit::standard_io::{Event as IoAudit, LogMetadata, Severity};
use reml_text_core::utf8::{IncrementalDecoder, InvalidSequence, StreamError};
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, Read, Write};
use std::rc::Weak;

fn stdin_error(kind: &str, operation: &str, message: &str) -> MirValue {
    adt(
        "Err",
        vec![mir_io_error_record(kind, operation, None, message, mir_none())],
    )
}

pub(super) fn write_read_prefix(buffer: &MirStorage<Vec<MirValue>>, bytes: Option<&[u8]>) -> bool {
    match bytes {
        Some([]) => true,
        Some(bytes) => buffer
            .write(|items| {
                let Some(prefix) = items.get_mut(..bytes.len()) else {
                    return false;
                };
                for (item, byte) in prefix.iter_mut().zip(bytes) {
                    *item = MirValue::UInt(u128::from(*byte));
                }
                true
            })
            .unwrap_or(false),
        None => false,
    }
}

#[derive(Debug)]
pub struct MirDirectoryRoot(pub(crate) reml_runtime_core::rooted_io::DirectoryRoot);

impl PartialEq for MirDirectoryRoot {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

/// 既定のIo提供元が発行し、FileとIoHandleで共有する資源の所有参照。
pub struct MirIoHandle {
    pub(crate) id: u64,
    pub(crate) path: String,
    rooted: bool,
    dropped: Weak<RefCell<Vec<u64>>>,
}

impl std::fmt::Debug for MirIoHandle {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("IoHandle(..)")
    }
}

impl PartialEq for MirIoHandle {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Drop for MirIoHandle {
    fn drop(&mut self) {
        if let Some(dropped) = self.dropped.upgrade() {
            dropped.borrow_mut().push(self.id);
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum ScopedIoKind {
    Reader,
    Writer,
}

impl ScopedIoKind {
    fn constructor(self) -> &'static str {
        match self {
            Self::Reader => "@Reader",
            Self::Writer => "@Writer",
        }
    }

    pub(super) fn open_operation(self) -> &'static str {
        match self {
            Self::Reader => "OpenRead",
            Self::Writer => "OpenWrite",
        }
    }
}

enum ScopedFile {
    Native(File),
    Virtual(usize),
    Stdin,
}

#[derive(Clone, Copy)]
enum OpenMode {
    Read,
    Write,
    Append,
    Create,
    Truncate,
}

impl OpenMode {
    fn kind(self) -> ScopedIoKind {
        match self {
            Self::Read => ScopedIoKind::Reader,
            _ => ScopedIoKind::Writer,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Append => "append",
            Self::Create => "overwrite",
            Self::Truncate => "truncate",
        }
    }

    fn creates(self) -> bool {
        matches!(self, Self::Append | Self::Create | Self::Truncate)
    }
}

fn effect_open_options(value: &MirValue) -> Result<(OpenMode, Option<u32>), HostIoFailure> {
    let invalid = || HostIoFailure::new("InvalidInput", "Io.open のモードが無効です");
    let unsupported = || {
        HostIoFailure::new(
            "UnsupportedPlatform",
            "Io.open の権限設定に対応していません",
        )
    };
    let MirValue::Constructor { name, args } = value else {
        return Err(invalid());
    };
    let mode = match (constructor_leaf(name), args.as_slice()) {
        ("Read", []) => OpenMode::Read,
        ("Write", []) => OpenMode::Write,
        ("Append", []) => OpenMode::Append,
        ("Create", []) => OpenMode::Create,
        ("Truncate", []) => OpenMode::Truncate,
        ("CreateWith", [MirValue::Record(options)]) => {
            let mode = match (options.get("append"), options.get("truncate")) {
                (Some(MirValue::Bool(true)), Some(MirValue::Bool(false))) => OpenMode::Append,
                (Some(MirValue::Bool(false)), Some(MirValue::Bool(true))) => OpenMode::Truncate,
                (Some(MirValue::Bool(false)), Some(MirValue::Bool(false))) => OpenMode::Create,
                _ => return Err(invalid()),
            };
            let permissions = options.get("permissions").ok_or_else(invalid)?;
            if adt_payload(permissions, "None") == Some(None) {
                return Ok((mode, None));
            }
            let Some(Some(MirValue::Record(permissions))) = adt_payload(permissions, "Some") else {
                return Err(invalid());
            };
            let windows = permissions.get("windows_attributes").ok_or_else(invalid)?;
            if adt_payload(windows, "None") != Some(None) {
                return Err(unsupported());
            }
            let unix = permissions.get("unix_mode").ok_or_else(invalid)?;
            if adt_payload(unix, "None") == Some(None) {
                return Ok((mode, None));
            }
            let Some(Some(MirValue::UInt(unix))) = adt_payload(unix, "Some") else {
                return Err(invalid());
            };
            if unix > 0o7777 {
                return Err(invalid());
            }
            return Ok((mode, Some(unix as u32)));
        }
        _ => return Err(invalid()),
    };
    Ok((mode, None))
}

fn io_log_metadata(value: &MirValue) -> Option<LogMetadata> {
    let MirValue::Record(fields) = value else {
        return None;
    };
    let MirValue::Constructor { name, args } = fields.get("severity")? else {
        return None;
    };
    if !args.is_empty() {
        return None;
    }
    Some(LogMetadata {
        operation: fields.get("operation")?.as_str()?.into(),
        path: io_log_option(fields.get("path")?, |value| {
            mir_any_path_text(value)
                .or_else(|| value.as_str())
                .map(str::to_owned)
        })?,
        bytes: io_log_option(fields.get("bytes")?, |value| match value {
            MirValue::UInt(value) => u64::try_from(*value).ok(),
            MirValue::Int(value) => u64::try_from(*value).ok(),
            _ => None,
        })?,
        capability: io_log_option(fields.get("capability")?, |value| {
            value.as_str().map(str::to_owned)
        })?,
        severity: Severity::from_name(constructor_leaf(name))?,
        message: io_log_option(fields.get("message")?, |value| {
            value.as_str().map(str::to_owned)
        })?,
    })
}

fn io_log_option<T>(
    value: &MirValue,
    decode: impl FnOnce(&MirValue) -> Option<T>,
) -> Option<Option<T>> {
    let MirValue::Constructor { name, args } = value else {
        return None;
    };
    match (constructor_leaf(name), args.as_slice()) {
        ("None", []) => Some(None),
        ("Some", [value]) => decode(value).map(Some),
        _ => None,
    }
}

pub(super) fn test_io_attempt(
    host: &HostMode,
    audit: &mut Vec<serde_json::Value>,
    operation: TestIoOperation,
    path: &str,
    mode: Option<&str>,
) -> Result<(), HostIoFailure> {
    let HostMode::Deterministic {
        io_fixture: Some(operations),
        ..
    } = host
    else {
        return Ok(());
    };
    let behavior = operations.get(&operation).copied().unwrap_or_default();
    audit.push(behavior.audit(operation, path, mode));
    let operation = operation.name();
    match behavior {
        TestIoBehavior::Allow => Ok(()),
        TestIoBehavior::Unsupported => Err(HostIoFailure::new(
            "UnsupportedPlatform",
            format!("テスト用I/Oの提供元は操作 `{operation}` に対応していません"),
        )),
        TestIoBehavior::Fail => Err(HostIoFailure::new(
            "InvalidInput",
            format!("テスト用I/Oの操作 `{operation}` に設定された失敗"),
        )),
    }
}

#[cfg(any(unix, target_os = "wasi"))]
fn close_file(file: File) -> io::Result<()> {
    use std::ffi::c_int;
    use std::os::fd::IntoRawFd;

    unsafe extern "C" {
        fn close(fd: c_int) -> c_int;
    }

    // ファイルから記述子の所有権を移す。エラーでも再試行せず、再利用された番号を閉じない。
    if unsafe { close(file.into_raw_fd()) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(windows)]
fn close_file(file: File) -> io::Result<()> {
    use std::os::windows::io::{IntoRawHandle, RawHandle};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CloseHandle(handle: RawHandle) -> i32;
    }

    // File はこの OS ハンドルを所有している。所有権を移して一度だけ閉じる。
    if unsafe { CloseHandle(file.into_raw_handle()) } != 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(any(unix, windows, target_os = "wasi")))]
fn close_file(file: File) -> io::Result<()> {
    drop(file);
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

pub(crate) struct ScopedIoHandle {
    kind: ScopedIoKind,
    pub(super) path: String,
    file: ScopedFile,
    append: bool,
    history: Option<DebugController>,
}

enum CopyEndpoint {
    Scoped(u64),
    Effect(MirValue),
}

enum CopyStep {
    Read,
    Write { bytes: Arc<[u8]>, offset: usize },
    Flush,
}

struct EffectCopy {
    reader: CopyEndpoint,
    writer: CopyEndpoint,
    step: CopyStep,
    copied: u64,
}

const EFFECT_COPY_CHUNK: usize = 8192;

impl ScopedIoHandle {
    fn open(
        host: &mut HostMode,
        audit: &mut Vec<serde_json::Value>,
        profile: ExecutionProfileId,
        mode: OpenMode,
        path: &str,
        permissions: Option<u32>,
        history: Option<DebugController>,
    ) -> Result<Self, HostIoFailure> {
        if !valid_path_text(path) {
            return Err(HostIoFailure::new("InvalidInput", "I/O path is invalid"));
        }
        let kind = mode.kind();
        let append = matches!(mode, OpenMode::Append);
        let truncate = matches!(mode, OpenMode::Truncate);
        if permissions.is_some() && (!cfg!(unix) || !matches!(host, HostMode::Normal { .. })) {
            return Err(HostIoFailure::new(
                "UnsupportedPlatform",
                "Io.open の権限設定に対応していません",
            ));
        }
        test_io_attempt(host, audit, TestIoOperation::Open, path, Some(mode.name()))?;
        let file = match host {
            HostMode::Deterministic { files, .. } => {
                if mode.creates() {
                    let bytes = files.entry(path.into()).or_default();
                    if truncate {
                        bytes.clear();
                    }
                } else if !files.contains_key(path) {
                    return Err(HostIoFailure::new("NotFound", "virtual file not found"));
                }
                ScopedFile::Virtual(0)
            }
            HostMode::Normal { .. } if profile != ExecutionProfileId::Const => {
                if let Some(history) = &history {
                    history.record_effect(kind.open_operation(), Some(path));
                }
                let mut options = OpenOptions::new();
                options
                    .read(kind == ScopedIoKind::Reader)
                    .write(kind == ScopedIoKind::Writer)
                    .append(append)
                    .create(mode.creates())
                    .truncate(truncate);
                #[cfg(unix)]
                if let Some(mode) = permissions {
                    use std::os::unix::fs::OpenOptionsExt;
                    options.mode(mode);
                }
                let file = options.open(path).map_err(HostIoFailure::from_io)?;
                #[cfg(unix)]
                if let Some(mode) = permissions {
                    use std::os::unix::fs::PermissionsExt;
                    file.set_permissions(std::fs::Permissions::from_mode(mode))
                        .map_err(HostIoFailure::from_io)?;
                }
                ScopedFile::Native(file)
            }
            _ => {
                return Err(HostIoFailure::new(
                    "SecurityViolation",
                    "filesystem access is denied",
                ))
            }
        };
        Ok(Self {
            kind,
            path: path.into(),
            file,
            append,
            history,
        })
    }

    fn read(
        &mut self,
        host: &HostMode,
        audit: &mut Vec<serde_json::Value>,
        buffer: &mut [u8],
    ) -> Result<usize, HostIoFailure> {
        test_io_attempt(host, audit, TestIoOperation::Read, &self.path, None)?;
        self.record_native_effect("Io.read");
        match &mut self.file {
            ScopedFile::Stdin => Err(HostIoFailure::new(
                "InvalidInput",
                "標準入力には行読み取りを使ってください",
            )),
            ScopedFile::Native(file) => loop {
                match file.read(buffer) {
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    result => break result.map_err(HostIoFailure::from_io),
                }
            },
            ScopedFile::Virtual(cursor) => {
                let HostMode::Deterministic { files, .. } = host else {
                    return Err(HostIoFailure::new(
                        "InvalidInput",
                        "virtual file host is unavailable",
                    ));
                };
                let bytes = files
                    .get(&self.path)
                    .ok_or_else(|| HostIoFailure::new("NotFound", "virtual file not found"))?;
                let available = bytes.get(*cursor..).unwrap_or_default();
                let count = available.len().min(buffer.len());
                buffer[..count].copy_from_slice(&available[..count]);
                *cursor += count;
                Ok(count)
            }
        }
    }

    fn write(
        &mut self,
        host: &mut HostMode,
        audit: &mut Vec<serde_json::Value>,
        buffer: &[u8],
        all: bool,
    ) -> Result<usize, HostIoFailure> {
        test_io_attempt(host, audit, TestIoOperation::Write, &self.path, None)?;
        self.record_native_effect("Io.write");
        match &mut self.file {
            ScopedFile::Stdin => Err(HostIoFailure::new(
                "InvalidInput",
                "標準入力へは書き込めません",
            )),
            ScopedFile::Native(file) if all => file
                .write_all(buffer)
                .map(|()| buffer.len())
                .map_err(HostIoFailure::from_io),
            ScopedFile::Native(file) => loop {
                match file.write(buffer) {
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    result => break result.map_err(HostIoFailure::from_io),
                }
            },
            ScopedFile::Virtual(cursor) => {
                let HostMode::Deterministic { files, .. } = host else {
                    return Err(HostIoFailure::new(
                        "InvalidInput",
                        "virtual file host is unavailable",
                    ));
                };
                let bytes = files
                    .get_mut(&self.path)
                    .ok_or_else(|| HostIoFailure::new("NotFound", "virtual file not found"))?;
                if self.append {
                    *cursor = bytes.len();
                }
                let end = cursor.checked_add(buffer.len()).ok_or_else(|| {
                    HostIoFailure::new("LimitExceeded", "virtual file size overflow")
                })?;
                if end > bytes.len() {
                    bytes.try_reserve(end - bytes.len()).map_err(|_| {
                        HostIoFailure::new("OutOfMemory", "virtual file allocation failed")
                    })?;
                    bytes.resize(end, 0);
                }
                bytes[*cursor..end].copy_from_slice(buffer);
                *cursor = end;
                Ok(buffer.len())
            }
        }
    }

    fn flush(
        &mut self,
        host: &HostMode,
        audit: &mut Vec<serde_json::Value>,
    ) -> Result<(), HostIoFailure> {
        test_io_attempt(host, audit, TestIoOperation::Flush, &self.path, None)?;
        self.record_native_effect("Io.flush");
        match &mut self.file {
            ScopedFile::Native(file) => file.flush().map_err(HostIoFailure::from_io),
            ScopedFile::Virtual(_) | ScopedFile::Stdin => Ok(()),
        }
    }

    fn close(
        self,
        host: &HostMode,
        audit: &mut Vec<serde_json::Value>,
    ) -> Result<(), HostIoFailure> {
        self.record_native_effect("Io.close");
        match self.file {
            ScopedFile::Native(file) => close_file(file).map_err(HostIoFailure::from_io),
            ScopedFile::Stdin => Ok(()),
            ScopedFile::Virtual(_) => {
                test_io_attempt(host, audit, TestIoOperation::Close, &self.path, None)
            }
        }
    }

    fn record_native_effect(&self, operation: &str) {
        if let (ScopedFile::Native(_), Some(history)) = (&self.file, &self.history) {
            history.record_effect(operation, Some(&self.path));
        }
    }
}

impl Machine<'_> {
    pub(super) fn accept_rooted_file(
        &mut self,
        path: &str,
        file: File,
    ) -> Result<MirValue, MirDiagnostic> {
        let (id, result) = self.allocate_owned_io_handle(path, true)?;
        self.active_io_handles.insert(id, ScopedIoHandle {
            kind: ScopedIoKind::Reader,
            path: path.into(),
            file: ScopedFile::Native(file),
            append: false,
            history: self.options.debug.controller.clone(),
        });
        Ok(result)
    }

    fn allocate_owned_io_handle(
        &mut self,
        path: &str,
        rooted: bool,
    ) -> Result<(u64, MirValue), MirDiagnostic> {
        let id = self
            .next_io_handle_id
            .checked_add(1)
            .ok_or_else(|| resource::budget_error("io_handle_id_overflow"))?;
        self.next_io_handle_id = id;
        let handle = MirValue::IoHandle(Rc::new(MirIoHandle {
            id,
            path: path.into(),
            rooted,
            dropped: Rc::downgrade(&self.dropped_io_handles),
        }));
        let result = self.allocate(adt("Ok", vec![handle]))?;
        Ok((id, result))
    }

    pub(super) fn open_reader(&mut self, path: &str) -> Result<MirValue, MirDiagnostic> {
        let (id, result) = self.allocate_owned_io_handle(path, false)?;
        let opened = ScopedIoHandle::open(
            &mut self.options.host,
            &mut self.resource_audit,
            self.options.profile,
            OpenMode::Read,
            path,
            None,
            self.options.debug.controller.clone(),
        );
        match opened {
            Ok(resource) => {
                self.active_io_handles.insert(id, resource);
                Ok(result)
            }
            Err(error) => self.allocate(mir_io_error_kind(
                error.kind,
                "OpenRead",
                path,
                &error.message,
            )),
        }
    }

    pub(super) fn close_dropped_io_handles(&mut self) {
        let dropped = std::mem::take(&mut *self.dropped_io_handles.borrow_mut());
        for id in dropped {
            if let Some(resource) = self.active_io_handles.remove(&id) {
                // 明示解放と同じ提供元へ渡す。暗黙解放で本体の結果は変更しない。
                let _ = resource.close(&self.options.host, &mut self.resource_audit);
            }
        }
    }

    pub(super) fn perform_standard_io(
        &mut self,
        operation: &str,
        argument: MirValue,
    ) -> Result<MirValue, MirDiagnostic> {
        let result = match (operation, &argument) {
            ("open", MirValue::Tuple(args)) => match args.as_slice() {
                [path, mode] => return self.effect_io_open(path, mode),
                _ => Err((
                    "",
                    HostIoFailure::new("InvalidInput", "Io.open の引数が無効です"),
                )),
            },
            (operation @ ("read" | "write"), MirValue::Tuple(args)) => match args.as_slice() {
                [handle, payload] => self.effect_io_handle(operation, handle, Some(payload)),
                _ => Err((
                    "",
                    HostIoFailure::new("InvalidInput", "Io の引数が無効です"),
                )),
            },
            (operation @ ("flush" | "close"), handle) => {
                self.effect_io_handle(operation, handle, None)
            }
            ("log", event) => return self.effect_io_log(event),
            _ => Err((
                "",
                HostIoFailure::new("InvalidInput", "Io の操作または引数が無効です"),
            )),
        };
        let value = match result {
            Ok(value) => adt("Ok", vec![value]),
            Err((path, failure)) => {
                let operation = match operation {
                    "read" => "Read",
                    "write" => "Write",
                    "flush" => "Flush",
                    "close" => "Close",
                    _ => "Open",
                };
                mir_io_error_kind(failure.kind, operation, path, &failure.message)
            }
        };
        self.allocate(value)
    }

    fn effect_io_open(
        &mut self,
        path: &MirValue,
        mode: &MirValue,
    ) -> Result<MirValue, MirDiagnostic> {
        let (mode, permissions) = match effect_open_options(mode) {
            Ok(options) => options,
            Err(error) => {
                return self.allocate(mir_io_error_kind(
                    error.kind,
                    "Open",
                    mir_any_path_text(path).unwrap_or_default(),
                    &error.message,
                ))
            }
        };
        let operation = mode.kind().open_operation();
        if let Some(error) = mir_io_path_style_error(path, operation) {
            return self.allocate(error);
        }
        let path = mir_any_path_text(path).unwrap_or_default();
        let failure =
            |error: HostIoFailure| mir_io_error_kind(error.kind, operation, path, &error.message);
        let request = (|| {
            if !valid_path_text(path) {
                return Err(HostIoFailure::new(
                    "InvalidInput",
                    "Io.open のパスが無効です",
                ));
            }
            if std::path::Path::new(path)
                .components()
                .any(|component| component == std::path::Component::ParentDir)
            {
                return Err(HostIoFailure::new(
                    "SecurityViolation",
                    "Io.open のパスに親ディレクトリ指定があります",
                ));
            }
            if permissions.is_some() && matches!(self.options.host, HostMode::Normal { .. }) {
                self.check_effect_io_capability("fs.permissions.modify", "open", path)?;
            }
            self.check_effect_file_grant(mode.kind(), "open", path)?;
            Ok(())
        })();
        if let Err(error) = request {
            return self.allocate(failure(error));
        }
        let (id, result) = self.allocate_owned_io_handle(path, false)?;
        let resource = ScopedIoHandle::open(
            &mut self.options.host,
            &mut self.resource_audit,
            self.options.profile,
            mode,
            path,
            permissions,
            self.options.debug.controller.clone(),
        );
        let resource = match resource {
            Ok(resource) => resource,
            Err(error) => return self.allocate(failure(error)),
        };
        self.active_io_handles.insert(id, resource);
        Ok(result)
    }

    fn effect_io_handle<'a>(
        &mut self,
        operation: &str,
        handle: &'a MirValue,
        payload: Option<&MirValue>,
    ) -> Result<MirValue, (&'a str, HostIoFailure)> {
        let MirValue::IoHandle(handle) = handle else {
            return Err((
                "",
                HostIoFailure::new("InvalidInput", "IoHandle が無効です"),
            ));
        };
        let id = handle.id;
        let path = handle.path.as_str();
        let kind = self
            .active_io_handles
            .get(&id)
            .filter(|resource| resource.path == path)
            .map(|resource| resource.kind)
            .ok_or_else(|| {
                (
                    path,
                    HostIoFailure::new("Closed", "IoHandle は閉じられています"),
                )
            })?;
        let expected_kind = if operation == "read" {
            ScopedIoKind::Reader
        } else {
            ScopedIoKind::Writer
        };
        if kind != expected_kind && operation != "close" {
            return Err((
                path,
                HostIoFailure::new("InvalidInput", "IoHandle の開き方が操作に対応していません"),
            ));
        }
        let read_limit = if operation == "read" {
            let Some(MirValue::Int(limit)) = payload else {
                return Err((path, HostIoFailure::new("InvalidInput", "Io.read の長さが無効です")));
            };
            let limit = usize::try_from(*limit).map_err(|_| {
                (path, HostIoFailure::new("InvalidInput", "Io.read の長さが無効です"))
            })?;
            if limit == 0 {
                return Ok(MirValue::ByteBuffer(Vec::new().into()));
            }
            Some(limit)
        } else {
            None
        };
        // ルート制約付きのFileは取得時にfilesystem権限を検査済み。
        if !handle.rooted {
            self.check_effect_file_grant(kind, operation, path)
                .map_err(|error| (path, error))?;
        }
        let audit = &mut self.resource_audit;
        let host = &mut self.options.host;
        if operation == "close" {
            let resource = self
                .active_io_handles
                .remove(&id)
                .expect("確認済みのIoHandle");
            return resource
                .close(host, audit)
                .map(|()| MirValue::Unit)
                .map_err(|error| (path, error));
        }
        let resource = self
            .active_io_handles
            .get_mut(&id)
            .expect("確認済みのIoHandle");
        let result = match (operation, payload) {
            ("read", _) => {
                let limit = read_limit.expect("検証済みの読み取り長");
                let available = self
                    .options
                    .budget
                    .max_allocation_bytes
                    .saturating_sub(self.usage.allocation_bytes);
                if (limit as u64).saturating_add(2) > available {
                    return Err((
                        path,
                        HostIoFailure::new("LimitExceeded", "Io.read が割り当て上限を超えます"),
                    ));
                }
                let mut bytes = Vec::new();
                bytes.try_reserve_exact(limit).map_err(|_| {
                    (
                        path,
                        HostIoFailure::new("OutOfMemory", "Io.read のバッファを確保できません"),
                    )
                })?;
                bytes.resize(limit, 0);
                resource.read(host, audit, &mut bytes).map(|count| {
                    bytes.truncate(count);
                    MirValue::ByteBuffer(bytes.into())
                })
            }
            ("write", Some(bytes)) => {
                let bytes = mir_bytes_input(bytes).map_err(|()| {
                    (
                        path,
                        HostIoFailure::new("InvalidInput", "Io.write には Bytes が必要です"),
                    )
                })?;
                resource
                    .write(host, audit, &bytes, false)
                    .map(|count| MirValue::Int(count as i128))
            }
            ("flush", None) => resource.flush(host, audit).map(|()| MirValue::Unit),
            _ => Err(HostIoFailure::new("InvalidInput", "Io の引数が無効です")),
        };
        result.map_err(|error| (path, error))
    }

    fn check_effect_file_grant(
        &mut self,
        kind: ScopedIoKind,
        operation: &str,
        path: &str,
    ) -> Result<(), HostIoFailure> {
        if !matches!(self.options.host, HostMode::Normal { .. }) {
            return Ok(());
        }
        let capability = match kind {
            ScopedIoKind::Reader => "io.fs.read",
            ScopedIoKind::Writer => "io.fs.write",
        };
        self.check_effect_io_capability(capability, operation, path)
    }

    fn check_effect_io_capability(
        &mut self,
        capability: &str,
        operation: &str,
        path: &str,
    ) -> Result<(), HostIoFailure> {
        let grant = self.require_capability(
            capability,
            CapabilityStage::Stable,
            format_args!("Io.{operation}"),
        );
        self.resource_audit
            .push(serde_json::json!(IoAudit::file(operation, path, capability, grant.is_ok())));
        grant.map_err(|error| HostIoFailure::new("PermissionDenied", error.message))
    }

    fn effect_io_log(&mut self, event: &MirValue) -> Result<MirValue, MirDiagnostic> {
        let metadata = match self.require_capability("audit.emit", CapabilityStage::Beta, format_args!("Io.log")) {
            Ok(()) => io_log_metadata(event).ok_or_else(|| (
                "io.invalid_input".to_owned(),
                "Io.log には IoLogEvent が必要です".to_owned(),
            )),
            Err(error) => Err((error.code.into_string(), error.message.into_string())),
        };
        let metadata = match metadata {
            Ok(metadata) => metadata,
            Err((code, message)) => {
                let mut diagnostic = mir_diagnostic_from_string(message);
                if let MirValue::Record(fields) = &mut diagnostic {
                    fields.insert("code".into(), mir_some(MirValue::String(code)));
                }
                return self.allocate(adt("Err", vec![diagnostic]));
            }
        };
        let result = self.allocate(adt("Ok", vec![MirValue::Unit]))?;
        self.resource_audit.push(serde_json::json!(IoAudit::log(metadata)));
        Ok(result)
    }

    pub(crate) fn call_scoped_io(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        kind: ScopedIoKind,
        path: &str,
        callback: MirValue,
        lines: bool,
    ) -> Result<MirValue, MirDiagnostic> {
        let (id, handle) = self.allocate_scoped_io(kind, path)?;
        let opened = ScopedIoHandle::open(
            &mut self.options.host,
            &mut self.resource_audit,
            self.options.profile,
            match kind {
                ScopedIoKind::Reader => OpenMode::Read,
                ScopedIoKind::Writer => OpenMode::Truncate,
            },
            path,
            None,
            self.options.debug.controller.clone(),
        );
        let resource = match opened {
            Ok(resource) => resource,
            Err(error) => {
                return self.allocate(mir_io_error_kind(
                    error.kind,
                    kind.open_operation(),
                    path,
                    &error.message,
                ))
            }
        };
        let argument = if lines {
            Self::scoped_lines_iter(handle)
        } else {
            handle
        };
        Self::value_from_flow(self.invoke_scoped_io(function, expr, id, resource, callback, argument))
    }

    pub(super) fn call_staged_writer(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        path: String,
        file: File,
        callback: MirValue,
    ) -> Evaluation {
        let kind = ScopedIoKind::Writer;
        let (id, handle) = self.allocate_scoped_io(kind, &path)?;
        let resource = ScopedIoHandle {
            kind,
            path,
            file: ScopedFile::Native(file),
            append: false,
            history: self.options.debug.controller.clone(),
        };
        self.invoke_scoped_io(function, expr, id, resource, callback, handle)
    }

    pub(super) fn call_stdin_lines(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        callback: MirValue,
    ) -> Result<MirValue, MirDiagnostic> {
        if !matches!(self.options.host, HostMode::Normal { .. })
            || self.options.profile == ExecutionProfileId::Const
        {
            return self.allocate(stdin_error(
                "SecurityViolation",
                "with_stdin_lines",
                "標準入力を使用できません",
            ));
        }
        if self
            .active_io_handles
            .values()
            .any(|resource| matches!(resource.file, ScopedFile::Stdin))
        {
            return self.allocate(stdin_error(
                "InvalidInput",
                "with_stdin_lines",
                "標準入力は既に借用されています",
            ));
        }
        let kind = ScopedIoKind::Reader;
        let (id, handle) = self.allocate_scoped_io(kind, "")?;
        let resource = ScopedIoHandle {
            kind,
            path: String::new(),
            file: ScopedFile::Stdin,
            append: false,
            history: self.options.debug.controller.clone(),
        };
        let argument = Self::scoped_lines_iter(handle);
        Self::value_from_flow(self.invoke_scoped_io(function, expr, id, resource, callback, argument))
    }

    pub(super) fn read_stdin_line(
        &mut self,
        reader: &MirValue,
    ) -> Option<Result<MirValue, MirDiagnostic>> {
        let id = self.scoped_io_handle(reader, ScopedIoKind::Reader)?;
        let resource = &self.active_io_handles[&id];
        if !matches!(resource.file, ScopedFile::Stdin) {
            return None;
        }
        if let Some(history) = &resource.history {
            history.record_effect("read_line", None);
        }
        const MAX_LINE_BYTES: usize = 1024 * 1024;
        let mut line = Vec::new();
        let read = io::stdin()
            .lock()
            .take((MAX_LINE_BYTES + 1) as u64)
            .read_until(b'\n', &mut line);
        let error = |kind: &str, message: &str| stdin_error(kind, "read_line", message);
        let result = match read {
            Err(_) => error("InvalidInput", "標準入力の読み取りに失敗しました"),
            Ok(0) => adt("Ok", vec![mir_none()]),
            Ok(_) => {
                if line.len() > MAX_LINE_BYTES + usize::from(line.last() == Some(&b'\n')) {
                    error("LimitExceeded", "read_line line byte limit exceeded")
                } else {
                    if line.last() == Some(&b'\n') {
                        line.pop();
                        if line.last() == Some(&b'\r') {
                            line.pop();
                        }
                    }
                    match String::from_utf8(line) {
                        Ok(text) => adt("Ok", vec![mir_some(MirValue::String(text))]),
                        Err(_) => error("InvalidInput", "read_line input is not valid UTF-8"),
                    }
                }
            }
        };
        Some(self.allocate(result))
    }

    fn allocate_scoped_io(
        &mut self,
        kind: ScopedIoKind,
        path: &str,
    ) -> Result<(u64, MirValue), MirDiagnostic> {
        self.next_io_handle_id = self
            .next_io_handle_id
            .checked_add(1)
            .ok_or_else(|| resource::budget_error("io_handle_id_overflow"))?;
        let id = self.next_io_handle_id;
        let handle = self.allocate(adt(
            kind.constructor(),
            vec![MirValue::UInt(id.into()), MirValue::String(path.into())],
        ))?;
        Ok((id, handle))
    }

    fn invoke_scoped_io(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        id: u64,
        resource: ScopedIoHandle,
        callback: MirValue,
        argument: MirValue,
    ) -> Evaluation {
        self.active_io_handles.insert(id, resource);
        let result = self.invoke_callable(function, expr, callback, vec![argument]);
        self.finish_io_scope(id, result.map(Flow::Continue))
    }

    pub(in crate::eval) fn call_effect_io_scope(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let [path, callback] = args.as_slice() else {
            return Err(self.expr_error(
                function,
                expr.id,
                "execution.mir.type_contract_missing",
                format!("{name} argument mismatch"),
            ));
        };
        let path_text = mir_any_path_text(path).ok_or_else(|| {
            self.expr_error(
                function,
                expr.id,
                "execution.mir.type_contract_missing",
                format!("{name} requires Path"),
            )
        })?;
        let (carrier, mode) = match name {
            "std.io.with_reader" | "std.io.with_lines" => ("@EffectReader", "IoOpenMode::Read"),
            "std.io.with_writer" => ("@EffectWriter", "IoOpenMode::Truncate"),
            _ => unreachable!("標準Ioのスコープ付き入口"),
        };
        self.next_io_handle_id = self
            .next_io_handle_id
            .checked_add(1)
            .ok_or_else(|| resource::budget_error("io_handle_id_overflow"))?;
        let id = self.next_io_handle_id;
        let borrowed = self.allocate(adt(
            carrier,
            vec![
                MirValue::UInt(id.into()),
                MirValue::String(path_text.into()),
            ],
        ))?;
        let expression = expr.id;
        let callback = callback.clone();
        let lines = name == "std.io.with_lines";
        let opened = self.eval_effect_operation(
            function,
            expr,
            "Io::open",
            true,
            MirValue::Tuple(vec![path.clone(), adt(mode, Vec::new())]),
        );
        let result = self.after_value(opened, move |machine, opened| {
            if matches!(&opened, MirValue::Constructor { name, .. } if name == "Err") {
                return Ok(Flow::Continue(opened));
            }
            let handle = match opened {
                MirValue::Constructor { name, mut args } if name == "Ok" && args.len() == 1 => {
                    args.pop().unwrap()
                }
                _ => MirValue::Unit,
            };
            if mir_io_handle(&handle, "@IoHandle").is_none() {
                return Err(machine.expr_error(
                    function,
                    expression,
                    "execution.mir.resource_invalid",
                    "Io.open returned an invalid IoHandle",
                ));
            }
            machine.scoped_effect_io_handles.insert(id, handle);
            let expr = machine.expr(function, expression)?.clone();
            let argument = if lines {
                Self::scoped_lines_iter(borrowed)
            } else {
                borrowed
            };
            let body = machine.invoke_callable(function, &expr, callback, vec![argument]);
            machine.finish_effect_io_scope(function, expression, id, body.map(Flow::Continue))
        });
        Self::value_from_flow(result)
    }

    fn finish_effect_io_scope(
        &mut self,
        function: usize,
        expression: usize,
        id: u64,
        outcome: Evaluation,
    ) -> Evaluation {
        let handle = self
            .scoped_effect_io_handles
            .remove(&id)
            .expect("解放対象のIoHandle");
        let outcome = match Self::normalize_flow(outcome) {
            Ok(Flow::Suspended(suspension)) => {
                return Ok(Flow::Suspended(suspension.wrap(
                    move |machine, resume, input| {
                        machine.scoped_effect_io_handles.insert(id, handle);
                        let outcome = resume(machine, input);
                        machine.finish_effect_io_scope(function, expression, id, outcome)
                    },
                )))
            }
            outcome => outcome,
        };
        let expr = self.expr(function, expression)?.clone();
        let closed = self.eval_effect_operation(function, &expr, "Io::close", true, handle);
        self.after_evaluation(closed, move |_, closed| {
            let mut outcome = outcome;
            match closed {
                Ok(Flow::Continue(value)) if matches!(&value, MirValue::Constructor { name, .. } if name == "Err") => {
                    let failure = "close failed (Io.close)";
                    match &mut outcome {
                        Ok(Flow::Continue(primary)) => {
                            if !append_close_failure(primary, failure) {
                                *primary = value;
                            }
                        }
                        Ok(Flow::EffectAbort { .. }) => {}
                        _ => {
                            if let Ok(Flow::Panic(primary)) = outcome {
                                outcome = Err(primary);
                            }
                            Self::merge_cleanup_result(&mut outcome,
                                Err(MirDiagnostic::new("io.close_failed", failure)), true);
                        }
                    }
                }
                Ok(Flow::Continue(_)) => {}
                closed => Self::merge_cleanup_result(&mut outcome, closed, true),
            }
            outcome
        })
    }

    fn finish_io_scope(&mut self, id: u64, result: Evaluation) -> Evaluation {
        let resource = self.active_io_handles.remove(&id);
        match (Self::normalize_flow(result), resource) {
            (Ok(Flow::Suspended(suspension)), Some(resource)) => Ok(Flow::Suspended(
                suspension.wrap(move |machine, resume, input| {
                    machine.active_io_handles.insert(id, resource);
                    let result = resume(machine, input);
                    machine.finish_io_scope(id, result)
                }),
            )),
            (result, Some(resource)) => {
                let path = resource.path.clone();
                let closed = resource.close(&self.options.host, &mut self.resource_audit);
                match closed {
                    Ok(()) => result,
                    Err(error) => Self::with_scoped_close_failure(result, &path, error),
                }
            }
            (result, None) => result,
        }
    }

    fn with_scoped_close_failure(
        outcome: Evaluation,
        path: &str,
        error: HostIoFailure,
    ) -> Evaluation {
        let (kind, code) = match error.kind {
            "NotFound" => ("NotFound", "io.not_found"),
            "PermissionDenied" => ("PermissionDenied", "io.permission_denied"),
            "UnsupportedPlatform" => ("UnsupportedPlatform", "io.unsupported_platform"),
            _ => ("InvalidInput", "io.invalid_input"),
        };
        let failure = format!("close failed ({code})");
        match outcome {
            Ok(Flow::Continue(mut value)) => {
                if !append_close_failure(&mut value, &failure) {
                    value = mir_io_error_kind(kind, "Close", path, &failure);
                }
                Ok(Flow::Continue(value))
            }
            outcome => {
                let mut outcome = match outcome {
                    Ok(Flow::Panic(primary)) => Err(primary),
                    outcome => outcome,
                };
                Self::merge_cleanup_result(
                    &mut outcome,
                    Err(MirDiagnostic::new(code, failure)),
                    true,
                );
                outcome
            }
        }
    }

    pub(super) fn scoped_io_handle(&self, value: &MirValue, kind: ScopedIoKind) -> Option<u64> {
        let (id, path) = mir_io_handle(value, kind.constructor())
            .or_else(|| mir_io_handle(value, "@IoHandle"))?;
        self.active_io_handles
            .get(&id)
            .filter(|resource| resource.kind == kind && resource.path == path)
            .map(|_| id)
    }

    pub(super) fn scoped_copy(&mut self, reader_id: u64, writer_id: u64) -> Result<u64, MirValue> {
        let [Some(reader), Some(writer)] = self
            .active_io_handles
            .get_disjoint_mut([&reader_id, &writer_id])
        else {
            return Err(mir_io_error_kind(
                "InvalidInput",
                "Copy",
                "",
                "scoped I/O handle expired",
            ));
        };
        let mut buffer = [0; 8192];
        let mut copied = 0;
        loop {
            let count = reader
                .read(&self.options.host, &mut self.resource_audit, &mut buffer)
                .map_err(|error| {
                    mir_io_error_kind(error.kind, "Read", &reader.path, &error.message)
                })?;
            if count == 0 {
                writer
                    .flush(&mut self.options.host, &mut self.resource_audit)
                    .map_err(|error| {
                        mir_io_error_kind(error.kind, "Flush", &writer.path, &error.message)
                    })?;
                return Ok(copied);
            }
            writer
                .write(
                    &mut self.options.host,
                    &mut self.resource_audit,
                    &buffer[..count],
                    true,
                )
                .map_err(|error| {
                    mir_io_error_kind(error.kind, "Write", &writer.path, &error.message)
                })?;
            copied += count as u64;
        }
    }

    pub(in crate::eval) fn is_effect_io_resource(value: &MirValue) -> bool {
        matches!(value, MirValue::IoHandle(_))
            || matches!(value, MirValue::Constructor { name, .. }
                if matches!(name.as_str(), "@EffectReader" | "@EffectWriter"))
    }

    pub(in crate::eval) fn copy_with_standard_io(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        args: &[MirValue],
    ) -> Result<MirValue, MirDiagnostic> {
        let endpoint = |value: &MirValue, kind| {
            if Self::is_effect_io_resource(value) {
                let file = if mir_io_handle(value, "@IoHandle").is_some() {
                    Some(value)
                } else {
                    let carrier = match kind {
                        ScopedIoKind::Reader => "@EffectReader",
                        ScopedIoKind::Writer => "@EffectWriter",
                    };
                    mir_io_handle(value, carrier)
                        .and_then(|(id, _)| self.scoped_effect_io_handles.get(&id))
                }?;
                let (id, _) = mir_io_handle(file, "@IoHandle")?;
                self.active_io_handles
                    .contains_key(&id)
                    .then(|| CopyEndpoint::Effect(file.clone()))
            } else {
                self.scoped_io_handle(value, kind).map(CopyEndpoint::Scoped)
            }
        };
        let [reader, writer] = args else {
            return Err(self.expr_error(
                function,
                expr.id,
                "execution.mir.type_contract_missing",
                "copy argument mismatch",
            ));
        };
        let (Some(reader), Some(writer)) = (
            endpoint(reader, ScopedIoKind::Reader),
            endpoint(writer, ScopedIoKind::Writer),
        ) else {
            return self.allocate(mir_io_error_kind(
                "Closed",
                "Copy",
                "",
                "copy requires active Reader and Writer resources",
            ));
        };
        if matches!((&reader, &writer), (CopyEndpoint::Effect(a), CopyEndpoint::Effect(b)) if a == b)
        {
            return self.allocate(mir_io_error_kind(
                "InvalidInput",
                "Copy",
                "",
                "copy requires distinct Reader and Writer resources",
            ));
        }
        let state = EffectCopy {
            reader,
            writer,
            step: CopyStep::Read,
            copied: 0,
        };
        let result = self.advance_effect_copy(function, expr.id, state, None);
        Self::value_from_flow(result)
    }

    fn advance_effect_copy(
        &mut self,
        function: usize,
        expression: usize,
        mut state: EffectCopy,
        mut completed: Option<MirValue>,
    ) -> Evaluation {
        loop {
            if let Some(result) = completed.take() {
                let result = match result {
                    MirValue::Constructor { ref name, .. } if name == "Err" => {
                        return Ok(Flow::Continue(result))
                    }
                    MirValue::Constructor { name, mut args } if name == "Ok" && args.len() == 1 => {
                        args.pop().unwrap()
                    }
                    _ => {
                        return self
                            .allocate(mir_io_error_kind(
                                "InvalidInput",
                                "Copy",
                                "",
                                "copy received an invalid operation result",
                            ))
                            .map(Flow::Continue)
                    }
                };
                match &mut state.step {
                    CopyStep::Read => {
                        let Ok(bytes) = mir_bytes_input(&result) else {
                            return self
                                .allocate(mir_io_error_kind(
                                    "InvalidInput",
                                    "read",
                                    "",
                                    "copy expected Bytes",
                                ))
                                .map(Flow::Continue);
                        };
                        state.step = if bytes.is_empty() {
                            CopyStep::Flush
                        } else if bytes.len() <= EFFECT_COPY_CHUNK {
                            CopyStep::Write { bytes, offset: 0 }
                        } else {
                            return self
                                .allocate(mir_io_error_kind(
                                    "InvalidInput",
                                    "read",
                                    "",
                                    "copy read exceeded its buffer",
                                ))
                                .map(Flow::Continue);
                        };
                    }
                    CopyStep::Write { bytes, offset } => {
                        let count = match result {
                            MirValue::Int(count) => usize::try_from(count).ok(),
                            _ => None,
                        };
                        let Some(count) = count.filter(|count| *count <= bytes.len() - *offset)
                        else {
                            return self
                                .allocate(mir_io_error_kind(
                                    "InvalidInput",
                                    "write",
                                    "",
                                    "copy received an invalid byte count",
                                ))
                                .map(Flow::Continue);
                        };
                        if count == 0 {
                            return self
                                .allocate(mir_io_error_kind(
                                    "WriteZero",
                                    "write",
                                    "",
                                    "copy could not advance the destination",
                                ))
                                .map(Flow::Continue);
                        }
                        let Some(copied) = state.copied.checked_add(count as u64) else {
                            return self
                                .allocate(mir_io_error_kind(
                                    "LimitExceeded",
                                    "write",
                                    "",
                                    "copy byte count overflowed",
                                ))
                                .map(Flow::Continue);
                        };
                        state.copied = copied;
                        *offset += count;
                        if *offset == bytes.len() {
                            state.step = CopyStep::Read;
                        }
                    }
                    CopyStep::Flush => {
                        return self
                            .allocate(adt("Ok", vec![MirValue::UInt(state.copied.into())]))
                            .map(Flow::Continue)
                    }
                }
            }
            let pending = self.copy_step(function, expression, &state);
            match pending {
                Ok(Flow::Continue(value)) => completed = Some(value),
                pending => {
                    return self.after_value(pending, move |machine, value| {
                        machine.advance_effect_copy(function, expression, state, Some(value))
                    })
                }
            }
        }
    }

    fn copy_step(&mut self, function: usize, expression: usize, state: &EffectCopy) -> Evaluation {
        let (endpoint, operation, error_operation) = match state.step {
            CopyStep::Read => (&state.reader, "read", "Read"),
            CopyStep::Write { .. } => (&state.writer, "write", "Write"),
            CopyStep::Flush => (&state.writer, "flush", "Flush"),
        };
        match endpoint {
            CopyEndpoint::Effect(file) => {
                let input = match &state.step {
                    CopyStep::Read => MirValue::Tuple(vec![
                        file.clone(),
                        MirValue::Int(EFFECT_COPY_CHUNK as i128),
                    ]),
                    CopyStep::Write { bytes, offset } => MirValue::Tuple(vec![
                        file.clone(),
                        MirValue::ByteBuffer(bytes[*offset..].into()),
                    ]),
                    CopyStep::Flush => file.clone(),
                };
                let expr = self.expr(function, expression)?.clone();
                self.eval_effect_operation(
                    function,
                    &expr,
                    &format!("Io::{operation}"),
                    true,
                    input,
                )
            }
            CopyEndpoint::Scoped(id) => {
                let Some(resource) = self.active_io_handles.get_mut(id) else {
                    return self
                        .allocate(mir_io_error_kind(
                            "Closed",
                            error_operation,
                            "",
                            "copy resource is outside its scope",
                        ))
                        .map(Flow::Continue);
                };
                let host = &mut self.options.host;
                let audit = &mut self.resource_audit;
                let result = match &state.step {
                    CopyStep::Read => {
                        let mut bytes = vec![0; EFFECT_COPY_CHUNK];
                        resource.read(host, audit, &mut bytes).map(|count| {
                            bytes.truncate(count);
                            MirValue::ByteBuffer(bytes.into())
                        })
                    }
                    CopyStep::Write { bytes, offset } => resource
                        .write(host, audit, &bytes[*offset..], false)
                        .map(|size| MirValue::Int(size as i128)),
                    CopyStep::Flush => resource.flush(host, audit).map(|()| MirValue::Unit),
                };
                let value = match result {
                    Ok(value) => adt("Ok", vec![value]),
                    Err(error) => mir_io_error_kind(
                        error.kind,
                        error_operation,
                        &resource.path,
                        &error.message,
                    ),
                };
                self.allocate(value).map(Flow::Continue)
            }
        }
    }

    pub(super) fn scoped_read(
        &mut self,
        input: &MirValue,
        buffer: &MirStorage<Vec<MirValue>>,
    ) -> Result<MirValue, MirDiagnostic> {
        let Some(id) = self.scoped_io_handle(input, ScopedIoKind::Reader) else {
            return self.allocate(mir_io_error_kind(
                "InvalidInput",
                "Read",
                "",
                "read expects an active Reader",
            ));
        };
        let invalid_buffer = || {
            mir_io_error_kind(
                "InvalidInput",
                "Read",
                "",
                "read requires a writable buffer",
            )
        };
        let Ok(buffer) = buffer.borrow_for_call(true) else {
            return self.allocate(invalid_buffer());
        };
        let Ok(length) = buffer.read(Vec::len) else {
            return self.allocate(invalid_buffer());
        };
        if length == 0 {
            return self.allocate(adt("Ok", vec![MirValue::Int(0)]));
        }
        let limit = self.options.budget.max_allocation_bytes;
        let requested = self.usage.allocation_bytes.saturating_add(length as u64);
        if requested > limit {
            return Err(resource::allocation_limit_error(limit, requested));
        }
        let mut bytes = Vec::new();
        if bytes.try_reserve_exact(length).is_err() {
            return self.allocate(mir_io_error_kind(
                "OutOfMemory",
                "Read",
                "",
                "read could not allocate its buffer",
            ));
        }
        bytes.resize(length, 0);
        let reader = self
            .active_io_handles
            .get_mut(&id)
            .expect("確認済みのReader");
        let result = match reader.read(&self.options.host, &mut self.resource_audit, &mut bytes) {
            Ok(count) if write_read_prefix(&buffer, bytes.get(..count)) => {
                adt("Ok", vec![MirValue::Int(count as i128)])
            }
            Ok(_) => invalid_buffer(),
            Err(error) => mir_io_error_kind(error.kind, "Read", &reader.path, &error.message),
        };
        self.allocate(result)
    }

    pub(super) fn scoped_read_exact(
        &mut self,
        input: &MirValue,
        size: i128,
    ) -> Result<MirValue, MirDiagnostic> {
        let invalid = || {
            mir_io_error_kind(
                "InvalidInput",
                "ReadExact",
                "",
                "read_exact expects an active Reader and a nonnegative size",
            )
        };
        let Some(id) = self.scoped_io_handle(input, ScopedIoKind::Reader) else {
            return self.allocate(invalid());
        };
        let Ok(size) = usize::try_from(size) else {
            return self.allocate(invalid());
        };
        let limit = self.options.budget.max_allocation_bytes;
        let requested = (size as u64).saturating_add(2);
        if requested > limit.saturating_sub(self.usage.allocation_bytes) {
            return Err(resource::allocation_limit_error(
                limit,
                self.usage.allocation_bytes.saturating_add(requested),
            ));
        }
        let reader = self
            .active_io_handles
            .get_mut(&id)
            .expect("validated scoped Reader");
        let mut bytes = Vec::new();
        if bytes.try_reserve_exact(size).is_err() {
            let error = mir_io_error_kind(
                "OutOfMemory",
                "ReadExact",
                &reader.path,
                "could not allocate read_exact buffer",
            );
            return self.allocate(error);
        }
        bytes.resize(size, 0);
        let mut offset = 0;
        while offset < size {
            match reader.read(
                &self.options.host,
                &mut self.resource_audit,
                &mut bytes[offset..],
            ) {
                Ok(0) => {
                    bytes.truncate(offset);
                    let error = mir_read_exact_eof(
                        "ReadExact",
                        &reader.path,
                        "read_exact could not fill the requested bytes",
                        size,
                        bytes,
                    );
                    return self.allocate(error);
                }
                Ok(count) => offset += count,
                Err(error) => {
                    let error =
                        mir_io_error_kind(error.kind, "Read", &reader.path, &error.message);
                    return self.allocate(error);
                }
            }
        }
        self.allocate(adt("Ok", vec![MirValue::ByteBuffer(bytes.into())]))
    }

    pub(super) fn scoped_decode_stream(
        &mut self,
        reader: &MirValue,
        options: &MirValue,
    ) -> Result<MirValue, MirDiagnostic> {
        let invalid_input = || {
            decode_diagnostic(
                "io.invalid_input",
                "decode_stream expects a Reader and TextDecodeOptions",
                0,
            )
        };
        let Some(id) = self.scoped_io_handle(reader, ScopedIoKind::Reader) else {
            return self.allocate(invalid_input());
        };
        let Some(options) = mir_text_decode_options(options) else {
            return self.allocate(invalid_input());
        };
        if !(0..=1024 * 1024).contains(&options.buffer_size) {
            return self.allocate(invalid_input());
        }
        let chunk_size = options.buffer_size.max(256) as usize;
        let available = self
            .options
            .budget
            .max_allocation_bytes
            .saturating_sub(self.usage.allocation_bytes);
        if (chunk_size + 3) as u64 > available {
            return Err(resource::allocation_limit_error(
                self.options.budget.max_allocation_bytes,
                self.usage
                    .allocation_bytes
                    .saturating_add((chunk_size + 3) as u64),
            ));
        }
        let declared_limit = options.max_output_bytes.unwrap_or(usize::MAX as u128);
        let effective_limit = declared_limit
            .min(available as u128)
            .min(usize::MAX as u128) as usize;
        let source = self
            .active_io_handles
            .get_mut(&id)
            .expect("validated scoped Reader");
        let result = decode_reader(
            |bytes| source.read(&self.options.host, &mut self.resource_audit, bytes),
            options,
            chunk_size,
            effective_limit,
        );
        match result {
            Ok(text) => self.allocate(adt("Ok", vec![MirValue::String(text)])),
            Err(DecodeReaderError::Limit) if (effective_limit as u128) < declared_limit => {
                Err(resource::budget_error("allocation")
                    .with_detail("limit", self.options.budget.max_allocation_bytes)
                    .with_detail("unit", "bytes"))
            }
            Err(error) => {
                let (code, message, offset) = match error {
                    DecodeReaderError::Read(error) => {
                        let (code, message) = if self.options.host.has_test_io_fixture() {
                            let code = if error.kind == "UnsupportedPlatform" {
                                "io.unsupported_platform"
                            } else {
                                "io.read_error"
                            };
                            (code, error.message.as_str())
                        } else {
                            ("io.read_error", "decode_stream read failed")
                        };
                        return self.allocate(decode_diagnostic(code, message, 0));
                    }
                    DecodeReaderError::MissingBom => (
                        "text.decode.missing_bom",
                        "decode_stream requires a UTF-8 BOM",
                        0,
                    ),
                    DecodeReaderError::InvalidUtf8(offset) => (
                        "text.decode.invalid_utf8",
                        "decode_stream found invalid UTF-8",
                        offset,
                    ),
                    DecodeReaderError::Limit => (
                        "io.limit_exceeded",
                        "decode_stream decoded output exceeds max_output_bytes",
                        0,
                    ),
                };
                self.allocate(decode_diagnostic(code, message, offset))
            }
        }
    }

    pub(super) fn scoped_flush(&mut self, output: &MirValue) -> Result<MirValue, MirDiagnostic> {
        let Some(id) = self.scoped_io_handle(output, ScopedIoKind::Writer) else {
            return self.allocate(mir_io_error_kind(
                "InvalidInput",
                "Flush",
                "",
                "flush expects an active Writer",
            ));
        };
        let writer = self
            .active_io_handles
            .get_mut(&id)
            .expect("validated scoped Writer");
        let result = writer.flush(&self.options.host, &mut self.resource_audit);
        let value = match result {
            Ok(()) => adt("Ok", vec![MirValue::Unit]),
            Err(error) => mir_io_error_kind(error.kind, "Flush", &writer.path, &error.message),
        };
        self.allocate(value)
    }

    pub(super) fn scoped_write(
        &mut self,
        output: &MirValue,
        bytes: &MirValue,
    ) -> Result<MirValue, MirDiagnostic> {
        let Some(id) = self.scoped_io_handle(output, ScopedIoKind::Writer) else {
            return self.allocate(mir_io_error_kind(
                "InvalidInput",
                "Write",
                "",
                "write expects an active Writer",
            ));
        };
        let Ok(bytes) = mir_bytes_input(bytes) else {
            return self.allocate(mir_io_error_kind(
                "InvalidInput",
                "Write",
                "",
                "write expects Bytes",
            ));
        };
        let writer = self
            .active_io_handles
            .get_mut(&id)
            .expect("確認済みのWriter");
        let value = match writer.write(
            &mut self.options.host,
            &mut self.resource_audit,
            &bytes,
            false,
        ) {
            Ok(count) => adt("Ok", vec![MirValue::Int(count as i128)]),
            Err(error) => mir_io_error_kind(error.kind, "Write", &writer.path, &error.message),
        };
        self.allocate(value)
    }
}

pub(super) enum DecodeReaderError {
    Read(HostIoFailure),
    MissingBom,
    InvalidUtf8(usize),
    Limit,
}

pub(super) fn decode_reader(
    mut read: impl FnMut(&mut [u8]) -> Result<usize, HostIoFailure>,
    options: MirTextDecodeOptions,
    chunk_size: usize,
    output_limit: usize,
) -> Result<String, DecodeReaderError> {
    let mode = if options.invalid_sequence == 0 {
        InvalidSequence::Error
    } else {
        InvalidSequence::Replace
    };
    let mut decoder = IncrementalDecoder::new(output_limit, chunk_size + 3, mode);
    let mut text = String::new();
    let mut buffer = vec![0; chunk_size + 3];
    let mut check_bom = options.bom_handling != 2;
    let mut skipped = 0;
    let mut prefix = 0;
    loop {
        let count =
            read(&mut buffer[prefix..prefix + chunk_size]).map_err(DecodeReaderError::Read)?;
        let mut bytes = &buffer[..prefix + count];
        if check_bom {
            if bytes.len() < 3 && count != 0 {
                prefix = bytes.len();
                continue;
            }
            if let Some(suffix) = bytes.strip_prefix(b"\xef\xbb\xbf") {
                skipped = 3;
                bytes = suffix;
            } else if options.bom_handling == 1 {
                return Err(DecodeReaderError::MissingBom);
            }
            check_bom = false;
        }
        prefix = 0;
        let decode_error = |error| match error {
            StreamError::InvalidUtf8(error) => {
                DecodeReaderError::InvalidUtf8(error.offset.saturating_add(skipped))
            }
            StreamError::OutputLimit(_) => DecodeReaderError::Limit,
            StreamError::Terminal | StreamError::ChunkLimit => {
                unreachable!("active decoder with sized buffer")
            }
        };
        if !bytes.is_empty() {
            text.push_str(&decoder.feed(bytes).map_err(decode_error)?);
        }
        if count == 0 {
            text.push_str(&decoder.finish().map_err(decode_error)?);
            return Ok(text);
        }
    }
}

fn decode_diagnostic(code: &str, message: &str, offset: usize) -> MirValue {
    let MirValue::Record(mut fields) = mir_diagnostic_from_string(message.into()) else {
        unreachable!("Diagnostic is a record")
    };
    let code = MirValue::String(code.into());
    fields.insert("code".into(), mir_some(code.clone()));
    fields.insert("codes".into(), MirValue::Array(vec![code]));
    fields.insert(
        "domain".into(),
        mir_some(adt("DiagnosticDomain.Io", Vec::new())),
    );
    let position = mir_input_position(offset as i128, 1, 1);
    fields.insert(
        "primary".into(),
        MirValue::Record(BTreeMap::from([
            ("start".into(), position.clone()),
            ("end".into(), position),
        ])),
    );
    adt("Err", vec![MirValue::Record(fields)])
}

fn append_close_failure(value: &mut MirValue, failure: &str) -> bool {
    let MirValue::Constructor { name, args } = value else {
        return false;
    };
    if !matches!(name.as_str(), "Err" | "Result::Err") {
        return false;
    }
    let [MirValue::Record(fields)] = args.as_mut_slice() else {
        return false;
    };
    let Some(message) = fields.get_mut("message") else {
        return false;
    };
    let text = match message {
        MirValue::String(text) => text,
        MirValue::SharedString(text) => Arc::make_mut(text),
        _ => return false,
    };
    if !text.is_empty() {
        text.push_str("; ");
    }
    text.push_str(failure);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_program() -> ExecutableMirProgram {
        ExecutableMirProgram::load_json(
            br#"{
            "schema_version":"frontend-mir/0.8",
            "producer":{"name":"reml-frontend","version":"0.0.0"},
            "target_contract":{"name":"reml-backend-mir","version":"0.4"},
            "functions":[{"name":"main","return_type":"i64","body":0,"exprs":[
                {"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":0,"raw":"0","base":"base10"}}}
            ]}]
        }"#,
        )
        .unwrap()
    }

    fn open(mode: &str, path: &str) -> MirValue {
        MirValue::Tuple(vec![mir_path("@Path", path), adt(mode, vec![])])
    }

    fn error_kind(value: MirValue) -> MirValue {
        let Some(Some(MirValue::Record(fields))) = adt_payload(&value, "Err") else {
            panic!("IoError が必要: {value:?}");
        };
        fields["kind"].clone()
    }

    #[test]
    fn standard_io_uses_fixture_for_append_flush_and_handle_invalidation() {
        let program = test_program();
        let mut host = HostMode::deterministic(0);
        assert!(host.set_test_io_fixture(&crate::TestIoFixture {
            files: BTreeMap::from([("file.txt".into(), b"a".to_vec())]),
            operations: BTreeMap::from([(TestIoOperation::Flush, TestIoBehavior::Fail)]),
        }));
        let mut machine = Machine::new(
            &program,
            InterpreterOptions {
                host,
                ..Default::default()
            },
        );
        let created = machine
            .perform_standard_io("open", open("IoOpenMode::Append", "file.txt"))
            .unwrap();
        let writer = adt_payload(&created, "Ok").flatten().expect("writer");
        let input = MirValue::Tuple(vec![
            writer.clone(),
            MirValue::ByteBuffer(b"b".to_vec().into()),
        ]);
        assert_eq!(
            machine.perform_standard_io("write", input).unwrap(),
            adt("Ok", vec![MirValue::Int(1)])
        );
        assert_eq!(
            error_kind(
                machine
                    .perform_standard_io("flush", writer.clone())
                    .unwrap()
            ),
            adt("IoErrorKind::InvalidInput", vec![])
        );
        assert_eq!(
            machine
                .perform_standard_io("close", writer.clone())
                .unwrap(),
            adt("Ok", vec![MirValue::Unit])
        );
        assert_eq!(
            error_kind(machine.perform_standard_io("close", writer).unwrap()),
            adt("IoErrorKind::Closed", vec![])
        );

        let opened = machine
            .perform_standard_io("open", open("IoOpenMode::Read", "file.txt"))
            .unwrap();
        let reader = adt_payload(&opened, "Ok").flatten().expect("reader");
        let result = machine
            .perform_standard_io(
                "read",
                MirValue::Tuple(vec![reader.clone(), MirValue::Int(8)]),
            )
            .unwrap();
        assert_eq!(
            result,
            adt("Ok", vec![MirValue::ByteBuffer(b"ab".to_vec().into())])
        );
        machine.perform_standard_io("close", reader).unwrap();
        assert!(machine.active_io_handles.is_empty());
        let order = machine
            .resource_audit
            .iter()
            .map(|event| {
                (
                    event["operation"].as_str().unwrap(),
                    event["status"].as_str().unwrap(),
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            order,
            [
                ("open", "allowed"),
                ("write", "allowed"),
                ("flush", "injected_failure"),
                ("close", "allowed"),
                ("open", "allowed"),
                ("read", "allowed"),
                ("close", "allowed"),
            ]
        );
    }

    #[test]
    fn standard_io_releases_the_last_owner_without_repeating_explicit_close() {
        let program = test_program();
        let mut host = HostMode::deterministic(0);
        assert!(host.set_test_io_fixture(&crate::TestIoFixture {
            files: BTreeMap::from([("file.txt".into(), b"a".to_vec())]),
            operations: BTreeMap::new(),
        }));
        let mut machine = Machine::new(
            &program,
            InterpreterOptions {
                host,
                ..Default::default()
            },
        );
        let opened = machine
            .perform_standard_io("open", open("IoOpenMode::Read", "file.txt"))
            .unwrap();
        let alias = adt_payload(&opened, "Ok").flatten().unwrap();
        drop(opened);
        machine.close_dropped_io_handles();
        assert_eq!(machine.active_io_handles.len(), 1);

        drop(alias);
        machine.close_dropped_io_handles();
        assert!(machine.active_io_handles.is_empty());

        let opened = machine
            .perform_standard_io("open", open("IoOpenMode::Read", "file.txt"))
            .unwrap();
        let handle = adt_payload(&opened, "Ok").flatten().unwrap();
        machine.perform_standard_io("close", handle).unwrap();
        drop(opened);
        machine.close_dropped_io_handles();
        assert!(machine.active_io_handles.is_empty());
        let operations: Vec<_> = machine
            .resource_audit
            .iter()
            .map(|event| event["operation"].as_str().unwrap())
            .collect();
        assert_eq!(operations, ["open", "close", "open", "close"]);
    }

    #[test]
    fn standard_io_checks_real_grant_stage_and_parent_components_before_open() {
        let program = test_program();
        let host = HostMode::Normal {
            environment: BTreeMap::new(),
        };
        let mut options = InterpreterOptions {
            host,
            ..Default::default()
        };
        options.grant_capability("io.fs.read".into(), CapabilityStage::Beta);
        let mut machine = Machine::new(&program, options);
        let denied = machine
            .perform_standard_io("open", open("IoOpenMode::Read", "file.txt"))
            .unwrap();
        assert_eq!(
            error_kind(denied),
            adt("IoErrorKind::PermissionDenied", vec![])
        );
        assert_eq!(machine.resource_audit[0]["required_stage"], "stable");
        assert_eq!(machine.resource_audit[0]["blocking"], false);
        let invalid_path = machine
            .perform_standard_io("open", open("IoOpenMode::Read", "../file.txt"))
            .unwrap();
        assert_eq!(
            error_kind(invalid_path),
            adt("IoErrorKind::SecurityViolation", vec![])
        );
        assert_eq!(machine.resource_audit.len(), 1);
        assert!(machine.active_io_handles.is_empty());
    }

    #[test]
    fn standard_io_audit_only_records_logs_allowed_by_stage() {
        let program = test_program();
        let mut options = InterpreterOptions::default();
        options.grant_capability("audit.emit".into(), CapabilityStage::Experimental);
        let mut machine = Machine::new(&program, options);
        let event = MirValue::Record(BTreeMap::from([
            ("operation".into(), MirValue::String("stage".into())),
            ("path".into(), mir_none()),
            ("bytes".into(), mir_none()),
            ("capability".into(), mir_none()),
            ("severity".into(), adt("LogLevel::Warn", Vec::new())),
            ("message".into(), mir_none()),
        ]));
        let denied = machine.perform_standard_io("log", event.clone()).unwrap();
        let Some(Some(MirValue::Record(diagnostic))) = adt_payload(&denied, "Err") else {
            panic!("Stage不足の診断が必要");
        };
        assert_eq!(diagnostic["code"], mir_some(MirValue::String("execution.capability.stage_insufficient".into())));
        assert!(machine.resource_audit.is_empty());

        machine.options.grant_capability("audit.emit".into(), CapabilityStage::Beta);
        let logged = machine.perform_standard_io("log", event).unwrap();
        assert_eq!(adt_payload(&logged, "Ok"), Some(Some(MirValue::Unit)));
        let [audit] = machine.resource_audit.as_slice() else {
            panic!("監査は一回だけ必要");
        };
        assert_eq!(audit["metadata"]["severity"], "Warn");
    }
}
