//! Error types and diagnostic metadata formatting for `std.io`.

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic, IntoDiagnostic};
use crate::prelude::iter::EffectLabels;
use serde_json::{Map, Number, Value};

use super::{attach_bridge_stage_metadata, context::GlobStats, BufferStats, IoContext, WatchStats};

/// Common result type for I/O operations.
///
/// Returns a `T` on success or an [`IoError`] on failure.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::{IoError, IoErrorKind, IoResult};
///
/// fn open_resource(flag: bool) -> IoResult<&'static str> {
///     if flag {
///         Ok("ok")
///     } else {
///         Err(IoError::new(IoErrorKind::NotFound, "missing"))
///     }
/// }
///
/// let value = open_resource(true)?;
/// assert_eq!(value, "ok");
/// # Ok::<(), IoError>(())
/// ```
pub type IoResult<T> = Result<T, IoError>;

/// `read_exact` がEOFまでに読み取った内容。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadExactEof {
    pub requested: usize,
    pub partial: Vec<u8>,
}

/// Error compatible with `std.io`.
///
/// Stores the kind, message, and additional information for a runtime I/O failure.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::{IoError, IoErrorKind};
///
/// let err = IoError::new(IoErrorKind::NotFound, "missing");
/// assert_eq!(err.kind(), IoErrorKind::NotFound);
/// ```
///
/// # Notes
///
/// - The caller owns the error and its associated data.
/// - Path and context information can be attached when available.
#[derive(Debug, Clone)]
pub struct IoError {
    /// Error kind defined by the specification.
    kind: IoErrorKind,
    /// User-facing error message.
    message: String,
    /// Path associated with the error.
    path: Option<PathBuf>,
    /// Context of the I/O operation.
    context: Option<Box<IoContext>>,
    /// Platform name.
    platform: Option<&'static str>,
    /// Required feature flag.
    feature: Option<String>,
    read_exact_eof: Option<ReadExactEof>,
}

