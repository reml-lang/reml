//! マッピングの所有、再マッピングおよび段階別の解放。

#[cfg(unix)]
use std::ffi::CString;
#[cfg(unix)]
use std::fs::File;
use std::fs::OpenOptions;
use std::io;
#[cfg(unix)]
use std::os::fd::{AsRawFd, OwnedFd as OwnedBacking};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
#[cfg(windows)]
use std::os::windows::io::OwnedHandle as OwnedBacking;
use std::path::Path;
use std::ptr::{self, NonNull};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};

#[cfg(unix)]
use super::resource_provider;

#[cfg(windows)]
mod windows;

pub(super) struct UnmapFailure {
    pub(super) reason: io::Error,
    pub(super) known_live: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MemoryErrorKind {
    PermissionDenied,
    InvalidArgument,
    OutOfMemory,
    AlignmentError,
    AlreadyExists,
    NotFound,
    Unsupported,
    PolicyViolation,
    SystemFailure,
}

impl MemoryErrorKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::PermissionDenied => "permission_denied",
            Self::InvalidArgument => "invalid_argument",
            Self::OutOfMemory => "out_of_memory",
            Self::AlignmentError => "alignment_error",
            Self::AlreadyExists => "already_exists",
            Self::NotFound => "not_found",
            Self::Unsupported => "unsupported",
            Self::PolicyViolation => "policy_violation",
            Self::SystemFailure => "system_failure",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReleaseStage {
    CloseBacking,
    Unmap,
}

impl ReleaseStage {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::CloseBacking => "close_backing",
            Self::Unmap => "unmap",
        }
    }
}

#[derive(Debug)]
pub(crate) struct MemoryError {
    pub(crate) kind: MemoryErrorKind,
    pub(crate) message: String,
    pub(crate) errno: Option<i32>,
    pub(crate) stage: Option<ReleaseStage>,
}

impl MemoryError {
    pub(crate) fn new(kind: MemoryErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            errno: None,
            stage: None,
        }
    }

    fn os(error: io::Error) -> Self {
        let errno = error.raw_os_error();
        let kind = match error.kind() {
            io::ErrorKind::PermissionDenied => MemoryErrorKind::PermissionDenied,
            io::ErrorKind::InvalidInput => MemoryErrorKind::InvalidArgument,
            io::ErrorKind::OutOfMemory => MemoryErrorKind::OutOfMemory,
            io::ErrorKind::AlreadyExists => MemoryErrorKind::AlreadyExists,
            io::ErrorKind::NotFound => MemoryErrorKind::NotFound,
            io::ErrorKind::Unsupported => MemoryErrorKind::Unsupported,
            _ => MemoryErrorKind::SystemFailure,
        };
        Self {
            kind,
            errno,
            message: error.to_string(),
            stage: None,
        }
    }

    fn release(error: io::Error, stage: ReleaseStage) -> Self {
        Self {
            stage: Some(stage),
            ..Self::os(error)
        }
    }
}

pub(crate) type Result<T> = std::result::Result<T, MemoryError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Protection {
    ReadOnly,
    ReadWrite,
}

