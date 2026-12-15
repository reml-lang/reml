//! Minimal `anyhow`-compatible API for the runtime.
//!
//! Provides `anyhow`-style result handling without an external dependency,
//! including in environments with restricted networking. See
//! [`Error`](crate::anyhow::Error), [`Result`](crate::anyhow::Result), and [`anyhow`](crate::anyhow::anyhow()).
//!
//! # Notes
//!
//! - Examples in this module are marked `ignore`.

use std::error::Error as StdError;
use std::fmt;

/// Lightweight runtime substitute for `anyhow::Error`.
///
/// Stores only a message so the runtime can provide `anyhow::Result`-style
/// handling without fetching another dependency in restricted environments.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime_core::anyhow::Error;
/// let err = Error::new("Operation failed");
/// assert_eq!(err.to_string(), "Operation failed");
/// ```
///
/// # Notes
///
/// - The `Error` owns the message.
/// - The error holds only shareable state and is thread-safe through shared references.
#[derive(Debug)]
pub struct Error {
    message: String,
}

impl Error {
    /// Constructs an `Error` from a message.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// # use reml_runtime_core::anyhow::Error;
    /// let err = Error::new("Invalid input");
    /// assert_eq!(err.to_string(), "Invalid input");
    /// ```
    ///
    /// # Notes
    ///
    /// - The `Error` takes ownership of the resulting string.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl StdError for Error {}

/// Result alias compatible with `anyhow::Result`.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime_core::anyhow::{anyhow, Result};
/// fn parse_ok(value: bool) -> Result<()> {
///     if value {
///         Ok(())
///     } else {
///         Err(anyhow("Operation failed"))
///     }
/// }
/// let _ = parse_ok(true)?;
/// # Ok::<(), reml_runtime_core::anyhow::Error>(())
/// ```
pub type Result<T> = std::result::Result<T, Error>;

/// Builds an error from a message, like `anyhow!(..)`.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime_core::anyhow::anyhow;
/// let err = anyhow("Processing failed");
/// assert_eq!(err.to_string(), "Processing failed");
/// ```
///
/// # Notes
///
/// - Delegates to [`Error::new`].
pub fn anyhow(message: impl Into<String>) -> Error {
    Error::new(message)
}