impl IoError {
    /// Creates an I/O error from a kind and message.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{IoError, IoErrorKind};
    ///
    /// let err = IoError::new(IoErrorKind::PermissionDenied, "denied");
    /// assert_eq!(err.message(), "denied");
    /// ```
    pub fn new(kind: IoErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            path: None,
            context: None,
            platform: None,
            feature: None,
            read_exact_eof: None,
        }
    }

    pub(super) fn unexpected_read_exact_eof(requested: usize, partial: &[u8]) -> Self {
        let mut error = Self::new(
            IoErrorKind::UnexpectedEof,
            "reader reached EOF before filling buffer",
        );
        error.read_exact_eof = Some(ReadExactEof {
            requested,
            partial: partial.to_vec(),
        });
        error
    }

    /// `read_exact` で要求したバイト数とEOFまでに読み取ったバイト列を返す。
    pub fn read_exact_eof(&self) -> Option<&ReadExactEof> {
        self.read_exact_eof.as_ref()
    }

    /// Attaches path information to the error.
    ///
    /// If context already exists, sets its path to the same value.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{IoError, IoErrorKind};
    ///
    /// let err = IoError::new(IoErrorKind::NotFound, "missing")
    ///     .with_path("missing.txt");
    /// assert!(err.path().is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - The `IoError` takes ownership of the path.
    pub fn with_path(mut self, path: impl Into<PathBuf>) -> Self {
        let path_buf = path.into();
        if let Some(context) = self.context.as_mut() {
            context.set_path(path_buf.clone());
        }
        self.path = Some(path_buf);
        self
    }

    /// Attaches operation context to the error.
    ///
    /// If the error has no path, copies the path from the context.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{IoContext, IoError, IoErrorKind};
    ///
    /// let ctx = IoContext::new("with_reader").with_path("input.txt");
    /// let err = IoError::new(IoErrorKind::NotFound, "missing")
    ///     .with_context(ctx);
    /// assert!(err.context().is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - A path already attached to the error leaves the context's path unchanged.
    pub fn with_context(mut self, context: IoContext) -> Self {
        if self.path.is_none() {
            if let Some(path) = context.path() {
                self.path = Some(path.to_path_buf());
            }
        }
        self.context = Some(Box::new(context));
        self
    }

    /// Attaches the target platform.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{IoError, IoErrorKind};
    ///
    /// let err = IoError::new(IoErrorKind::UnsupportedPlatform, "unsupported")
    ///     .with_platform("wasm32");
    /// assert_eq!(err.kind(), IoErrorKind::UnsupportedPlatform);
    /// ```
    pub fn with_platform(mut self, platform: &'static str) -> Self {
        self.platform = Some(platform);
        self
    }

    /// Attaches the required feature name.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{IoError, IoErrorKind};
    ///
    /// let err = IoError::new(IoErrorKind::UnsupportedPlatform, "unsupported")
    ///     .with_feature("io");
    /// assert_eq!(err.kind(), IoErrorKind::UnsupportedPlatform);
    /// ```
    pub fn with_feature(mut self, feature: impl Into<String>) -> Self {
        self.feature = Some(feature.into());
        self
    }

    /// Transforms the operation context.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{IoContext, IoError, IoErrorKind};
    ///
    /// let err = IoError::new(IoErrorKind::TimedOut, "timeout")
    ///     .with_context(IoContext::new("read"))
    ///     .map_context(|ctx| ctx.with_helper("retry"));
    /// assert!(err.context().is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - Does nothing if the context is absent.
    pub fn map_context<F>(mut self, f: F) -> Self
    where
        F: FnOnce(IoContext) -> IoContext,
    {
        if let Some(context) = self.context.take() {
            self.context = Some(Box::new(f(*context)));
        }
        self
    }

    /// Returns the error kind.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{IoError, IoErrorKind};
    ///
    /// let err = IoError::new(IoErrorKind::Interrupted, "interrupted");
    /// assert_eq!(err.kind(), IoErrorKind::Interrupted);
    /// ```
    pub fn kind(&self) -> IoErrorKind {
        self.kind
    }

    /// Returns the error message.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{IoError, IoErrorKind};
    ///
    /// let err = IoError::new(IoErrorKind::WriteZero, "short write");
    /// assert_eq!(err.message(), "short write");
    /// ```
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Returns the path associated with the error.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{IoError, IoErrorKind};
    ///
    /// let err = IoError::new(IoErrorKind::NotFound, "missing")
    ///     .with_path("input.txt");
    /// assert!(err.path().is_some());
    /// ```
    pub fn path(&self) -> Option<&PathBuf> {
        self.path.as_ref()
    }

    /// Returns the context associated with the error.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{IoContext, IoError, IoErrorKind};
    ///
    /// let err = IoError::new(IoErrorKind::InvalidInput, "bad")
    ///     .with_context(IoContext::new("read"));
    /// assert!(err.context().is_some());
    /// ```
    pub fn context(&self) -> Option<&IoContext> {
        self.context.as_deref()
    }

    /// Returns the public name of the failed operation.
    ///
    /// Projects only the stable field into the public record, keeping the full [`IoContext`] internal.
    pub fn operation(&self) -> Option<&str> {
        self.context.as_deref().map(IoContext::operation)
    }

    /// Returns the capability ID required by the failed operation.
    pub fn capability(&self) -> Option<&str> {
        self.context.as_deref().and_then(IoContext::capability)
    }

    /// Converts a standard library I/O error.
    ///
    /// Maps the failure kind to [`IoErrorKind`].
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{IoContext, IoError, IoErrorKind};
    ///
    /// let std_err = std::io::Error::from(std::io::ErrorKind::NotFound);
    /// let err = IoError::from_std(std_err, IoContext::new("read"));
    /// assert_eq!(err.kind(), IoErrorKind::NotFound);
    /// ```
    pub fn from_std(error: std::io::Error, context: IoContext) -> Self {
        let kind = IoErrorKind::from(error.kind());
        IoError::new(kind, error.to_string()).with_context(context)
    }
}

impl fmt::Display for IoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.message)
    }
}

impl Error for IoError {}

impl From<std::io::Error> for IoError {
    fn from(error: std::io::Error) -> Self {
        IoError::from_std(error, IoContext::new("io.std"))
    }
}

