//! `std.platform.system.process` current Rust facade owner.
//!
//! Defines the public types, effect and capability constants, and diagnostic conversions
//! for `std.system.Process`. Wave C Patch M-1 moves spawn, wait, and kill,
//! platform bridge integration, and running process state into
//! `system/process_lane.rs`.
//! The POSIX bridge remains in `platform/posix/process.rs`,
//! and process capability metadata remains in `capability/process.rs`.
//! The patch preserves the existing paths and public interface.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::sync::{Arc, Mutex};

use crate::path::PathBuf;
use crate::platform::process::PlatformChild;
use crate::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic, IntoDiagnostic};
use serde_json::{Map as JsonMap, Value};

#[cfg(any(feature = "time", feature = "metrics"))]
use crate::time::Timestamp;
#[cfg(not(any(feature = "time", feature = "metrics")))]
use std::time::SystemTime as Timestamp;

/// Capability ID for the `std.system.Process` API.
pub(super) const CAP_PROCESS: &str = "process";
/// Effect label for process startup.
pub(crate) const EFFECTS_PROCESS: &[&str] = &["process"];
/// Effect label for blocking process operations.
pub(crate) const EFFECTS_PROCESS_BLOCKING: &[&str] = &["process", "io.blocking"];
/// Effect label for process operations that send signals.
pub(crate) const EFFECTS_PROCESS_SIGNAL: &[&str] = &["process", "signal"];

/// Integer process identifier.
///
/// Common representation of an operating system process ID.
///
/// # Examples
///
/// ```
/// use reml_runtime::system::process::ProcessId;
/// let pid: ProcessId = 4242;
/// assert!(pid > 0);
/// ```
pub type ProcessId = i64;
/// Integer process exit code.
///
/// Preserves the original operating system exit code.
///
/// # Examples
///
/// ```
/// use reml_runtime::system::process::ExitStatus;
/// let status: ExitStatus = 0;
/// assert_eq!(status, 0);
/// ```
pub type ExitStatus = i64;
/// Result type for process operations.
///
/// # Examples
///
/// ```
/// use reml_runtime::system::process::{ProcessError, ProcessErrorKind, ProcessResult};
/// let value: ProcessResult<u32> = Ok(1);
/// assert_eq!(value, Ok(1));
/// let error: ProcessResult<u32> = Err(ProcessError::new(
///     ProcessErrorKind::Unsupported,
///     "unsupported",
/// ));
/// assert!(error.is_err());
/// ```
pub type ProcessResult<T> = Result<T, ProcessError>;

/// Command configuration for starting a process.
///
/// Specifies the program, working directory, and environment variables.
///
/// # Examples
///
/// ```
/// use reml_runtime::path::PathBuf;
/// use reml_runtime::system::process::Command;
///
/// let program = PathBuf::try_from("/bin/echo").expect("valid path");
/// let command = Command::new(program);
/// assert!(command.args.is_empty());
/// ```
///
/// # Notes
///
/// - The command takes ownership of `program`, `args`, `cwd`, `env`, and `stdio`.
/// - The command holds no borrowed references and supports concurrent shared reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// Path to the executable.
    pub program: PathBuf,
    /// Additional arguments.
    pub args: Vec<String>,
    /// Working directory for execution.
    pub cwd: Option<PathBuf>,
    /// Environment variables to add or override.
    pub env: Option<BTreeMap<String, String>>,
    /// Standard I/O redirection, present only if the portable process builder specifies it.
    pub stdio: Option<StdioOptions>,
}

/// Standard I/O redirection for the portable process builder.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StdioOptions {
    pub stdin: Option<PathBuf>,
    pub stdout: Option<PathBuf>,
    pub stderr: Option<PathBuf>,
}

impl Command {
    /// Builds a command from the executable path.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::PathBuf;
    /// use reml_runtime::system::process::Command;
    ///
    /// let program = PathBuf::try_from("/bin/echo").expect("valid path");
    /// let command = Command::new(program);
    /// assert!(command.cwd.is_none());
    /// ```
    ///
    /// # Notes
    ///
    /// - Initializes arguments and environment variables to empty collections.
    pub fn new(program: PathBuf) -> Self {
        Self {
            program,
            args: Vec::new(),
            cwd: None,
            env: None,
            stdio: None,
        }
    }
}

/// I/O and execution options for process startup.
///
/// # Examples
///
/// ```
/// use reml_runtime::system::process::SpawnOptions;
/// let options = SpawnOptions::default();
/// assert!(!options.detach);
/// ```
///
/// # Notes
///
/// - Takes ownership of the I/O paths.
/// - The options hold no borrowed references and support concurrent shared reads.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SpawnOptions {
    /// Standard input redirection path.
    pub stdin: Option<PathBuf>,
    /// Standard output redirection path.
    pub stdout: Option<PathBuf>,
    /// Standard error redirection path.
    pub stderr: Option<PathBuf>,
    /// Whether the child should be detached from its parent.
    pub detach: bool,
}

/// Handle for a started process.
///
/// `spawn` で取得する。最後の所有者を解放すると、子を止めずに回収を引き継ぐ。
///
/// # Notes
///
/// - Sets `started_at` only when the time API is available.
#[derive(Debug, Clone)]
pub struct ProcessHandle {
    /// Running process ID.
    pub pid: ProcessId,
    /// Start time, when available.
    pub started_at: Option<Timestamp>,
    pub(super) child: Arc<Mutex<PlatformChild>>,
}

