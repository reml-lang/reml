//! Supports the compatibility name `std.system.Daemon`.
//! `std.platform.system.daemon` current Rust facade owner.
//!
//! Defines the public boundary for `DaemonOptions`, `DaemonError`, `daemonize`,
//! and `write_pid_file`. Process operations and daemon-specific native exports
//! are implemented separately. Wave C Patch M-1 consolidates daemon operations in
//! `system/daemon_lane.rs`, while dependencies on process operations
//! remain in their existing modules.
//!
//! Phases 1 through 3 provide a minimal Unix implementation.
//! Calls on Windows return `Unsupported`.

use std::error::Error;
use std::fmt;

use crate::path::PathBuf;

/// Result type for daemon operations.
pub type DaemonResult<T> = Result<T, Box<DaemonError>>;

/// Stable failure kind for daemon operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DaemonErrorKind {
    Unsupported,
    PermissionDenied,
    InvalidConfig,
    IoFailure,
}

/// Read-only error value from a daemon operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonError {
    pub kind: DaemonErrorKind,
    pub message: String,
}

impl DaemonError {
    pub fn new(kind: DaemonErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

impl fmt::Display for DaemonError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:?}: {}", self.kind, self.message)
    }
}

impl Error for DaemonError {}

/// Daemon startup options.
///
/// Holds the daemon identity, PID file path, and working directory.
///
/// # Examples
///
/// ```
/// use reml_runtime::path::PathBuf;
/// use reml_runtime::system::daemon::DaemonOptions;
///
/// let config = DaemonOptions {
///     name: "reml-worker".to_string(),
///     pid_file: Some(PathBuf::from_std(std::path::PathBuf::from("/var/run/reml-worker.pid"))),
///     working_dir: Some(PathBuf::from_std(std::path::PathBuf::from("/var/lib/reml-worker"))),
/// };
/// let _ = config;
/// ```
///
/// # Notes
///
/// - All fields are owned values.
/// - Concurrent reads through shared references are safe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonOptions {
    /// Name identifying the daemon.
    pub name: String,
    /// Destination path for the PID file.
    pub pid_file: Option<PathBuf>,
    /// Working directory after daemonization.
    pub working_dir: Option<PathBuf>,
}

pub use super::daemon_lane::{daemonize, write_pid_file};
