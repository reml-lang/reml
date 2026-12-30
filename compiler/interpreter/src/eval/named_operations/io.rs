//! I/O operations. The shared entry point handles events and capability checks.
use super::super::*;
use crate::eval::scoped_io::{test_io_attempt, write_read_prefix, ScopedIoKind};
use crate::TestIoOperation;
use reml_runtime_core::file_changes::{self, AtomicWriteError, Durability, Entry};
use reml_runtime_core::path::EffectiveStyle;
use reml_runtime_core::rooted_io::{inspect_symlink, DirectoryRoot, RootedError, Symlinks};
use std::path::Path;

fn stdio_writer(value: &MirValue) -> Option<&'static str> {
    match value {
        MirValue::Constructor { name, args } if args.is_empty() => match name.as_str() {
            "@Stdout" => Some("stdout"),
            "@Stderr" => Some("stderr"),
            _ => None,
        },
        _ => None,
    }
}

fn stdio_writer_operation(name: &str, args: &[MirValue]) -> Option<&'static str> {
    if matches!(
        name,
        "std.io.Writer.write" | "std.io.Writer.flush" | "std.io.stream.write"
            | "std.io.stream.write_all" | "std.io.stream.flush"
    ) {
        args.first().and_then(stdio_writer)
    } else {
        None
    }
}

pub(super) fn is_stdio_operation(name: &str, args: &[MirValue]) -> bool {
    matches!(
        name,
        "std.io.print" | "std.io.println" | "std.io.eprintln" | "std.io.eprintln_error"
            | "std.io.stdout" | "std.io.stderr"
    ) || stdio_writer_operation(name, args).is_some()
}

fn stdio_result(result: Result<MirValue, HostIoFailure>, operation: &str) -> MirValue {
    match result {
        Ok(value) => adt("Ok", vec![value]),
        Err(error) => adt(
            "Err",
            vec![mir_io_error_record(
                error.kind,
                operation,
                None,
                &error.message,
                adt("None", vec![]),
            )],
        ),
    }
}

pub(super) fn fixture_file_operation(name: &str) -> bool {
    matches!(
        name,
        "std.io.decode_options_default"
            | "std.io.decode_stream"
            | "std.io.with_reader"
            | "std.io.with_lines"
            | "std.io.reader_open"
            | "std.io.read_line"
            | "std.io.stream.read"
            | "std.io.stream.read_exact"
            | "std.io.with_writer"
            | "std.io.Reader.read"
            | "std.io.Reader.read_exact"
            | "std.io.Writer.write"
            | "std.io.Writer.flush"
            | "std.io.stream.copy"
            | "std.io.read_bytes"
            | "std.io.write_bytes"
            | "std.io.read_text"
            | "std.io.write_text"
            | "std.io.write_text_with_options"
            | "std.io.append_text"
            | "std.io.fs.same_file"
            | "std.io.fs.inspect_symlink"
            | "std.io.fs.open_root"
            | "std.io.fs.open_under"
            | "std.path.exists"
            | "std.io.fs.copy_file"
            | "std.io.fs.move_path"
            | "std.io.fs.atomic_replace"
            | "std.io.fs.with_atomic_writer"
            | "std.io.fs.write_atomic"
    )
}

impl From<RootedError> for HostIoFailure {
    fn from(error: RootedError) -> Self {
        match error {
            RootedError::OutsideRoot => Self::new("OutsideRoot", "path leaves the directory root"),
            RootedError::SymlinkForbidden => {
                Self::new("SymlinkForbidden", "path contains a forbidden symbolic link")
            }
            RootedError::Unsupported => {
                Self::new("UnsupportedPlatform", "required path resolution is unavailable")
            }
            RootedError::Io(error) => Self::from_io(error),
        }
    }
}

#[cfg(all(unix, not(target_family = "wasm")))]
fn same_file<'a>(left: &'a str, right: &'a str) -> Result<bool, (&'a str, HostIoFailure)> {
    use std::os::unix::fs::MetadataExt;

    let left = std::fs::metadata(left).map_err(|error| (left, HostIoFailure::from_io(error)))?;
    let right = std::fs::metadata(right).map_err(|error| (right, HostIoFailure::from_io(error)))?;
    Ok(left.dev() == right.dev() && left.ino() == right.ino())
}

#[cfg(not(all(unix, not(target_family = "wasm"))))]
fn same_file<'a>(left: &'a str, _: &'a str) -> Result<bool, (&'a str, HostIoFailure)> {
    Err((
        left,
        HostIoFailure::new(
            "UnsupportedPlatform",
            "file identity is unavailable on this host",
        ),
    ))
}

fn change_path(value: &MirValue) -> std::io::Result<&Path> {
    if let Some(text) = mir_path_text(value, "@Path") {
        if valid_path_text(text) && mir_path_style(value) == Some(EffectiveStyle::native()) {
            return Ok(Path::new(text));
        }
    }
    Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "expected a non-empty Path in the host format"))
}

fn change_failure(path: &MirValue, operation: &str, error: std::io::Error) -> MirValue {
    let failure = match error.kind() {
        std::io::ErrorKind::AlreadyExists => HostIoFailure::new("AlreadyExists", error.to_string()),
        std::io::ErrorKind::CrossesDevices => HostIoFailure::new("CrossDevice", error.to_string()),
        _ => HostIoFailure::from_io(error),
    };
    let mut record = mir_io_error_record(
        failure.kind, operation, None, &failure.message, adt("None", vec![]),
    );
    if let MirValue::Record(fields) = &mut record {
        fields.insert("path".into(), adt("Some", vec![path.clone()]));
    }
    record
}