impl PartialEq for ProcessHandle {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.child, &other.child)
    }
}

impl Eq for ProcessHandle {}

/// Process error kind.
///
/// # Examples
///
/// ```
/// use reml_runtime::system::process::ProcessErrorKind;
/// assert_eq!(ProcessErrorKind::Unsupported.as_str(), "unsupported");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessErrorKind {
    /// The process failed to start.
    SpawnFailed,
    /// Permission was denied.
    PermissionDenied,
    /// The operation timed out.
    TimedOut,
    /// A signal terminated the process.
    TerminatedBySignal,
    /// The current runtime does not support the operation.
    Unsupported,
}

/// Error from a process operation.
///
/// # Examples
///
/// ```
/// use reml_runtime::system::process::{ProcessError, ProcessErrorKind};
/// let error = ProcessError::new(ProcessErrorKind::Unsupported, "unsupported")
///     .with_context("platform.system.process.spawn");
/// assert_eq!(error.kind, ProcessErrorKind::Unsupported);
/// ```
///
/// # Notes
///
/// - The error owns its strings and leaves no borrowed text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessError {
    /// Error kind.
    pub kind: ProcessErrorKind,
    /// Error message.
    pub message: String,
    /// Additional context.
    pub context: Option<String>,
}

impl ProcessError {
    /// Builds an error from a kind and message.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::system::process::{ProcessError, ProcessErrorKind};
    /// let error = ProcessError::new(ProcessErrorKind::SpawnFailed, "spawn failed");
    /// assert_eq!(error.kind, ProcessErrorKind::SpawnFailed);
    /// ```
    pub fn new(kind: ProcessErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            context: None,
        }
    }

    /// Attaches operation context.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::system::process::{ProcessError, ProcessErrorKind};
    /// let error = ProcessError::new(ProcessErrorKind::Unsupported, "unsupported")
    ///     .with_context("platform.system.process.spawn");
    /// assert_eq!(error.context.as_deref(), Some("platform.system.process.spawn"));
    /// ```
    pub fn with_context(mut self, context: impl Into<String>) -> Self {
        self.context = Some(context.into());
        self
    }
}

impl fmt::Display for ProcessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.message)
    }
}

impl Error for ProcessError {}

impl IntoDiagnostic for ProcessError {
    fn into_diagnostic(self) -> GuardDiagnostic {
        let ProcessError {
            kind,
            message,
            context,
        } = self;

        let mut process_extensions = JsonMap::new();
        process_extensions.insert("error_kind".into(), Value::String(kind.as_str().into()));
        if let Some(ref ctx) = context {
            process_extensions.insert("context".into(), Value::String(ctx.clone()));
        }
        process_extensions.insert("message".into(), Value::String(message.clone()));

        let mut extensions = JsonMap::new();
        extensions.insert("process".into(), Value::Object(process_extensions));

        let mut audit_metadata = JsonMap::new();
        // Preserve process.* as stable keys shared by diagnostics and audits
        // independently of the public std.system.Process name.
        audit_metadata.insert(
            "process.error.kind".into(),
            Value::String(kind.as_str().into()),
        );
        if let Some(ctx) = context.as_ref() {
            audit_metadata.insert("process.context".into(), Value::String(ctx.clone()));
            if ctx == CAP_PROCESS {
                audit_metadata.insert("process.capability".into(), Value::String(ctx.clone()));
            }
        }

        GuardDiagnostic {
            code: diagnostic_code_for_process_error(kind, context.as_deref()),
            domain: "runtime",
            severity: DiagnosticSeverity::Error,
            message,
            notes: Vec::new(),
            extensions,
            audit_metadata,
        }
    }
}

/// Selects a diagnostic code from the error kind and context.
fn diagnostic_code_for_process_error(
    kind: ProcessErrorKind,
    context: Option<&str>,
) -> &'static str {
    if kind == ProcessErrorKind::Unsupported && context == Some(CAP_PROCESS) {
        return "system.capability.missing";
    }
    kind.default_code()
}

impl ProcessErrorKind {
    /// Returns the error kind as a string.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::system::process::ProcessErrorKind;
    /// assert_eq!(ProcessErrorKind::TimedOut.as_str(), "timed_out");
    /// ```
    pub fn as_str(&self) -> &'static str {
        match self {
            ProcessErrorKind::SpawnFailed => "spawn_failed",
            ProcessErrorKind::PermissionDenied => "permission_denied",
            ProcessErrorKind::TimedOut => "timed_out",
            ProcessErrorKind::TerminatedBySignal => "terminated_by_signal",
            ProcessErrorKind::Unsupported => "unsupported",
        }
    }

    /// Returns the default diagnostic code.
    fn default_code(&self) -> &'static str {
        match self {
            ProcessErrorKind::SpawnFailed => "platform.system.process.spawn_failed",
            ProcessErrorKind::PermissionDenied => "platform.system.process.permission_denied",
            ProcessErrorKind::TimedOut => "platform.system.process.timed_out",
            ProcessErrorKind::TerminatedBySignal => "platform.system.process.terminated_by_signal",
            ProcessErrorKind::Unsupported => "platform.system.process.unsupported",
        }
    }
}

pub(crate) use super::process_lane::{
    ensure_process_capability, process_io_error, request_process_stop,
};
pub use super::process_lane::{kill, spawn, wait};
