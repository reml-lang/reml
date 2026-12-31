//! Compatibility facade for the `std.io` effect handler.
//!
//! Connects the existing `FileOptions` and `File` APIs to
//! the specification's `IoOpenMode` and `IoHandle`.

use std::path::Path;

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
