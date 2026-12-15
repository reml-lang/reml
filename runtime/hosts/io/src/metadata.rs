//! File metadata snapshots.
//!
//! Captures `std::fs::Metadata` through [`File`](crate::io::File)
//! and stores the values observed at the time of the call
//! for the Reml `std.io` contract.

use std::fs::Metadata as StdMetadata;
use std::time::SystemTime;

use super::permissions::FilePermissions;

#[cfg(any(feature = "time", feature = "metrics"))]
use crate::time::Timestamp;
#[cfg(not(any(feature = "time", feature = "metrics")))]
use std::time::SystemTime as Timestamp;

/// Snapshot of metadata from the filesystem.
///
/// Stores file size, permissions, and timestamps from a single
/// `std::fs::Metadata` read.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::File;
/// use tempfile::tempdir;
///
/// let dir = tempdir()?;
/// let path = dir.path().join("sample.txt");
/// std::fs::write(&path, b"reml")?;
///
/// let metadata = File::metadata_at(&path)?;
/// assert_eq!(metadata.size(), 4);
/// # Ok::<(), reml_runtime::io::IoError>(())
/// ```
///
/// # Notes
///
/// - The `FileMetadata` owns its values.
/// - Timestamps the OS does not provide are represented as `None`.
/// - Concurrent reads through shared references are safe.
///
/// See also: [`File`](crate::io::File), [`FilePermissions`](crate::io::FilePermissions)
#[derive(Debug, Clone)]
pub struct FileMetadata {
    /// File size in bytes.
    size: u64,
    /// Read-only flag.
    readonly: bool,
    /// Whether the file is a directory.
    is_dir: bool,
    /// Permissions from the OS.
    permissions: FilePermissions,
    /// Creation time.
    created_at: Option<Timestamp>,
    /// Last modification time.
    modified_at: Option<Timestamp>,
    /// Last access time.
    accessed_at: Option<Timestamp>,
}

impl FileMetadata {
    /// Builds `FileMetadata` from standard library metadata.
    pub(crate) fn from_std(metadata: StdMetadata) -> Self {
        let readonly = metadata.permissions().readonly();
        let is_dir = metadata.is_dir();
        let size = metadata.len();
        Self {
            size,
            readonly,
            is_dir,
            permissions: FilePermissions::from_metadata(&metadata),
            created_at: convert_time(metadata.created()),
            modified_at: convert_time(metadata.modified()),
            accessed_at: convert_time(metadata.accessed()),
        }
    }

    /// Returns the file size.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::File;
    /// use tempfile::tempdir;
    ///
    /// let dir = tempdir()?;
    /// let path = dir.path().join("size.txt");
    /// std::fs::write(&path, b"size")?;
    ///
    /// let metadata = File::metadata_at(&path)?;
    /// assert_eq!(metadata.size(), 4);
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies the value.
    /// - Returns the value captured in the snapshot.
    /// - Concurrent calls through shared references are safe.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// Checks whether the file is read-only.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::File;
    /// use tempfile::tempdir;
    ///
    /// let dir = tempdir()?;
    /// let path = dir.path().join("readonly.txt");
    /// std::fs::write(&path, b"data")?;
    ///
    /// let metadata = File::metadata_at(&path)?;
    /// let _ = metadata.is_readonly();
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies the value.
    /// - Returns the state captured in the snapshot.
    /// - Concurrent calls through shared references are safe.
    pub fn is_readonly(&self) -> bool {
        self.readonly
    }

    /// Checks whether the file is a directory.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::File;
    /// use tempfile::tempdir;
    ///
    /// let dir = tempdir()?;
    /// let metadata = File::metadata_at(dir.path())?;
    /// assert!(metadata.is_dir());
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies the value.
    /// - Returns the state captured in the snapshot.
    /// - Concurrent calls through shared references are safe.
    pub fn is_dir(&self) -> bool {
        self.is_dir
    }

    /// Returns the permissions.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::File;
    /// use tempfile::tempdir;
    ///
    /// let dir = tempdir()?;
    /// let path = dir.path().join("perm.txt");
    /// std::fs::write(&path, b"data")?;
    ///
    /// let metadata = File::metadata_at(&path)?;
    /// let _ = metadata.permissions();
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies the `FilePermissions`.
    /// - The OS determines which permission information is available.
    /// - Concurrent calls through shared references are safe.
    pub fn permissions(&self) -> FilePermissions {
        self.permissions
    }

    /// Returns the creation time.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::File;
    /// use tempfile::tempdir;
    ///
    /// let dir = tempdir()?;
    /// let path = dir.path().join("created_at.txt");
    /// std::fs::write(&path, b"data")?;
    ///
    /// let metadata = File::metadata_at(&path)?;
    /// let _ = metadata.created_at();
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies the optional value.
    /// - Returns `None` when the OS does not provide the creation time.
    /// - Concurrent calls through shared references are safe.
    pub fn created_at(&self) -> Option<Timestamp> {
        self.created_at
    }

    /// Returns the modification time.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::File;
    /// use tempfile::tempdir;
    ///
    /// let dir = tempdir()?;
    /// let path = dir.path().join("modified_at.txt");
    /// std::fs::write(&path, b"data")?;
    ///
    /// let metadata = File::metadata_at(&path)?;
    /// let _ = metadata.modified_at();
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies the optional value.
    /// - Returns `None` if the filesystem does not provide a timestamp.
    /// - Concurrent calls through shared references are safe.
    pub fn modified_at(&self) -> Option<Timestamp> {
        self.modified_at
    }

    /// Returns the access time.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::File;
    /// use tempfile::tempdir;
    ///
    /// let dir = tempdir()?;
    /// let path = dir.path().join("accessed_at.txt");
    /// std::fs::write(&path, b"data")?;
    ///
    /// let metadata = File::metadata_at(&path)?;
    /// let _ = metadata.accessed_at();
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies the optional value.
    /// - Returns `None` when the environment does not record access times.
    /// - Concurrent calls through shared references are safe.
    pub fn accessed_at(&self) -> Option<Timestamp> {
        self.accessed_at
    }
}

#[cfg(any(feature = "time", feature = "metrics"))]
/// Converts a standard library time to a `Timestamp`.
fn convert_time(value: Result<SystemTime, std::io::Error>) -> Option<Timestamp> {
    match value {
        Ok(time) => Timestamp::from_system_time(time).ok(),
        Err(_) => None,
    }
}

#[cfg(not(any(feature = "time", feature = "metrics")))]
/// Uses the standard library time directly as a `Timestamp`.
fn convert_time(value: Result<SystemTime, std::io::Error>) -> Option<Timestamp> {
    value.ok()
}