impl Machine<'_> {
    fn require_path_host(&self) -> std::io::Result<()> {
        if matches!(&self.options.host, HostMode::Normal { .. })
            && !matches!(self.options.profile, ExecutionProfileId::Deterministic | ExecutionProfileId::Const)
        {
            Ok(())
        } else {
            Err(std::io::ErrorKind::Unsupported.into())
        }
    }

    fn call_file_change(
        &mut self, function: usize, expr: &MirWireExpr, name: &str, args: &[MirValue],
    ) -> Result<MirValue, MirDiagnostic> {
        let operation = name.rsplit('.').next().unwrap_or(name);
        let mismatch = || {
            at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.type_contract_missing",
                "filesystem change argument mismatch",
            )
        };
        let value = match (name, args) {
            ("std.io.fs.write_atomic", [destination, contents, MirValue::Constructor { name, args }])
                if args.is_empty() =>
            {
                let durability = match constructor_leaf(name) {
                    "VisibilityOnly" => Durability::VisibilityOnly,
                    "Sync" => Durability::Sync,
                    _ => return Err(mismatch()),
                };
                let contents = mir_bytes_input(contents).map_err(|_| mismatch())?;
                let result = (|| {
                    let path = change_path(destination).map_err(AtomicWriteError::BeforeReplace)?;
                    self.require_path_host().map_err(AtomicWriteError::BeforeReplace)?;
                    self.record_external_effect("std.io.fs.write_atomic", path.to_str());
                    file_changes::write_atomic(path, &contents, durability)
                })();
                match result {
                    Ok(()) => adt("Ok", vec![MirValue::Unit]),
                    Err(error) => {
                        let (tag, cause) = match error {
                            AtomicWriteError::BeforeReplace(cause) => ("AtomicWriteError::BeforeReplace", cause),
                            AtomicWriteError::AfterReplace(cause) => ("AtomicWriteError::AfterReplace", cause),
                        };
                        adt("Err", vec![adt(tag, vec![change_failure(destination, operation, cause)])])
                    }
                }
            }
            ("std.io.fs.copy_file" | "std.io.fs.move_path" | "std.io.fs.atomic_replace", [source, destination]) => {
                use file_changes::ChangeError;
                let result = (|| {
                    let source = change_path(source).map_err(ChangeError::source)?;
                    let destination = change_path(destination).map_err(ChangeError::destination)?;
                    self.require_path_host().map_err(ChangeError::destination)?;
                    self.record_external_effect(name, destination.to_str());
                    match name {
                        "std.io.fs.copy_file" => file_changes::copy_file(source, destination)
                            .map(|count| MirValue::UInt(u128::from(count))),
                        "std.io.fs.move_path" => file_changes::move_path(source, destination).map(|()| MirValue::Unit),
                        _ => file_changes::atomic_replace(source, destination).map(|()| MirValue::Unit),
                    }
                })();
                match result {
                    Ok(value) => adt("Ok", vec![value]),
                    Err(error) => {
                        let path = match error.entry {
                            Entry::Source => source,
                            Entry::Destination => destination,
                        };
                        adt("Err", vec![change_failure(path, operation, error.cause)])
                    }
                }
            }
            _ => return Err(mismatch()),
        };
        self.allocate(value)
    }

    fn call_atomic_writer(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        args: &[MirValue],
    ) -> Result<MirValue, MirDiagnostic> {
        let [destination, callback] = args else {
            return Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.type_contract_missing",
                "with_atomic_writer には Path とコールバックが必要です",
            ));
        };
        let prepared = (|| {
            let path = change_path(destination)?;
            self.require_path_host()?;
            self.record_external_effect("std.io.fs.with_atomic_writer", path.to_str());
            file_changes::AtomicWriter::prepare(path)
        })();
        let (stage, file, path) = match prepared {
            Ok(prepared) => prepared,
            Err(error) => {
                return self.allocate(adt(
                    "Err",
                    vec![change_failure(destination, "OpenWrite", error)],
                ));
            }
        };
        let result = self.call_staged_writer(
            function,
            expr,
            path.to_string_lossy().into_owned(),
            file,
            callback.clone(),
        );
        let destination = destination.clone();
        let result = self.after_value(result, move |machine, value| {
            if adt_payload(&value, "Ok").is_none() {
                return Ok(Flow::Continue(value));
            }
            machine.safe_point()?;
            match stage.commit() {
                Ok(()) => Ok(Flow::Continue(value)),
                Err(error) => machine
                    .allocate(adt(
                        "Err",
                        vec![change_failure(&destination, "atomic_replace", error)],
                    ))
                    .map(Flow::Continue),
            }
        });
        Self::value_from_flow(result)
    }

    fn call_host_path_io(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: &[MirValue],
    ) -> Result<MirValue, MirDiagnostic> {
        let mismatch = || {
            at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.type_contract_missing",
                "host filesystem argument mismatch",
            )
        };
        let (path, root_options) = match args {
            [path] => (path, None),
            [MirValue::DirectoryRoot(root), child, options] => (child, Some((root, options))),
            _ => return Err(mismatch()),
        };
        let operation = name.rsplit('.').next().unwrap_or(name);
        let text = mir_path_text(path, "@Path").ok_or_else(&mismatch)?;
        if let Some(error) = mir_io_path_style_error(path, operation) {
            return self.allocate(error);
        }
        let failure = |error: HostIoFailure| {
            mir_io_error_kind(error.kind, operation, text, &error.message)
        };
        if !valid_path_text(text) {
            return self.allocate(failure(HostIoFailure::new(
                "InvalidInput",
                "expected a non-empty path without NUL",
            )));
        }
        if self.require_path_host().is_err() {
            return self.allocate(failure(RootedError::Unsupported.into()));
        }
        self.record_external_effect(name, Some(text));
        let outcome = match (name, root_options) {
            ("std.path.exists", None) => std::fs::exists(text)
                .map(MirValue::Bool)
                .map_err(RootedError::from),
            ("std.io.fs.open_root", None) => DirectoryRoot::open(Path::new(text)).map(|root| {
                MirValue::DirectoryRoot(Rc::new(crate::MirDirectoryRoot(root)))
            }),
            ("std.io.fs.inspect_symlink", None) => inspect_symlink(Path::new(text))
                .map(|target| {
                    let target = target.map_or_else(|| adt("None", vec![]), |target| {
                        adt("Some", vec![MirValue::String(target)])
                    });
                    MirValue::Record(BTreeMap::from([
                        ("path".into(), path.clone()),
                        ("target".into(), target),
                    ]))
                })
                .map_err(RootedError::from),
            ("std.io.fs.open_under", Some((root, options))) => {
                let symlinks = match adt_payload(options, "Some") {
                    Some(Some(MirValue::Constructor { name, args })) if args.is_empty() => {
                        match constructor_leaf(&name) {
                            "DenySymlinks" => Symlinks::Deny,
                            "AllowWithinRoot" => Symlinks::AllowWithinRoot,
                            _ => return Err(mismatch()),
                        }
                    }
                    _ if adt_payload(options, "None") == Some(None) => Symlinks::Deny,
                    _ => return Err(mismatch()),
                };
                match root.0.open_under(Path::new(text), symlinks) {
                    Ok(file) => return self.accept_rooted_file(text, file),
                    Err(error) => Err(error),
                }
            }
            _ => return Err(mismatch()),
        };
        self.allocate(match outcome {
            Ok(value) => adt("Ok", vec![value]),
            Err(error) => failure(error.into()),
        })
    }

    fn write_stdio(
        &mut self,
        stream: &str,
        bytes: &[u8],
        newline: bool,
    ) -> Result<(), HostIoFailure> {
        test_io_attempt(
            &self.options.host,
            &mut self.resource_audit,
            TestIoOperation::Write,
            stream,
            None,
        )?;
        let output = if stream == "stdout" {
            &mut self.stdout
        } else {
            &mut self.stderr
        };
        output
            .try_reserve(bytes.len().saturating_add(usize::from(newline)))
            .map_err(|_| HostIoFailure::new("OutOfMemory", "output capture allocation failed"))?;
        output.extend_from_slice(bytes);
        if newline {
            output.push(b'\n');
        }
        Ok(())
    }

    /// `print` 系の出力。標準出力の失敗は記録して、終了コードで知らせる。
    pub(in crate::eval) fn print_stdio(&mut self, stream: &str, bytes: &[u8], newline: bool) {
        let Err(error) = self.write_stdio(stream, bytes, newline) else {
            return;
        };
        if stream != "stdout" || std::mem::replace(&mut self.stdout_failed, true) {
            return;
        }
        if !error.kind.contains("BrokenPipe") {
            self.stderr
                .extend_from_slice("reml: 標準出力への書き込みに失敗しました\n".as_bytes());
        }
    }

    fn stdio_writer_call(
        &mut self,
        stream: &str,
        name: &str,
        args: &[MirValue],
    ) -> Result<MirValue, MirDiagnostic> {
        if matches!(name, "std.io.Writer.flush" | "std.io.stream.flush") {
            let result = test_io_attempt(
                &self.options.host,
                &mut self.resource_audit,
                TestIoOperation::Flush,
                stream,
                None,
            );
            return self.allocate(stdio_result(result.map(|()| MirValue::Unit), "flush"));
        }
        let result = args
            .get(1)
            .ok_or(())
            .and_then(mir_bytes_input)
            .map_err(|()| HostIoFailure::new("InvalidInput", "write expects Bytes"))
            .and_then(|bytes| {
                self.write_stdio(stream, &bytes, false)?;
                Ok(match name {
                    "std.io.stream.write_all" => MirValue::Unit,
                    "std.io.stream.write" => MirValue::UInt(bytes.len() as u128),
                    _ => MirValue::Int(bytes.len() as i128),
                })
            });
        self.allocate(stdio_result(result, "write"))
    }

    fn stream_read(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        args: &[MirValue],
    ) -> Result<MirValue, MirDiagnostic> {
        let invalid = |message| mir_io_error_kind("InvalidInput", "stream.read", "", message);
        let [reader, MirValue::UInt(size), callback @ MirValue::Closure(_)] = args else {
            return self.allocate(invalid("stream.read expects a Reader witness"));
        };
        if *size > 1024 * 1024 {
            return self.allocate(mir_io_error_kind(
                "LimitExceeded",
                "stream.read",
                "",
                "stream.read exceeds 1048576 bytes",
            ));
        }
        let size = *size as usize;
        let limit = self.options.budget.max_allocation_bytes;
        let storage_bytes = (std::mem::size_of::<MirValue>() as u64)
            .saturating_mul(size as u64)
            .saturating_add(24);
        resource::charge_allocation(&mut self.usage, limit, storage_bytes)?;
        let mut items = Vec::new();
        if items.try_reserve_exact(size).is_err() {
            return self.allocate(mir_io_error_kind(
                "OutOfMemory",
                "stream.read",
                "",
                "stream.read could not allocate its buffer",
            ));
        }
        items.resize(size, MirValue::UInt(0));
        let buffer = MirStorage::new(items);
        let loan = buffer
            .borrow_for_call(true)
            .expect("新規バッファの書き込み借用");
        let result = self.invoke_callable(
            function,
            expr,
            callback.clone(),
            vec![reader.clone(), MirValue::Buffer(loan)],
        );
        let result = self.after_value(result.map(Flow::Continue), move |machine, value| {
            if let Some(Some(_)) = adt_payload(&value, "Err") {
                return Ok(Flow::Continue(value));
            }
            let count = match adt_payload(&value, "Ok") {
                Some(Some(MirValue::Int(count))) => usize::try_from(count).ok(),
                _ => None,
            };
            let Some(count) = count.filter(|count| *count <= size) else {
                return machine
                    .allocate(invalid("Reader.read returned an invalid byte count"))
                    .map(Flow::Continue);
            };
            if buffer.read(Vec::len) != Ok(size) {
                return machine
                    .allocate(invalid("Reader.read changed the buffer length"))
                    .map(Flow::Continue);
            }
            let mut bytes = Vec::new();
            if bytes.try_reserve_exact(count).is_err() {
                return machine
                    .allocate(mir_io_error_kind(
                        "OutOfMemory",
                        "stream.read",
                        "",
                        "stream.read could not allocate its result",
                    ))
                    .map(Flow::Continue);
            }
            let valid = buffer.read(|items| {
                let Some(prefix) = items.get(..count) else {
                    return false;
                };
                prefix.iter().all(|item| match item {
                    MirValue::UInt(byte) if *byte <= u128::from(u8::MAX) => {
                        bytes.push(*byte as u8);
                        true
                    }
                    _ => false,
                })
            });
            let result = if matches!(valid, Ok(true)) {
                adt("Ok", vec![MirValue::ByteBuffer(bytes.into())])
            } else {
                invalid("Reader.read returned an invalid byte buffer")
            };
            machine.allocate(result).map(Flow::Continue)
        });
        Self::value_from_flow(result)
    }

    fn stream_read_exact(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        args: &[MirValue],
    ) -> Result<MirValue, MirDiagnostic> {
        let invalid = |message| mir_io_error_kind("InvalidInput", "stream.read_exact", "", message);
        let [reader, MirValue::UInt(size), callback @ MirValue::Closure(_)] = args else {
            return self.allocate(invalid("stream.read_exact expects a Reader witness"));
        };
        if *size > 1024 * 1024 {
            return self.allocate(mir_io_error_kind(
                "LimitExceeded",
                "stream.read_exact",
                "",
                "stream.read_exact exceeds 1048576 bytes",
            ));
        }
        let size = *size as usize;
        let result = self.invoke_callable(
            function,
            expr,
            callback.clone(),
            vec![reader.clone(), MirValue::Int(size as i128)],
        );
        let result = self.after_value(result.map(Flow::Continue), move |machine, value| {
            if adt_payload(&value, "Err").is_some() {
                return Ok(Flow::Continue(value));
            }
            if let Some(Some(payload)) = adt_payload(&value, "Ok") {
                if mir_bytes_input(&payload).is_ok_and(|bytes| bytes.len() == size) {
                    return Ok(Flow::Continue(value));
                }
            }
            machine
                .allocate(invalid("Reader.read_exact returned the wrong byte count"))
                .map(Flow::Continue)
        });
        Self::value_from_flow(result)
    }

    pub(super) fn call_io_log(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let [event, path, duration, sink] = args.as_slice() else {
            return self.io_log_error("io.audit.invalid_input", "log_io arguments are invalid");
        };
        let (Some(event), Some(duration)) = (event.as_str(), mir_timer_duration(duration)) else {
            return self.io_log_error("io.audit.invalid_input", "log_io arguments are invalid");
        };
        if event.len() > 511
            || !matches!(sink, MirValue::Closure(_))
                && !matches!(sink, MirValue::String(name) if name.starts_with("@callable:"))
        {
            return self.io_log_error("io.audit.invalid_input", "log_io arguments are invalid");
        }
        let path_text = match path {
            MirValue::Constructor { name, args } => match (constructor_leaf(name), args.as_slice())
            {
                ("None", []) => Some(""),
                ("Some", [path]) => mir_any_path_text(path),
                _ => None,
            },
            _ => None,
        };
        let Some(path_text) = path_text.filter(|path| path.len() <= 1023) else {
            return self.io_log_error("io.audit.invalid_input", "log_io path is invalid");
        };
        let message = format!(
            "io.log event={} path={} duration={}.{:09}",
            event.split('\0').next().unwrap_or_default(),
            path_text.split('\0').next().unwrap_or_default(),
            duration.as_secs(),
            duration.subsec_nanos(),
        );
        let approval = if self.find_effect_handler("Io", "log", true).is_some() {
            let request = self.allocate(MirValue::Record(BTreeMap::from([
                ("bytes".into(), mir_none()),
                ("capability".into(), mir_none()),
                (
                    "message".into(),
                    mir_some(MirValue::String(message.clone())),
                ),
                ("operation".into(), MirValue::String(event.into())),
                ("path".into(), path.clone()),
                ("severity".into(), adt("LogLevel::Info", Vec::new())),
            ])))?;
            self.eval_effect_operation(function, expr, "Io::log", true, request)
        } else {
            Ok(Flow::Continue(adt("Ok", vec![MirValue::Unit])))
        };
        let expression = expr.id;
        let sink = sink.clone();
        let result = self.after_value(approval, move |machine, approval| {
            if adt_payload(&approval, "Err").is_some() {
                return Ok(Flow::Continue(approval));
            }
            let expr = machine.expr(function, expression)?.clone();
            let diagnostic = machine.allocate(io_log_diagnostic("io.audit", message))?;
            let result = machine.invoke_callable(function, &expr, sink, vec![diagnostic]);
            machine.after_value(result.map(Flow::Continue), |machine, delivered| {
                if matches!(adt_payload(&delivered, "Ok"), Some(Some(MirValue::Unit))) {
                    return Ok(Flow::Continue(delivered));
                }
                machine
                    .io_log_error("io.audit.delivery_failed", "log_io audit sink failed")
                    .map(Flow::Continue)
            })
        });
        Self::value_from_flow(result)
    }

    fn io_log_error(&mut self, code: &str, message: &str) -> Result<MirValue, MirDiagnostic> {
        self.allocate(adt("Err", vec![io_log_diagnostic(code, message.into())]))
    }

    pub(super) fn effect_io_scope_method(
        &self,
        name: &str,
        args: &[MirValue],
    ) -> Option<&'static str> {
        let MirValue::Constructor { name: carrier, .. } = args.first()? else {
            return None;
        };
        match (carrier.as_str(), name) {
            ("@EffectReader", "std.io.Reader.read") => Some("std.io.File.read"),
            ("@EffectReader", "std.io.Reader.read_exact") => Some("std.io.File.read_exact"),
            ("@EffectWriter", "std.io.Writer.write") => Some("std.io.File.write"),
            ("@EffectWriter", "std.io.Writer.flush") => Some("std.io.File.flush"),
            _ => None,
        }
    }

    pub(super) fn call_effect_io_scope_method(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        operation: &str,
        mut args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let carrier = if matches!(operation, "std.io.File.read" | "std.io.File.read_exact") {
            "@EffectReader"
        } else {
            "@EffectWriter"
        };
        let file = mir_io_handle(&args[0], carrier)
            .and_then(|(id, _)| self.scoped_effect_io_handles.get(&id))
            .cloned();
        let Some(file) = file else {
            return self.allocate(mir_io_error_kind(
                "Closed",
                operation,
                "",
                "I/O scope has ended",
            ));
        };
        args[0] = file;
        self.call_file_operation(function, expr, operation, args)
    }

    pub(in crate::eval) fn call_file_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        mut args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let Some((id, path)) = args
            .first()
            .and_then(|file| mir_io_handle(file, "@IoHandle"))
        else {
            return Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.resource_invalid",
                format!("{name} requires a File supplied by standard Io"),
            ));
        };
        let operation = match name {
            "std.io.File.read" | "std.io.File.read_exact" => "read",
            "std.io.File.write" => "write",
            "std.io.File.flush" => "flush",
            "std.io.stream.close" => "close",
            _ => unreachable!("標準のFile操作"),
        };
        if !self.active_io_handles.contains_key(&id) {
            return self.allocate(mir_io_error_kind(
                "Closed",
                operation,
                &path,
                "File is closed",
            ));
        }
        let result = match (operation, args.as_slice()) {
            ("read", [file, MirValue::Buffer(buffer)]) if name == "std.io.File.read" => {
                let invalid_buffer = || {
                    mir_io_error_kind(
                        "InvalidInput",
                        "Read",
                        &path,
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
                let input = MirValue::Tuple(vec![file.clone(), MirValue::Int(length as i128)]);
                let result = self.eval_effect_operation(function, expr, "Io::read", true, input);
                self.after_value(result, move |machine, value| {
                    match &value {
                        MirValue::Constructor { name, .. } if name == "Err" => {
                            return Ok(Flow::Continue(value))
                        }
                        MirValue::Constructor { name, args } if name == "Ok" && args.len() == 1 => {
                            if let Ok(bytes) = mir_bytes_input(&args[0]) {
                                if bytes.len() <= length && write_read_prefix(&buffer, Some(&bytes))
                                {
                                    return machine
                                        .allocate(adt(
                                            "Ok",
                                            vec![MirValue::Int(bytes.len() as i128)],
                                        ))
                                        .map(Flow::Continue);
                                }
                            }
                        }
                        _ => {}
                    }
                    machine
                        .allocate(mir_io_error_kind(
                            "InvalidInput",
                            "read",
                            &path,
                            "Io.read returned an invalid Bytes length",
                        ))
                        .map(Flow::Continue)
                })
            }
            ("read", [file, MirValue::Int(size)]) => {
                let Ok(size) = usize::try_from(*size) else {
                    return self.allocate(mir_io_error_kind(
                        "InvalidInput",
                        "read",
                        &path,
                        "read_exact requires a nonnegative size",
                    ));
                };
                let limit = self.options.budget.max_allocation_bytes;
                let requested = self
                    .usage
                    .allocation_bytes
                    .saturating_add(size as u64)
                    .saturating_add(2);
                if requested > limit {
                    return Err(resource::allocation_limit_error(limit, requested));
                }
                let mut bytes = Vec::new();
                if bytes.try_reserve_exact(size).is_err() {
                    return self.allocate(mir_io_error_kind(
                        "OutOfMemory",
                        "read",
                        &path,
                        "read_exact could not allocate its buffer",
                    ));
                }
                self.read_file_exact(function, expr.id, file.clone(), size, bytes, None)
            }
            ("write", [_, input]) => {
                let Ok(bytes) = mir_bytes_input(input) else {
                    return self.allocate(mir_io_error_kind(
                        "InvalidInput",
                        "write",
                        &path,
                        "File.write expects Bytes",
                    ));
                };
                let length = bytes.len() as i128;
                let result = self.eval_effect_operation(
                    function,
                    expr,
                    "Io::write",
                    true,
                    MirValue::Tuple(args),
                );
                self.after_value(result, move |machine, value| {
                    let valid = match &value {
                        MirValue::Constructor { name, .. } if name == "Err" => true,
                        MirValue::Constructor { name, args } if name == "Ok" => {
                            matches!(args.as_slice(), [MirValue::Int(count)] if (0..=length).contains(count))
                        }
                        _ => false,
                    };
                    if valid {
                        Ok(Flow::Continue(value))
                    } else {
                        machine.allocate(mir_io_error_kind(
                            "InvalidInput", "write", &path, "Io.write returned an invalid byte count",
                        )).map(Flow::Continue)
                    }
                })
            }
            ("flush" | "close", [_]) => {
                let file = args.pop().expect("File argument");
                self.eval_effect_operation(function, expr, &format!("Io::{operation}"), true, file)
            }
            _ => Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.type_contract_missing",
                format!("{name} argument mismatch"),
            )),
        };
        Self::value_from_flow(result)
    }

    fn read_file_exact(
        &mut self,
        function: usize,
        expression: usize,
        file: MirValue,
        size: usize,
        mut bytes: Vec<u8>,
        mut chunk: Option<MirValue>,
    ) -> Evaluation {
        loop {
            if let Some(next) = chunk.take() {
                if matches!(&next, MirValue::Constructor { name, .. } if name == "Err") {
                    return Ok(Flow::Continue(next));
                }
                let data = match &next {
                    MirValue::Constructor { name, args } if name == "Ok" && args.len() == 1 => {
                        mir_bytes_input(&args[0])
                            .ok()
                            .filter(|data| data.len() <= size - bytes.len())
                    }
                    _ => None,
                };
                let error = match data {
                    Some(data) if !data.is_empty() => {
                        bytes.extend_from_slice(&data);
                        None
                    }
                    Some(_) => {
                        let (_, path) = mir_io_handle(&file, "@IoHandle").expect("validated File");
                        return self
                            .allocate(mir_read_exact_eof(
                                "ReadExact",
                                &path,
                                "read_exact reached EOF before filling the requested bytes",
                                size,
                                bytes,
                            ))
                            .map(Flow::Continue);
                    }
                    None => Some("Io.read returned an invalid Bytes length"),
                };
                if let Some(message) = error {
                    let (_, path) = mir_io_handle(&file, "@IoHandle").expect("validated File");
                    return self
                        .allocate(mir_io_error_kind("InvalidInput", "Read", &path, message))
                        .map(Flow::Continue);
                }
            }
            if bytes.len() == size {
                return self
                    .allocate(adt("Ok", vec![MirValue::ByteBuffer(bytes.into())]))
                    .map(Flow::Continue);
            }
            let expr = self.expr(function, expression)?.clone();
            let input = MirValue::Tuple(vec![
                file.clone(),
                MirValue::Int((size - bytes.len()) as i128),
            ]);
            match self.eval_effect_operation(function, &expr, "Io::read", true, input) {
                Ok(Flow::Continue(value)) => chunk = Some(value),
                pending => {
                    return self.after_value(pending, move |machine, value| {
                        machine.read_file_exact(
                            function,
                            expression,
                            file,
                            size,
                            bytes,
                            Some(value),
                        )
                    })
                }
            }
        }
    }

    pub(in crate::eval) fn call_handled_file_open(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: &[MirValue],
    ) -> Result<MirValue, MirDiagnostic> {
        if !self.options.host.has_test_io_fixture()
            && self.find_effect_handler("Io", "open", true).is_none()
        {
            return Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.operation_unsupported",
                format!("{name} requires a standard Io handler in the MIR engine"),
            )
            .with_detail("operation_path", name));
        }
        let (path, mode) = match (name, args) {
            ("std.io.open" | "std.io.stream.open_reader", [path]) => {
                (path, adt("IoOpenMode::Read", Vec::new()))
            }
            ("std.io.create" | "std.io.stream.open_writer", [path, options]) => {
                (path, adt("IoOpenMode::CreateWith", vec![options.clone()]))
            }
            _ => {
                return Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    format!("{name} argument mismatch"),
                ));
            }
        };
        let result = self.eval_effect_operation(
            function,
            expr,
            "Io::open",
            true,
            MirValue::Tuple(vec![path.clone(), mode]),
        );
        Self::value_from_flow(result)
    }

    pub(in crate::eval) fn call_io_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        if let Some(stream) = stdio_writer_operation(name, &args) {
            return self.stdio_writer_call(stream, name, &args);
        }
        match name {
            "std.io.fs.with_atomic_writer" => self.call_atomic_writer(function, expr, &args),
            "std.io.format_error" | "std.io.eprintln_error" => {
                let invalid = || {
                    at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "IoError が必要です",
                    )
                };
                let [MirValue::Record(fields)] = args.as_slice() else {
                    return Err(invalid());
                };
                let message = fields
                    .get("message")
                    .and_then(MirValue::as_str)
                    .ok_or_else(invalid)?;
                let some = |name| match fields.get(name) {
                    Some(MirValue::Constructor { name, args }) if name == "Some" => args.first(),
                    _ => None,
                };
                let line = reml_runtime_core::io_error::format_line(
                    some("operation").and_then(MirValue::as_str),
                    some("path").and_then(mir_any_path_text),
                    message,
                );
                if name == "std.io.eprintln_error" {
                    self.print_stdio("stderr", line.as_bytes(), true);
                    Ok(MirValue::Unit)
                } else {
                    self.allocate(MirValue::String(line))
                }
            }
            "std.io.print" | "std.io.println" | "std.io.eprintln" => {
                let Some(value) = args.first().and_then(MirValue::as_str) else {
                    return Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "standard output expects Str",
                    ));
                };
                let stream = if name == "std.io.eprintln" { "stderr" } else { "stdout" };
                self.print_stdio(stream, value.as_bytes(), name != "std.io.print");
                Ok(MirValue::Unit)
            }
            "std.io.stdout" => self.allocate(adt("@Stdout", vec![])),
            "std.io.stderr" => self.allocate(adt("@Stderr", vec![])),
            "std.io.decode_options_default" => self.allocate(MirValue::Record(BTreeMap::from([
                ("buffer_size".into(), MirValue::Int(16 * 1024)),
                ("bom_handling".into(), adt("Auto", Vec::new())),
                ("invalid_sequence".into(), adt("Error", Vec::new())),
                ("max_output_bytes".into(), adt("None", Vec::new())),
            ]))),
            "std.io.decode_stream" => match args.as_slice() {
                [reader, options] => self.scoped_decode_stream(reader, options),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.io.decode_stream argument mismatch",
                )),
            },
            "std.io.reader_open" => match args.as_slice() {
                [path] if path.as_str().is_some() => {
                    self.open_reader(path.as_str().expect("reader_openの文字列パス"))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "reader_open requires Str",
                )),
            },
            "std.io.with_reader" | "std.io.with_writer" | "std.io.with_lines" => {
                match args.as_slice() {
                    [path, callback] => {
                        let kind = if name == "std.io.with_writer" {
                            ScopedIoKind::Writer
                        } else {
                            ScopedIoKind::Reader
                        };
                        if let Some(error) = mir_io_path_style_error(path, kind.open_operation()) {
                            return self.allocate(error);
                        }
                        let path = mir_any_path_text(path).ok_or_else(|| {
                            at_expr(
                                &self.program.functions[function].wire.name,
                                expr,
                                "execution.mir.type_contract_missing",
                                format!("{name} requires Path"),
                            )
                        })?;
                        self.call_scoped_io(
                            function,
                            expr,
                            kind,
                            path,
                            callback.clone(),
                            name == "std.io.with_lines",
                        )
                    }
                    _ => Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        format!("{name} argument mismatch"),
                    )),
                }
            }
            "std.io.Reader.read_exact" => match args.as_slice() {
                [reader, MirValue::Int(size)] => self.scoped_read_exact(reader, *size),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "Reader.read_exact requires Reader and Int",
                )),
            },
            "std.io.stream.read" => self.stream_read(function, expr, &args),
            "std.io.stream.read_exact" => self.stream_read_exact(function, expr, &args),
            "std.io.Reader.read" => match args.as_slice() {
                [reader, MirValue::Buffer(buffer)] => self.scoped_read(reader, buffer),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "Reader.read requires Reader and Buffer<UInt8>",
                )),
            },
            "std.io.Writer.flush" => match args.as_slice() {
                [writer] => self.scoped_flush(writer),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "Writer.flush requires Writer",
                )),
            },
            "std.io.Writer.write" => match args.as_slice() {
                [writer, bytes] => self.scoped_write(writer, bytes),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "Writer.write requires Writer and Bytes",
                )),
            },
            "std.io.stream.copy" => match args.as_slice() {
                [reader, writer] => {
                    let reader_id = self.scoped_io_handle(reader, ScopedIoKind::Reader);
                    let writer_id = self.scoped_io_handle(writer, ScopedIoKind::Writer);
                    let (Some(reader_id), Some(writer_id)) = (reader_id, writer_id) else {
                        return Err(at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.resource_invalid",
                            "std.io.stream.copy received an invalid or expired scoped handle",
                        ));
                    };
                    let value = match self.scoped_copy(reader_id, writer_id) {
                        Ok(count) => adt("Ok", vec![MirValue::UInt(count.into())]),
                        Err(error) => error,
                    };
                    self.allocate(value)
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.io.stream.copy argument mismatch",
                )),
            },
            "std.io.fs.inspect_symlink" | "std.io.fs.open_root" | "std.io.fs.open_under"
            | "std.path.exists" => self.call_host_path_io(function, expr, name, &args),
            "std.io.fs.copy_file" | "std.io.fs.move_path" | "std.io.fs.atomic_replace"
            | "std.io.fs.write_atomic" => self.call_file_change(function, expr, name, &args),
            "std.io.fs.same_file" => {
                let mismatch = || {
                    at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "std.io.fs.same_file requires two Path values",
                    )
                };
                let [left, right] = args.as_slice() else {
                    return Err(mismatch());
                };
                let operation = "same_file";
                let left_text = mir_path_text(left, "@Path").ok_or_else(mismatch)?;
                let right_text = mir_path_text(right, "@Path").ok_or_else(mismatch)?;
                for (path, text) in [(left, left_text), (right, right_text)] {
                    if let Some(error) = mir_io_path_style_error(path, operation) {
                        return self.allocate(error);
                    }
                    if !valid_path_text(text) {
                        let error = mir_io_error_kind(
                            "InvalidInput",
                            operation,
                            text,
                            "same_file path is invalid",
                        );
                        return self.allocate(error);
                    }
                }
                let result = match &self.options.host {
                    HostMode::Normal { .. }
                        if self.options.profile != ExecutionProfileId::Const =>
                    {
                        same_file(left_text, right_text)
                    }
                    HostMode::Deterministic { .. } => Err((
                        left_text,
                        HostIoFailure::new(
                            "UnsupportedPlatform",
                            "the I/O fixture has no file identity",
                        ),
                    )),
                    HostMode::Normal { .. } | HostMode::Deny => Err((
                        left_text,
                        HostIoFailure::new("SecurityViolation", "filesystem access is denied"),
                    )),
                };
                self.allocate(match result {
                    Ok(same) => adt("Ok", vec![MirValue::Bool(same)]),
                    Err((path, error)) => {
                        mir_io_error_kind(error.kind, operation, path, &error.message)
                    }
                })
            }
            "std.io.read_bytes" => {
                let [value, limit] = args.as_slice() else {
                    return Err(at_expr(&self.program.functions[function].wire.name, expr,
                        "execution.mir.type_contract_missing", "read_bytes には経路と上限が必要です"));
                };
                if let Some(error) = mir_io_path_style_error(value, "OpenRead") {
                    return self.allocate(error);
                }
                let path = mir_any_path_text(value).filter(|p| valid_path_text(p))
                    .ok_or_else(|| at_expr(&self.program.functions[function].wire.name, expr,
                        "execution.mir.type_contract_missing", "read_bytes には Path が必要です"))?;
                let max = match limit {
                    MirValue::UInt(n) => u64::try_from(*n).ok(),
                    MirValue::Int(n) => u64::try_from(*n).ok(),
                    _ => None,
                };
                let Some(max) = max else {
                    return self.allocate(mir_io_error_kind("InvalidInput", "Read", path,
                        "読み込み上限は非負の整数で指定してください"));
                };
                let result = self.host_read_file_bytes(name, "Read", path, max);
                self.allocate(match result {
                    Ok(bytes) => adt("Ok", vec![MirValue::ByteBuffer(bytes.into())]),
                    Err(error) => error,
                })
            }
            "std.io.read_text" => {
                let (path, max_input_bytes, options) = match args.as_slice() {
                    [path, limit, options] => {
                        if let Some(error) = mir_io_path_style_error(path, "ReadText") {
                            return self.allocate(error);
                        }
                        let Some(path) = mir_any_path_text(path) else {
                            return Err(at_expr(
                                &self.program.functions[function].wire.name,
                                expr,
                                "execution.mir.type_contract_missing",
                                "std.io.read_text requires Path",
                            ));
                        };
                        let max_input_bytes = match limit {
                            MirValue::UInt(limit) => u64::try_from(*limit).unwrap_or(u64::MAX),
                            MirValue::Int(limit) if *limit >= 0 => {
                                u64::try_from(*limit).unwrap_or(u64::MAX)
                            }
                            _ => {
                                return self.allocate(mir_io_error_kind(
                                    "InvalidInput",
                                    "ReadText",
                                    path,
                                    "read_text max_input_bytes must be a non-negative UInt",
                                ))
                            }
                        };
                        (path, max_input_bytes, options)
                    }
                    _ => {
                        return Err(at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "std.io.read_text argument mismatch",
                        ))
                    }
                };
                let Some(options) = mir_text_decode_options(options) else {
                    return self.allocate(mir_io_error_kind(
                        "InvalidInput",
                        "ReadText",
                        path,
                        "read_text options are invalid",
                    ));
                };
                if options.buffer_size < 0 || options.buffer_size > 1024 * 1024 {
                    return self.allocate(mir_io_error_kind(
                        if options.buffer_size < 0 {
                            "InvalidInput"
                        } else {
                            "LimitExceeded"
                        },
                        "ReadText",
                        path,
                        "read_text buffer_size is outside 0..1048576",
                    ));
                }
                let result = self
                    .host_read_file_bytes(name, "ReadText", path, max_input_bytes)
                    .and_then(|bytes| decode_mir_text(bytes, max_input_bytes, options)
                        .map_err(|error| mir_io_error_kind(error.kind, "ReadText", path, &error.message)));
                self.allocate(match result {
                    Ok(value) => adt("Ok", vec![MirValue::String(value)]),
                    Err(error) => error,
                })
            }
            "std.io.write_bytes" | "std.io.write_text" | "std.io.append_text" | "std.io.write_text_with_options" => {
                let binary;
                let (path, bytes, options) = match (name, args.as_slice()) {
                    ("std.io.write_bytes", [path, data, options]) => {
                        binary = mir_bytes_input(data).map_err(|_| at_expr(
                            &self.program.functions[function].wire.name, expr,
                            "execution.mir.type_contract_missing", "write_bytes には Bytes が必要です"))?;
                        (path, binary.as_ref(), mir_file_options(options))
                    }
                    ("std.io.write_text_with_options", [path, MirValue::String(text), options]) => {
                        (path, text.as_bytes(), mir_file_options(options))
                    }
                    (
                        "std.io.write_text" | "std.io.append_text",
                        [path, MirValue::String(text)],
                    ) => {
                        let append = name == "std.io.append_text";
                        (
                            path,
                            text.as_bytes(),
                            Some(MirFileOptions {
                                append,
                                truncate: !append,
                            }),
                        )
                    }
                    _ => {
                        return Err(at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            format!("{name} argument mismatch"),
                        ))
                    }
                };
                if let Some(error) = mir_io_path_style_error(path, "OpenWrite") {
                    return self.allocate(error);
                }
                let Some(path) = mir_any_path_text(path) else {
                    return Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        format!("{name} requires Path"),
                    ));
                };
                let Some(options) = options else {
                    return self.allocate(mir_io_error_kind(
                        "InvalidInput",
                        "OpenWrite",
                        path,
                        "書き込みオプションが不正です",
                    ));
                };
                if options.append && options.truncate {
                    return self.allocate(mir_io_error_kind(
                        "InvalidInput",
                        "OpenWrite",
                        path,
                        "append and truncate cannot both be enabled",
                    ));
                }
                let result = if valid_path_text(path) {
                    self.host_write_file_bytes(name, path, bytes, options)
                } else {
                    Err(mir_io_error_kind(
                        "InvalidInput",
                        "OpenWrite",
                        path,
                        "書き込み先の経路が不正です",
                    ))
                };
                self.allocate(match result {
                    Ok(()) => adt("Ok", vec![MirValue::Unit]),
                    Err(error) => error,
                })
            }
            _ => Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.operation_unresolved",
                format!("operation is unsupported: {name}"),
            )),
        }
    }
}

fn io_log_diagnostic(code: &str, message: String) -> MirValue {
    let mut diagnostic = mir_diagnostic_from_string(message);
    if let MirValue::Record(fields) = &mut diagnostic {
        let code = MirValue::String(code.into());
        fields.insert("code".into(), mir_some(code.clone()));
        fields.insert("codes".into(), MirValue::Array(vec![code]));
        fields.insert(
            "domain".into(),
            mir_some(adt("DiagnosticDomain::Io", Vec::new())),
        );
    }
    diagnostic
}
