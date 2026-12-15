//! Signal information and errors for the runtime.
//!
//! [`SignalInfo`] describes a received OS signal.
//! [`SignalError`] describes failures of signal operations.

use serde::{Deserialize, Serialize};
use serde_json::{Map as JsonMap, Value};

use crate::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic, IntoDiagnostic};

/// Capability whose denial maps to `system.capability.missing`.
const CAP_SIGNAL: &str = "signal";

/// Signal number handled by `std.system.runtime`.
///
/// Stores the original platform signal number as a signed integer.
///
/// # Examples
///
/// ```
/// # use reml_runtime::runtime::Signal;
/// let sig: Signal = 9;
/// assert_eq!(sig, 9);
/// ```
///
/// # Notes
///
/// - A `Signal` is passed by value.
/// - The value contains no references that constrain its lifetime.
/// - Access through shared references is thread-safe.
///
/// The platform defines the meaning of the signal number.
pub type Signal = i64;

/// Information about a received signal and its sender PID.
///
/// # Examples
///
/// ```
/// # use reml_runtime::runtime::{Signal, SignalInfo};
/// let info = SignalInfo::new(2, Some(100));
/// assert_eq!(info.signal, 2);
/// assert_eq!(info.sender, Some(100));
/// ```
///
/// # Notes
///
/// - When no sender is reported, uses `sender = None`.
/// - Holds only `Copy` data.
/// - The value contains no references that constrain its lifetime.
/// - Access through shared references is thread-safe.
///
/// `sender` contains the PID reported by the OS when available.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignalInfo {
    /// Received signal.
    pub signal: Signal,
    /// Sender process ID.
    pub sender: Option<i64>,
}

impl SignalInfo {
    /// Builds signal information from a signal number and sender PID.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::runtime::SignalInfo;
    /// let info = SignalInfo::new(15, Some(42));
    /// assert_eq!(info.sender, Some(42));
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the result.
    /// - The value contains no references that constrain its lifetime.
    /// - Access through shared references is thread-safe.
    pub fn new(signal: Signal, sender: impl Into<Option<i64>>) -> Self {
        Self {
            signal,
            sender: sender.into(),
        }
    }
}

/// Error returned by signal APIs.
///
/// # Examples
///
/// ```
/// # use reml_runtime::runtime::{SignalError, SignalErrorKind};
/// let error = SignalError::new(SignalErrorKind::Unsupported, "not supported");
/// assert_eq!(error.kind, SignalErrorKind::Unsupported);
/// ```
///
/// # Notes
///
/// - The `SignalError` owns its message.
/// - The value contains no references that constrain its lifetime.
/// - Access through shared references is thread-safe.
///
/// `kind` is stable. The implementation supplies the message text.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignalError {
    /// Error kind.
    pub kind: SignalErrorKind,
    /// Display message.
    pub message: String,
    /// Additional context.
    context: Option<String>,
}

impl SignalError {
    /// Creates signal error information from a kind and message.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::runtime::{SignalError, SignalErrorKind};
    /// let error = SignalError::new(SignalErrorKind::TimedOut, "timeout");
    /// assert_eq!(error.kind, SignalErrorKind::TimedOut);
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the result.
    /// - The value contains no references that constrain its lifetime.
    /// - Access through shared references is thread-safe.
    pub fn new(kind: SignalErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            context: None,
        }
    }

    /// Attaches operation context.
    pub(crate) fn with_context(mut self, context: impl Into<String>) -> Self {
        self.context = Some(context.into());
        self
    }
}

impl IntoDiagnostic for SignalError {
    fn into_diagnostic(self) -> GuardDiagnostic {
        let SignalError {
            kind,
            message,
            context,
        } = self;

        let mut signal_extensions = JsonMap::new();
        signal_extensions.insert("error_kind".into(), Value::String(kind.as_str().into()));
        signal_extensions.insert("message".into(), Value::String(message.clone()));
        if let Some(ref ctx) = context {
            signal_extensions.insert("context".into(), Value::String(ctx.clone()));
        }

        let mut extensions = JsonMap::new();
        extensions.insert("signal".into(), Value::Object(signal_extensions));

        let mut audit_metadata = JsonMap::new();
        // Preserve signal.* as stable keys shared by diagnostics and audit metadata
        // independently of the public std.system.runtime and std.platform.* entry points.
        audit_metadata.insert(
            "signal.error.kind".into(),
            Value::String(kind.as_str().into()),
        );
        if let Some(ctx) = context.as_ref() {
            audit_metadata.insert("signal.context".into(), Value::String(ctx.clone()));
            if ctx == CAP_SIGNAL {
                audit_metadata.insert("signal.capability".into(), Value::String(ctx.clone()));
            }
        }

        GuardDiagnostic {
            code: diagnostic_code_for_signal_error(kind, context.as_deref()),
            domain: "runtime",
            severity: DiagnosticSeverity::Error,
            message,
            notes: Vec::new(),
            extensions,
            audit_metadata,
        }
    }
}

/// Classifies failures of signal operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignalErrorKind {
    /// The requested operation is unsupported.
    Unsupported,
    /// Permission was denied.
    PermissionDenied,
    /// The operation did not complete before the timeout.
    TimedOut,
    /// An invalid signal number was supplied.
    InvalidSignal,
    /// Another runtime error occurred.
    RuntimeFailure,
}

impl SignalErrorKind {
    /// Returns a stable string identifying the error kind.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::runtime::SignalErrorKind;
    /// let name = SignalErrorKind::PermissionDenied.as_str();
    /// assert_eq!(name, "permission_denied");
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a borrowed static string.
    /// - The returned string has a `'static` lifetime.
    /// - Access through shared references is thread-safe.
    pub fn as_str(&self) -> &'static str {
        match self {
            SignalErrorKind::Unsupported => "unsupported",
            SignalErrorKind::PermissionDenied => "permission_denied",
            SignalErrorKind::TimedOut => "timed_out",
            SignalErrorKind::InvalidSignal => "invalid_signal",
            SignalErrorKind::RuntimeFailure => "runtime_failure",
        }
    }

    /// Returns the default diagnostic code.
    fn default_code(&self) -> &'static str {
        match self {
            SignalErrorKind::Unsupported => "platform.system.signal.unsupported",
            SignalErrorKind::PermissionDenied => "platform.system.signal.permission_denied",
            SignalErrorKind::TimedOut => "platform.system.signal.timed_out",
            SignalErrorKind::InvalidSignal => "platform.system.signal.invalid_signal",
            SignalErrorKind::RuntimeFailure => "platform.system.signal.runtime_failure",
        }
    }
}

/// Selects the diagnostic code for a signal error.
fn diagnostic_code_for_signal_error(kind: SignalErrorKind, context: Option<&str>) -> &'static str {
    if kind == SignalErrorKind::Unsupported && context == Some(CAP_SIGNAL) {
        return "system.capability.missing";
    }
    kind.default_code()
}