/// I/O error kinds defined by the specification.
///
/// Correspond one-to-one with the `std.io` diagnostic codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IoErrorKind {
    /// The target does not exist.
    NotFound,
    /// Permission was denied.
    PermissionDenied,
    /// The connection was refused.
    ConnectionRefused,
    /// The input is invalid or unsuitable.
    InvalidInput,
    /// The operation timed out.
    TimedOut,
    /// The write completed without writing any bytes.
    WriteZero,
    /// The operation was interrupted.
    Interrupted,
    /// Unexpected end of input.
    UnexpectedEof,
    /// The operation ran out of memory.
    OutOfMemory,
    /// The operation exceeded an explicit byte limit.
    LimitExceeded,
    /// A security constraint was violated.
    SecurityViolation,
    /// The operation is unavailable on this platform.
    UnsupportedPlatform,
    /// Attempted to reuse a closed resource.
    Closed,
    /// The receiving end of the pipe was closed.
    BrokenPipe,
    /// Rooted path resolution would leave the directory root.
    OutsideRoot,
    /// The path contains a symbolic link disallowed by the resolution policy.
    SymlinkForbidden,
    /// The destination already exists.
    AlreadyExists,
    /// The operation would cross a filesystem boundary.
    CrossDevice,
}

impl From<std::io::ErrorKind> for IoErrorKind {
    fn from(kind: std::io::ErrorKind) -> Self {
        use std::io::ErrorKind as Std;
        match kind {
            Std::NotFound => IoErrorKind::NotFound,
            Std::PermissionDenied => IoErrorKind::PermissionDenied,
            Std::ConnectionRefused | Std::ConnectionReset | Std::ConnectionAborted => {
                IoErrorKind::ConnectionRefused
            }
            Std::BrokenPipe => IoErrorKind::BrokenPipe,
            Std::NotConnected | Std::AddrInUse | Std::AddrNotAvailable => IoErrorKind::InvalidInput,
            Std::TimedOut => IoErrorKind::TimedOut,
            Std::WriteZero => IoErrorKind::WriteZero,
            Std::Interrupted => IoErrorKind::Interrupted,
            Std::UnexpectedEof => IoErrorKind::UnexpectedEof,
            Std::OutOfMemory => IoErrorKind::OutOfMemory,
            Std::Unsupported => IoErrorKind::UnsupportedPlatform,
            Std::WouldBlock | Std::InvalidInput | Std::InvalidData => IoErrorKind::InvalidInput,
            _ => IoErrorKind::InvalidInput,
        }
    }
}

impl IoErrorKind {
    /// Returns the error kind as a string.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoErrorKind;
    ///
    /// assert_eq!(IoErrorKind::TimedOut.as_str(), "timed_out");
    /// ```
    pub fn as_str(&self) -> &'static str {
        match self {
            IoErrorKind::NotFound => "not_found",
            IoErrorKind::PermissionDenied => "permission_denied",
            IoErrorKind::ConnectionRefused => "connection_refused",
            IoErrorKind::InvalidInput => "invalid_input",
            IoErrorKind::TimedOut => "timed_out",
            IoErrorKind::WriteZero => "write_zero",
            IoErrorKind::Interrupted => "interrupted",
            IoErrorKind::UnexpectedEof => "unexpected_eof",
            IoErrorKind::OutOfMemory => "out_of_memory",
            IoErrorKind::LimitExceeded => "limit_exceeded",
            IoErrorKind::SecurityViolation => "security_violation",
            IoErrorKind::UnsupportedPlatform => "unsupported_platform",
            IoErrorKind::Closed => "closed",
            IoErrorKind::BrokenPipe => "broken_pipe",
            IoErrorKind::OutsideRoot => "outside_root",
            IoErrorKind::SymlinkForbidden => "symlink_forbidden",
            IoErrorKind::AlreadyExists => "already_exists",
            IoErrorKind::CrossDevice => "cross_device",
        }
    }

    /// Returns the default diagnostic code.
    fn default_code(&self) -> &'static str {
        match self {
            IoErrorKind::NotFound => "io.not_found",
            IoErrorKind::PermissionDenied => "io.permission_denied",
            IoErrorKind::ConnectionRefused => "io.connection_refused",
            IoErrorKind::InvalidInput => "io.invalid_input",
            IoErrorKind::TimedOut => "io.timed_out",
            IoErrorKind::WriteZero => "io.write_zero",
            IoErrorKind::Interrupted => "io.interrupted",
            IoErrorKind::UnexpectedEof => "io.unexpected_eof",
            IoErrorKind::OutOfMemory => "io.out_of_memory",
            IoErrorKind::LimitExceeded => "io.limit_exceeded",
            IoErrorKind::SecurityViolation => "io.security_violation",
            IoErrorKind::UnsupportedPlatform => "io.unsupported_platform",
            IoErrorKind::Closed => "io.closed",
            IoErrorKind::BrokenPipe => "io.broken_pipe",
            IoErrorKind::OutsideRoot => "io.outside_root",
            IoErrorKind::SymlinkForbidden => "io.symlink_forbidden",
            IoErrorKind::AlreadyExists => "io.already_exists",
            IoErrorKind::CrossDevice => "io.cross_device",
        }
    }
}

