//! Compatibility facade for the `std.io` effect handler.
//!
//! Connects the existing `FileOptions` and `File` APIs to
//! the specification's `IoOpenMode`, `IoHandle`, and `IoLogEvent`.

use std::path::{Path, PathBuf};

use crate::prelude::ensure::DiagnosticSeverity;

use super::{File, FileOptions, IoResult};

/// Open mode used by the effect handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IoOpenMode {
    /// Read mode.
    Read,
    /// Write mode.
    Write,
    /// Append mode.
    Append,
    /// Create mode.
    Create,
    /// Write mode with truncation.
    Truncate,
}

/// Opaque effect handler handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IoHandle(u64);

impl IoHandle {
    /// Builds an `IoHandle` from a raw identifier.
    pub fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Returns the raw identifier.
    pub fn raw(self) -> u64 {
        self.0
    }
}

/// Audit event passed to `log_io`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IoLogEvent {
    /// Operation name, such as `config.load`.
    pub operation: String,
    /// Target path.
    pub path: Option<PathBuf>,
    /// Number of bytes processed.
    pub bytes: Option<u64>,
    /// Capability used by the operation.
    pub capability: Option<String>,
    /// Audit severity.
    pub severity: DiagnosticSeverity,
    /// Additional message.
    pub message: Option<String>,
}

impl IoLogEvent {
    /// Creates a minimal event.
    pub fn new(operation: impl Into<String>) -> Self {
        Self {
            operation: operation.into(),
            path: None,
            bytes: None,
            capability: None,
            severity: DiagnosticSeverity::Info,
            message: None,
        }
    }

    /// Attaches the path.
    pub fn with_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.path = Some(path.into());
        self
    }

    /// Attaches the byte count.
    pub fn with_bytes(mut self, bytes: u64) -> Self {
        self.bytes = Some(bytes);
        self
    }

    /// Attaches the capability.
    pub fn with_capability(mut self, capability: impl Into<String>) -> Self {
        self.capability = Some(capability.into());
        self
    }

    /// Sets the severity.
    pub fn with_severity(mut self, severity: DiagnosticSeverity) -> Self {
        self.severity = severity;
        self
    }

    /// Sets a supplemental message.
    pub fn with_message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }
}

/// Converts `FileOptions` to an `IoOpenMode`.
pub fn mode_from(options: &FileOptions) -> IoOpenMode {
    if !options.read_enabled() && options.write_enabled() {
        IoOpenMode::Write
    } else if options.read_enabled() && !options.write_enabled() {
        IoOpenMode::Read
    } else if options.write_enabled() {
        // Once append, truncate, and create getters are available,
        // use them to distinguish the modes more precisely.
        IoOpenMode::Write
    } else {
        IoOpenMode::Read
    }
}

/// Converts `IoOpenMode` to `FileOptions`.
pub fn options_from_mode(mode: IoOpenMode) -> FileOptions {
    match mode {
        IoOpenMode::Read => FileOptions::new().read(true).write(false),
        IoOpenMode::Write => FileOptions::new().read(false).write(true),
        IoOpenMode::Append => FileOptions::new().read(false).append(true).create(true),
        IoOpenMode::Create => FileOptions::new().read(false).write(true).create(true),
        IoOpenMode::Truncate => FileOptions::new()
            .read(false)
            .write(true)
            .truncate(true)
            .create(true),
    }
}

/// Compatibility helper that opens a file using an `IoOpenMode`.
pub fn open_with_mode(path: impl AsRef<Path>, mode: IoOpenMode) -> IoResult<File> {
    match mode {
        IoOpenMode::Read => File::open(path),
        _ => File::create(path, options_from_mode(mode)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_from_defaults_to_read() {
        assert_eq!(mode_from(&FileOptions::new()), IoOpenMode::Read);
    }

    #[test]
    fn mode_from_write_option_becomes_write() {
        let options = FileOptions::new().read(false).write(true);
        assert_eq!(mode_from(&options), IoOpenMode::Write);
    }
}
