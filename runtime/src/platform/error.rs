//! Error types shared by the direct platform APIs.

use std::error::Error;
use std::fmt;

/// Result type for platform APIs.
pub type PlatformResult<T> = Result<T, PlatformError>;

/// Platform API error kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformErrorKind {
    /// Invalid input.
    InvalidInput,
    /// Capability or stage validation failed.
    CapabilityDenied,
    /// No implementation for this OS.
    Unsupported,
    /// The OS call failed.
    SystemFailure,
}

/// Platform API error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformError {
    /// Target layer that failed, such as `platform.posix`.
    pub platform: &'static str,
    /// API that was called.
    pub api: &'static str,
    /// Error kind.
    pub kind: PlatformErrorKind,
    /// Platform error code, when known.
    pub code: Option<i32>,
    /// Additional message.
    pub message: String,
}

impl PlatformError {
    /// Builds a platform API error.
    pub fn new(
        platform: &'static str,
        api: &'static str,
        kind: PlatformErrorKind,
        message: impl Into<String>,
    ) -> Self {
        Self {
            platform,
            api,
            kind,
            code: None,
            message: message.into(),
        }
    }

    /// Attaches a platform error code.
    pub fn with_code(mut self, code: i32) -> Self {
        self.code = Some(code);
        self
    }
}

impl fmt::Display for PlatformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(code) = self.code {
            write!(
                f,
                "{} (platform={}, api={}, kind={:?}, code={})",
                self.message, self.platform, self.api, self.kind, code
            )
        } else {
            write!(
                f,
                "{} (platform={}, api={}, kind={:?})",
                self.message, self.platform, self.api, self.kind
            )
        }
    }
}

impl Error for PlatformError {}