impl IntoDiagnostic for IoError {
    fn into_diagnostic(self) -> GuardDiagnostic {
        let IoError {
            kind,
            message,
            path,
            context,
            platform,
            feature,
            ..
        } = self;

        let context_ref = context.as_deref();
        let code = derive_diagnostic_code(kind, context_ref);

        let resolved_path = path.as_ref().map(|path| path_to_string(path)).or_else(|| {
            context_ref
                .and_then(|ctx| ctx.path())
                .map(|path| path_to_string(path))
        });

        let mut io_extensions = Map::new();
        io_extensions.insert("kind".into(), Value::String(kind.as_str().into()));
        if let Some(ref path_value) = resolved_path {
            io_extensions.insert("path".into(), Value::String(path_value.clone()));
        }
        if let Some(ctx) = context_ref {
            io_extensions.insert(
                "operation".into(),
                Value::String(ctx.operation().to_string()),
            );
            if let Some(helper) = ctx.helper() {
                io_extensions.insert("helper".into(), Value::String(helper.into()));
            }
            if let Some(capability) = ctx.capability() {
                io_extensions.insert("capability".into(), Value::String(capability.into()));
            }
            if let Some(bytes) = ctx.bytes_processed() {
                io_extensions.insert("bytes_processed".into(), Value::Number(Number::from(bytes)));
            }
            if let Some(buffer) = ctx.buffer() {
                let buffer_map = encode_buffer_stats(buffer);
                io_extensions.insert("buffer".into(), Value::Object(buffer_map));
            }
            if let Some(watch) = ctx.watch_stats() {
                let watch_map = encode_watch_stats(watch);
                io_extensions.insert("watch".into(), Value::Object(watch_map));
            }
            if let Some(glob) = ctx.glob() {
                let glob_map = encode_glob_stats(glob);
                io_extensions.insert("glob".into(), Value::Object(glob_map));
            }
            if let Ok(timestamp_value) = serde_json::to_value(ctx.timestamp()) {
                io_extensions.insert("timestamp".into(), timestamp_value);
            }
        }
        if let Some(platform_value) = platform {
            io_extensions.insert("platform".into(), Value::String(platform_value.into()));
        }
        if let Some(feature_value) = feature.as_ref() {
            io_extensions.insert("feature".into(), Value::String(feature_value.clone()));
        }

        let mut extensions = Map::new();
        extensions.insert("io".into(), Value::Object(io_extensions));
        if let Some(ctx) = context_ref {
            let effects_map = encode_effect_labels(ctx.effects());
            extensions.insert("effects".into(), Value::Object(effects_map));
        }
        extensions.insert("message".into(), Value::String(message.clone()));

        let mut audit_metadata = Map::new();
        // Preserve io.error.* and io.* as stable keys shared by diagnostic payloads
        // and audit metadata independently of the public std.io names.
        audit_metadata.insert("io.error.kind".into(), Value::String(kind.as_str().into()));
        if let Some(path_value) = resolved_path {
            audit_metadata.insert("io.path".into(), Value::String(path_value));
        }
        if let Some(ctx) = context_ref {
            audit_metadata.insert("io.operation".into(), Value::String(ctx.operation().into()));
            if let Some(helper) = ctx.helper() {
                audit_metadata.insert("io.helper".into(), Value::String(helper.into()));
            }
            if let Some(capability) = ctx.capability() {
                audit_metadata.insert("io.capability".into(), Value::String(capability.into()));
                attach_bridge_stage_metadata(capability, &mut audit_metadata);
            }
            if let Some(bytes) = ctx.bytes_processed() {
                audit_metadata.insert(
                    "io.bytes_processed".into(),
                    Value::Number(Number::from(bytes)),
                );
            }
            if let Ok(timestamp_value) = serde_json::to_value(ctx.timestamp()) {
                audit_metadata.insert("io.timestamp".into(), timestamp_value);
            }
            if let Some(buffer) = ctx.buffer() {
                let buffer_map = encode_buffer_stats(buffer);
                for (key, value) in buffer_map {
                    audit_metadata.insert(format!("io.buffer.{key}"), value);
                }
            }
            if let Some(watch) = ctx.watch_stats() {
                let watch_map = encode_watch_stats(watch);
                for (key, value) in watch_map {
                    audit_metadata.insert(format!("io.watch.{key}"), value);
                }
            }
            if let Some(glob) = ctx.glob() {
                let glob_map = encode_glob_stats(glob);
                for (key, value) in glob_map {
                    audit_metadata.insert(format!("io.glob.{key}"), value);
                }
            }
            let effects_map = encode_effect_labels(ctx.effects());
            for (key, value) in effects_map {
                audit_metadata.insert(format!("io.effects.{key}"), value);
            }
        }
        if let Some(platform_value) = platform {
            audit_metadata.insert("io.platform".into(), Value::String(platform_value.into()));
        }
        if let Some(feature_value) = feature {
            audit_metadata.insert("io.feature".into(), Value::String(feature_value));
        }

        let diag_message = format_diagnostic_message(kind, context_ref, &message);

        GuardDiagnostic {
            code,
            domain: "runtime",
            severity: DiagnosticSeverity::Error,
            message: diag_message,
            notes: Vec::new(),
            extensions,
            audit_metadata,
        }
    }
}