#[cfg(unix)]
impl Protection {
    fn flags(self) -> libc::c_int {
        match self {
            Self::ReadOnly => libc::PROT_READ,
            Self::ReadWrite => libc::PROT_READ | libc::PROT_WRITE,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    Anonymous,
    FilePrivate,
    FileShared,
    SharedMemory,
    UnnamedSharedMemory,
}

struct View {
    ptr: NonNull<u8>,
    len: usize,
    #[cfg(windows)]
    base: NonNull<u8>,
}

// SAFETY: Viewは生ポインタを公開しない。アクセスは所有値を保持した側が同期する。
// 解放スレッドへ送る時点で利用側は領域へのアクセスを終えている。
unsafe impl Send for View {}

#[derive(Default)]
struct Resources {
    view: Option<View>,
    backing: Option<OwnedBacking>,
}

trait ReleaseOps {
    fn close_backing(&mut self, backing: OwnedBacking) -> io::Result<()>;
    fn unmap(&mut self, view: &View) -> std::result::Result<(), UnmapFailure>;
}

enum PlatformRelease {
    Explicit,
    Cleanup,
}

impl ReleaseOps for PlatformRelease {
    fn close_backing(&mut self, backing: OwnedBacking) -> io::Result<()> {
        // 解放の応答が失敗でも、OSの番号の再利用と競合するため所有権を取り戻さない。
        #[cfg(unix)]
        return resource_provider::close(backing, matches!(self, Self::Cleanup));
        #[cfg(windows)]
        windows::close(backing, matches!(self, Self::Cleanup))
    }

    fn unmap(&mut self, view: &View) -> std::result::Result<(), UnmapFailure> {
        #[cfg(unix)]
        return resource_provider::unmap(
            view.ptr.as_ptr().cast(),
            view.len,
            matches!(self, Self::Cleanup),
        );
        #[cfg(windows)]
        windows::unmap(view.base, matches!(self, Self::Cleanup))
    }
}

impl Resources {
    fn release(&mut self, ops: &mut impl ReleaseOps) -> Result<()> {
        if let Some(fd) = self.backing.take() {
            ops.close_backing(fd)
                .map_err(|error| MemoryError::release(error, ReleaseStage::CloseBacking))?;
        }
        if let Some(view) = self.view.take() {
            if let Err(failure) = ops.unmap(&view) {
                if failure.known_live {
                    self.view = Some(view);
                }
                return Err(MemoryError::release(failure.reason, ReleaseStage::Unmap));
            }
        }
        Ok(())
    }

    fn has_pending(&self) -> bool {
        self.view.is_some() || self.backing.is_some()
    }
}

pub(crate) struct Memory {
    origin: Origin,
    protection: Protection,
    resources: Resources,
    cleanup: mpsc::Sender<Resources>,
}

impl Memory {
    pub(crate) fn anonymous(len: usize, protection: Protection) -> Result<Self> {
        Self::map(
            len,
            protection,
            Origin::Anonymous,
            None,
            0,
            cleanup_sender()?,
        )
    }

    pub(crate) fn file(
        path: &Path,
        len: Option<usize>,
        offset: u64,
        shared: bool,
        protection: Protection,
    ) -> Result<Self> {
        if !offset.is_multiple_of(page_size()?) {
            return Err(MemoryError::new(
                MemoryErrorKind::AlignmentError,
                "ファイルのオフセットがページ境界にありません",
            ));
        }
        if offset > i64::MAX as u64 {
            return Err(bad_range());
        }
        let cleanup = cleanup_sender()?;
        let mut options = OpenOptions::new();
        options
            .read(true)
            .write(shared && protection == Protection::ReadWrite);
        #[cfg(unix)]
        options.custom_flags(libc::O_NONBLOCK);
        let file = options.open(path).map_err(MemoryError::os)?;
        let metadata = file.metadata().map_err(MemoryError::os)?;
        let available = metadata.len().checked_sub(offset).ok_or_else(bad_range)?;
        let len = match len {
            Some(len) => len,
            None => available.try_into().map_err(|_| bad_range())?,
        };
        if !metadata.is_file() || available < len as u64 {
            return Err(bad_range());
        }
        let origin = if shared {
            Origin::FileShared
        } else {
            Origin::FilePrivate
        };
        Self::map(len, protection, origin, Some(file.into()), offset, cleanup)
    }

    #[cfg(unix)]
    pub(crate) fn shared(
        name: Option<&str>,
        len: usize,
        create: bool,
        protection: Protection,
    ) -> Result<Self> {
        validate_len(len)?;
        let size: libc::off_t = len.try_into().map_err(|_| bad_range())?;
        let cleanup = cleanup_sender()?;
        let Some(name) = name else {
            if create {
                return Self::map(
                    len,
                    protection,
                    Origin::UnnamedSharedMemory,
                    None,
                    0,
                    cleanup,
                );
            }
            return Err(MemoryError::new(
                MemoryErrorKind::InvalidArgument,
                "既存の共有領域へ接続するには名前が必要です",
            ));
        };
        let name = CString::new(validate_shared_name(name)?).map_err(|_| bad_range())?;
        let access = if create || protection == Protection::ReadWrite {
            libc::O_RDWR
        } else {
            libc::O_RDONLY
        };
        let flags = if create {
            access | libc::O_CREAT | libc::O_EXCL
        } else {
            access
        };
        let file =
            File::from(resource_provider::open_shared(&name, flags).map_err(MemoryError::os)?);
        let result = (|| {
            if create {
                cvt(unsafe { libc::ftruncate(file.as_raw_fd(), size) }).map_err(MemoryError::os)?;
            } else if file.metadata().map_err(MemoryError::os)?.len() < len as u64 {
                return Err(bad_range());
            }
            Self::map(
                len,
                protection,
                Origin::SharedMemory,
                Some(file.into()),
                0,
                cleanup,
            )
        })();
        if create && result.is_err() {
            // この呼出しがO_EXCLで作成した名前の初期化を取り消す。
            let _ = resource_provider::unlink_shared(&name);
        }
        result
    }

    #[cfg(windows)]
    pub(crate) fn shared(
        name: Option<&str>,
        len: usize,
        create: bool,
        protection: Protection,
    ) -> Result<Self> {
        validate_len(len)?;
        let cleanup = cleanup_sender()?;
        match name {
            Some(name) => Ok(Self {
                origin: Origin::SharedMemory,
                protection,
                resources: windows::open_shared(
                    validate_shared_name(name)?,
                    len,
                    create,
                    protection,
                )?,
                cleanup,
            }),
            None if create => Self::map(
                len,
                protection,
                Origin::UnnamedSharedMemory,
                None,
                0,
                cleanup,
            ),
            None => Err(MemoryError::new(
                MemoryErrorKind::InvalidArgument,
                "既存の共有領域へ接続するには名前が必要です",
            )),
        }
    }

    fn map(
        len: usize,
        protection: Protection,
        origin: Origin,
        backing: Option<OwnedBacking>,
        offset: u64,
        cleanup: mpsc::Sender<Resources>,
    ) -> Result<Self> {
        validate_len(len)?;
        #[cfg(unix)]
        let resources = Self::posix_map(len, protection, origin, backing, offset)?;
        #[cfg(windows)]
        let resources = windows::map(len, protection, origin, backing.as_ref(), offset)?;
        Ok(Self {
            origin,
            protection,
            resources,
            cleanup,
        })
    }

    #[cfg(unix)]
    fn posix_map(
        len: usize,
        protection: Protection,
        origin: Origin,
        backing: Option<OwnedBacking>,
        offset: u64,
    ) -> Result<Resources> {
        let flags = match origin {
            Origin::Anonymous => libc::MAP_PRIVATE | libc::MAP_ANON,
            Origin::UnnamedSharedMemory => libc::MAP_SHARED | libc::MAP_ANON,
            Origin::FilePrivate => libc::MAP_PRIVATE,
            Origin::FileShared | Origin::SharedMemory => libc::MAP_SHARED,
        };
        let fd = backing.as_ref().map_or(-1, AsRawFd::as_raw_fd);
        let offset = libc::off_t::try_from(offset).map_err(|_| bad_range())?;
        let addr = resource_provider::map(len, protection.flags(), flags, fd, offset)
            .map_err(MemoryError::os)?;
        let Some(ptr) = NonNull::new(addr.cast()) else {
            let _ = resource_provider::unmap(addr, len, true);
            return Err(MemoryError::new(
                MemoryErrorKind::SystemFailure,
                "マッピングにNULLアドレスが割り当てられました",
            ));
        };
        Ok(Resources {
            view: Some(View { ptr, len }),
            backing,
        })
    }

    pub(crate) fn shared_backing(&self) -> bool {
        matches!(
            self.origin,
            Origin::SharedMemory | Origin::UnnamedSharedMemory
        )
    }

    pub(crate) fn len(&self) -> usize {
        self.view().len
    }

    fn view(&self) -> &View {
        self.resources.view.as_ref().expect("所有中の領域")
    }

    fn bytes(&self, start: usize, len: usize) -> Result<*mut u8> {
        if start.checked_add(len).is_none_or(|end| end > self.len()) {
            return Err(bad_range());
        }
        Ok(unsafe { self.view().ptr.as_ptr().add(start) })
    }

    /// 呼出し側は共有オブジェクトやファイルを参照中に切り詰めない。
    pub(crate) unsafe fn read(&self, offset: usize, len: usize) -> Result<Vec<u8>> {
        let start = self.bytes(offset, len)?;
        let mut result = Vec::new();
        result
            .try_reserve_exact(len)
            .map_err(|error| MemoryError::new(MemoryErrorKind::OutOfMemory, error.to_string()))?;
        for index in 0..len {
            result.push(unsafe { AtomicU8::from_ptr(start.add(index)) }.load(Ordering::Relaxed));
        }
        Ok(result)
    }

    /// 呼出し側は共有オブジェクトやファイルを参照中に切り詰めない。
    pub(crate) unsafe fn write(&mut self, offset: usize, bytes: &[u8]) -> Result<()> {
        if self.protection == Protection::ReadOnly {
            return Err(MemoryError::new(
                MemoryErrorKind::PermissionDenied,
                "領域は読み取り専用です",
            ));
        }
        let start = self.bytes(offset, bytes.len())?;
        for (index, &byte) in bytes.iter().enumerate() {
            unsafe { AtomicU8::from_ptr(start.add(index)) }.store(byte, Ordering::Relaxed);
        }
        Ok(())
    }

    pub(crate) fn remap(&mut self, len: usize) -> Result<()> {
        validate_len(len)?;
        if self.origin != Origin::Anonymous {
            return Err(MemoryError::new(
                MemoryErrorKind::Unsupported,
                "この提供元の再マッピングは非共有の匿名領域に対応します",
            ));
        }
        if len == self.len() {
            return Ok(());
        }
        let mut replacement = Self::map(
            len,
            Protection::ReadWrite,
            Origin::Anonymous,
            None,
            0,
            self.cleanup.clone(),
        )?;
        unsafe {
            ptr::copy_nonoverlapping(
                self.view().ptr.as_ptr(),
                replacement.view().ptr.as_ptr(),
                self.len().min(len),
            );
        }
        if self.protection == Protection::ReadOnly {
            let view = replacement.view();
            #[cfg(unix)]
            resource_provider::protect(
                view.ptr.as_ptr().cast(),
                view.len,
                Protection::ReadOnly.flags(),
            )
            .map_err(MemoryError::os)?;
            #[cfg(windows)]
            windows::protect_read_only(view).map_err(MemoryError::os)?;
            replacement.protection = Protection::ReadOnly;
        }
        // 元の領域を解放する前に、新しい領域と保護設定をすべて用意する。
        drop(std::mem::replace(self, replacement));
        Ok(())
    }

    pub(crate) fn release(mut self) -> Result<()> {
        self.release_with(&mut PlatformRelease::Explicit)
    }

    fn release_with(&mut self, ops: &mut impl ReleaseOps) -> Result<()> {
        let result = self.resources.release(ops);
        if self.resources.has_pending() {
            // この時点で残っているのは、解放されていないと確認できた部品だけ。
            let _ = self.cleanup.send(std::mem::take(&mut self.resources));
        }
        result
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        if let Err(error) = self.release_with(&mut PlatformRelease::Cleanup) {
            record_cleanup_error(&error);
        }
        #[cfg(windows)]
        if self.origin == Origin::SharedMemory {
            windows::collect_retired();
        }
    }
}

pub(crate) fn shared_unlink(name: &str) -> Result<()> {
    let name = validate_shared_name(name)?;
    #[cfg(unix)]
    return resource_provider::unlink_shared(&CString::new(name).map_err(|_| bad_range())?)
        .map_err(MemoryError::os);
    #[cfg(windows)]
    windows::unlink_shared(name)
}

fn validate_shared_name(name: &str) -> Result<&str> {
    if !name
        .strip_prefix('/')
        .is_some_and(|leaf| !leaf.is_empty() && !leaf.contains('/'))
    {
        return Err(MemoryError::new(
            MemoryErrorKind::InvalidArgument,
            "共有メモリ名には /name を指定してください",
        ));
    }
    if name.contains('\0') {
        return Err(MemoryError::new(
            MemoryErrorKind::InvalidArgument,
            "共有メモリ名にNULを含められません",
        ));
    }
    Ok(name)
}

fn page_size() -> Result<u64> {
    #[cfg(unix)]
    {
        let size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        if size <= 0 {
            return Err(MemoryError::os(io::Error::last_os_error()));
        }
        Ok(size as u64)
    }
    #[cfg(windows)]
    Ok(u64::from(windows::system_info().page_size))
}

fn validate_len(len: usize) -> Result<()> {
    if len == 0 || len > isize::MAX as usize {
        return Err(bad_range());
    }
    Ok(())
}

fn bad_range() -> MemoryError {
    MemoryError::new(MemoryErrorKind::InvalidArgument, "メモリ範囲が無効です")
}

#[cfg(unix)]
fn cvt(result: libc::c_int) -> io::Result<()> {
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn cleanup_sender() -> Result<mpsc::Sender<Resources>> {
    static CLEANUP: OnceLock<Mutex<Option<mpsc::Sender<Resources>>>> = OnceLock::new();
    let mut slot = CLEANUP.get_or_init(|| Mutex::new(None)).lock().unwrap();
    if let Some(sender) = slot.as_ref() {
        return Ok(sender.clone());
    }
    let (sender, receiver) = mpsc::channel::<Resources>();
    std::thread::Builder::new()
        .name("reml-memory-cleanup".into())
        .spawn(move || {
            while let Ok(mut resources) = receiver.recv() {
                while resources.has_pending() {
                    if let Err(error) = resources.release(&mut PlatformRelease::Cleanup) {
                        record_cleanup_error(&error);
                    }
                }
            }
        })
        .map_err(MemoryError::os)?;
    *slot = Some(sender.clone());
    Ok(sender)
}

fn record_cleanup_error(error: &MemoryError) {
    record_outcome("memory.cleanup", "runtime", Some(error));
}

pub(crate) fn record_outcome(event: &str, operation: &str, error: Option<&MemoryError>) {
    use crate::audit::{AuditEnvelope, AuditEvent};
    use ::time::{format_description::well_known::Rfc3339, OffsetDateTime};
    use serde_json::json;

    let mut envelope = AuditEnvelope::new();
    envelope.capability = Some("memory".into());
    envelope.insert_metadata("event.domain", json!("platform.system"));
    envelope.insert_metadata("event.kind", json!(event));
    envelope.insert_metadata("memory.operation", json!(operation));
    envelope.insert_metadata(
        "memory.stage",
        json!(error
            .and_then(|error| error.stage)
            .map(ReleaseStage::as_str)),
    );
    envelope.insert_metadata(
        "memory.error_kind",
        json!(error.map(|error| error.kind.as_str())),
    );
    envelope.insert_metadata("memory.errno", json!(error.and_then(|error| error.errno)));
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    crate::capability::CapabilityRegistry::registry()
        .record_capability_audit_event(AuditEvent::new(timestamp, envelope));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remap_preserves_bytes_after_refusal_and_exposes_the_new_extent() {
        let mut memory = Memory::anonymous(32, Protection::ReadWrite).unwrap();
        unsafe { memory.write(3, b"saved") }.unwrap();
        assert_eq!(
            memory.remap(0).unwrap_err().kind,
            MemoryErrorKind::InvalidArgument
        );
        assert_eq!(memory.len(), 32);
        assert_eq!(unsafe { memory.read(3, 5) }.unwrap(), b"saved");

        memory.remap(8192).unwrap();
        assert_eq!(unsafe { memory.read(3, 5) }.unwrap(), b"saved");
        assert_eq!(unsafe { memory.read(4096, 4) }.unwrap(), [0; 4]);
        memory.remap(8).unwrap();
        assert_eq!(unsafe { memory.read(3, 5) }.unwrap(), b"saved");
        assert_eq!(
            unsafe { memory.read(8, 1) }.unwrap_err().kind,
            MemoryErrorKind::InvalidArgument
        );
        memory.release().unwrap();
    }

    #[test]
    fn remap_refuses_to_change_the_file_mapping_and_keeps_its_private_bytes() {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), b"backing").unwrap();
        let mut memory = Memory::file(file.path(), None, 0, false, Protection::ReadWrite).unwrap();
        unsafe { memory.write(0, b"private") }.unwrap();
        assert_eq!(
            memory.remap(8192).unwrap_err().kind,
            MemoryErrorKind::Unsupported
        );
        assert_eq!(memory.len(), 7);
        assert_eq!(unsafe { memory.read(0, 7) }.unwrap(), b"private");
        memory.release().unwrap();
        assert_eq!(std::fs::read(file.path()).unwrap(), b"backing");
    }

    #[test]
    fn both_shared_views_survive_removing_the_name_and_closing_one_handle() {
        struct Unlink(String);
        impl Drop for Unlink {
            fn drop(&mut self) {
                let _ = shared_unlink(&self.0);
            }
        }
        let name = format!("/reml-n181-rust-{}", std::process::id());
        let mut first = Memory::shared(Some(&name), 64, true, Protection::ReadWrite).unwrap();
        let _cleanup = Unlink(name.clone());
        let duplicate = Memory::shared(Some(&name), 64, true, Protection::ReadWrite);
        assert!(matches!(duplicate, Err(error) if error.kind == MemoryErrorKind::AlreadyExists));
        let second = Memory::shared(Some(&name), 64, false, Protection::ReadOnly).unwrap();
        shared_unlink(&name).unwrap();
        let missing = Memory::shared(Some(&name), 64, false, Protection::ReadOnly);
        assert!(matches!(missing, Err(error) if error.kind == MemoryErrorKind::NotFound));
        let replacement = Memory::shared(Some(&name), 64, true, Protection::ReadWrite).unwrap();
        assert!(first.shared_backing() && second.shared_backing());
        unsafe { first.write(0, b"shared") }.unwrap();
        first.release().unwrap();
        assert_eq!(unsafe { second.read(0, 6) }.unwrap(), b"shared");
        assert_eq!(unsafe { replacement.read(0, 6) }.unwrap(), [0; 6]);
        second.release().unwrap();
        replacement.release().unwrap();
        let reopened = Memory::shared(Some(&name), 64, false, Protection::ReadOnly).unwrap();
        reopened.release().unwrap();
    }

    #[test]
    fn failed_close_hands_off_only_the_unreleased_view() {
        #[cfg(unix)]
        const IO_ERROR: i32 = libc::EIO;
        #[cfg(windows)]
        const IO_ERROR: i32 = 31;
        struct Fault {
            closed: usize,
            unmapped: usize,
        }
        impl ReleaseOps for Fault {
            fn close_backing(&mut self, fd: OwnedBacking) -> io::Result<()> {
                self.closed += 1;
                PlatformRelease::Cleanup.close_backing(fd)?;
                Err(io::Error::from_raw_os_error(IO_ERROR))
            }
            fn unmap(&mut self, view: &View) -> std::result::Result<(), UnmapFailure> {
                self.unmapped += 1;
                PlatformRelease::Cleanup.unmap(view)
            }
        }
        let file = tempfile::NamedTempFile::new().unwrap();
        file.as_file().set_len(32).unwrap();
        let mut memory = Memory::file(file.path(), None, 0, false, Protection::ReadOnly).unwrap();
        let (send, receive) = mpsc::channel();
        memory.cleanup = send;
        let mut fault = Fault {
            closed: 0,
            unmapped: 0,
        };
        let error = memory.release_with(&mut fault).unwrap_err();
        assert_eq!(error.stage, Some(ReleaseStage::CloseBacking));
        assert_eq!(error.errno, Some(IO_ERROR));
        assert_eq!(fault.closed, 1);
        assert_eq!(fault.unmapped, 0);
        assert!(!memory.resources.has_pending());
        drop(memory);

        let mut pending = receive.recv().unwrap();
        assert!(pending.backing.is_none());
        assert!(pending.view.is_some());
        pending.release(&mut fault).unwrap();
        pending.release(&mut fault).unwrap();
        assert_eq!(fault.closed, 1);
        assert_eq!(fault.unmapped, 1);
    }

    #[test]
    fn uncertain_unmap_is_reported_without_retrying_its_address() {
        #[cfg(unix)]
        const IO_ERROR: i32 = libc::EIO;
        #[cfg(windows)]
        const IO_ERROR: i32 = 31;
        struct Fault;
        impl ReleaseOps for Fault {
            fn close_backing(&mut self, backing: OwnedBacking) -> io::Result<()> {
                PlatformRelease::Cleanup.close_backing(backing)
            }

            fn unmap(&mut self, view: &View) -> std::result::Result<(), UnmapFailure> {
                PlatformRelease::Cleanup
                    .unmap(view)
                    .unwrap_or_else(|error| panic!("{}", error.reason));
                Err(UnmapFailure {
                    reason: io::Error::from_raw_os_error(IO_ERROR),
                    known_live: false,
                })
            }
        }
        let mut memory = Memory::anonymous(32, Protection::ReadOnly).unwrap();
        let (send, receive) = mpsc::channel();
        memory.cleanup = send;

        let error = memory.release_with(&mut Fault).unwrap_err();
        assert_eq!(error.stage, Some(ReleaseStage::Unmap));
        assert_eq!(error.errno, Some(IO_ERROR));
        assert!(!memory.resources.has_pending());
        assert!(matches!(receive.try_recv(), Err(mpsc::TryRecvError::Empty)));
    }

    #[cfg(windows)]
    #[test]
    fn windows_file_views_keep_a_page_aligned_displacement() {
        use std::io::{Seek, SeekFrom, Write};

        let mut file = tempfile::NamedTempFile::new().unwrap();
        let offset = page_size().unwrap();
        file.seek(SeekFrom::Start(offset)).unwrap();
        file.write_all(b"original").unwrap();
        let mut writer =
            Memory::file(file.path(), Some(8), offset, true, Protection::ReadWrite).unwrap();
        let reader = Memory::file(file.path(), None, offset, true, Protection::ReadOnly).unwrap();
        assert_eq!(unsafe { reader.read(0, 8) }.unwrap(), b"original");
        unsafe { writer.write(0, b"in-place") }.unwrap();
        writer.release().unwrap();
        assert_eq!(unsafe { reader.read(0, 8) }.unwrap(), b"in-place");
        reader.release().unwrap();
    }
}