/// Diagnostic code for read operations.
const READ_ERROR_CODE: &str = "io.read_error";
/// Diagnostic code for write operations.
const WRITE_ERROR_CODE: &str = "io.write_error";
/// Diagnostic code for buffered reads.
const BUFFERED_READ_ERROR_CODE: &str = "io.read_error.buffered";
/// Diagnostic code for watch operations.
const WATCHER_ERROR_CODE: &str = "io.watcher_error";
/// Diagnostic code for path glob operations.
const PATH_GLOB_ERROR_CODE: &str = "path.glob.io_error";

/// Chooses the diagnostic code based on context.
fn derive_diagnostic_code(kind: IoErrorKind, context: Option<&IoContext>) -> &'static str {
    if let Some(ctx) = context {
        if let Some(code) = operation_diagnostic_code(ctx.operation()) {
            return code;
        }
    }
    kind.default_code()
}

/// Returns the diagnostic code for the operation name.
fn operation_diagnostic_code(operation: &str) -> Option<&'static str> {
    if operation == "path.glob" {
        return Some(PATH_GLOB_ERROR_CODE);
    }
    if operation.contains("watch") {
        return Some(WATCHER_ERROR_CODE);
    }
    if operation.contains("buffer") && operation.contains("read") {
        return Some(BUFFERED_READ_ERROR_CODE);
    }
    if operation.contains("write") || matches!(operation, "flush" | "sync_all" | "sync_data") {
        return Some(WRITE_ERROR_CODE);
    }
    if operation.contains("read") || operation == "with_reader" {
        return Some(READ_ERROR_CODE);
    }
    None
}

/// Formats the diagnostic message body.
fn format_diagnostic_message(
    kind: IoErrorKind,
    context: Option<&IoContext>,
    message: &str,
) -> String {
    if let Some(ctx) = context {
        format!("std.io {} failed: {}", ctx.operation(), message)
    } else {
        format!("std.io {} error: {}", kind.as_str(), message)
    }
}

/// Encodes effect labels in the JSON extensions.
fn encode_effect_labels(labels: EffectLabels) -> Map<String, Value> {
    let mut effects = Map::new();
    effects.insert("mem".into(), Value::Bool(labels.mem));
    effects.insert("mutating".into(), Value::Bool(labels.mutating));
    effects.insert("debug".into(), Value::Bool(labels.debug));
    effects.insert("async_pending".into(), Value::Bool(labels.async_pending));
    effects.insert("audit".into(), Value::Bool(labels.audit));
    effects.insert("cell".into(), Value::Bool(labels.cell));
    effects.insert("rc".into(), Value::Bool(labels.rc));
    effects.insert("unicode".into(), Value::Bool(labels.unicode));
    effects.insert("io".into(), Value::Bool(labels.io));
    effects.insert("io_blocking".into(), Value::Bool(labels.io_blocking));
    effects.insert("io_async".into(), Value::Bool(labels.io_async));
    effects.insert("security".into(), Value::Bool(labels.security));
    effects.insert("transfer".into(), Value::Bool(labels.transfer));
    effects.insert("fs_sync".into(), Value::Bool(labels.fs_sync));
    effects.insert(
        "mem_bytes".into(),
        Value::Number(Number::from(labels.mem_bytes as u64)),
    );
    effects.insert(
        "predicate_calls".into(),
        Value::Number(Number::from(labels.predicate_calls as u64)),
    );
    effects.insert(
        "rc_ops".into(),
        Value::Number(Number::from(labels.rc_ops as u64)),
    );
    effects.insert("time".into(), Value::Bool(labels.time));
    effects.insert(
        "time_calls".into(),
        Value::Number(Number::from(labels.time_calls as u64)),
    );
    effects.insert(
        "io_blocking_calls".into(),
        Value::Number(Number::from(labels.io_blocking_calls as u64)),
    );
    effects.insert(
        "io_async_calls".into(),
        Value::Number(Number::from(labels.io_async_calls as u64)),
    );
    effects.insert(
        "fs_sync_calls".into(),
        Value::Number(Number::from(labels.fs_sync_calls as u64)),
    );
    effects.insert(
        "security_events".into(),
        Value::Number(Number::from(labels.security_events as u64)),
    );
    effects
}

/// Encodes buffer statistics in the JSON extensions.
fn encode_buffer_stats(stats: &BufferStats) -> Map<String, Value> {
    let mut buffer = Map::new();
    buffer.insert(
        "capacity".into(),
        Value::Number(Number::from(stats.capacity() as u64)),
    );
    buffer.insert(
        "fill".into(),
        Value::Number(Number::from(stats.fill() as u64)),
    );
    if let Ok(timestamp_value) = serde_json::to_value(stats.last_fill_timestamp()) {
        buffer.insert("last_fill_timestamp".into(), timestamp_value);
    }
    buffer
}

/// Encodes glob statistics in the JSON extensions.
fn encode_glob_stats(stats: &GlobStats) -> Map<String, Value> {
    let mut glob = Map::new();
    if !stats.pattern().is_empty() {
        glob.insert("pattern".into(), Value::String(stats.pattern().to_string()));
    }
    if let Some(offending) = stats.offending_path() {
        glob.insert(
            "offending_path".into(),
            Value::String(offending.to_string()),
        );
    }
    glob
}

/// Encodes watch statistics in the JSON extensions.
fn encode_watch_stats(stats: &WatchStats) -> Map<String, Value> {
    let mut watch = Map::new();
    watch.insert(
        "queue_size".into(),
        Value::Number(Number::from(stats.queue_size() as u64)),
    );
    watch.insert(
        "delay_ns".into(),
        Value::Number(Number::from(stats.delay_ns())),
    );
    watch
}

/// Formats the path for display.
fn path_to_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        runtime::bridge::RuntimeBridgeRegistry,
        stage::{StageId, StageRequirement},
    };

    #[test]
    fn audit_metadata_carries_bridge_stage_details() {
        let _guard = RuntimeBridgeRegistry::test_lock().lock().unwrap();
        const CAP: &str = "io.fs.error_test";
        RuntimeBridgeRegistry::global().clear();
        super::super::record_bridge_stage_probe(
            CAP,
            StageRequirement::Exact(StageId::Stable),
            StageId::Stable,
        );
        let ctx = IoContext::new("with_reader").with_capability(CAP);
        let diag = IoError::new(IoErrorKind::PermissionDenied, "denied")
            .with_context(ctx)
            .into_diagnostic();
        assert_eq!(
            diag.audit_metadata
                .get("bridge.stage.required")
                .and_then(Value::as_str),
            Some("stable")
        );
        assert_eq!(
            diag.audit_metadata
                .get("bridge.capability")
                .and_then(Value::as_str),
            Some(CAP)
        );
    }

    #[test]
    fn public_error_projection_flattens_stable_fields_and_closed_kind() {
        let error = IoError::new(IoErrorKind::Closed, "closed")
            .with_path("input.txt")
            .with_context(IoContext::new("read").with_capability("io.fs.read"));
        assert_eq!(error.kind(), IoErrorKind::Closed);
        assert_eq!(error.message(), "closed");
        assert_eq!(error.path(), Some(&PathBuf::from("input.txt")));
        assert_eq!(error.operation(), Some("read"));
        assert_eq!(error.capability(), Some("io.fs.read"));

        let diagnostic = error.into_diagnostic();
        assert_eq!(diagnostic.code, "io.read_error");
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("io.error.kind")
                .and_then(Value::as_str),
            Some("closed")
        );
        assert_eq!(
            diagnostic
                .extensions
                .get("io")
                .and_then(|value| value.get("operation"))
                .and_then(Value::as_str),
            Some("read")
        );
    }
}
