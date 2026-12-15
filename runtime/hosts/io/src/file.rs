//! File handles for `std.io.file`.
//!
//! Adapts `std::fs::File` to the Reml I/O specification with capability checks
//! and effect recording, and maintains the legacy `std.io` entry points.
//! Use [`File::open`](crate::io::File::open) or
//! [`File::create`](crate::io::File::create) to obtain a handle.

use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use super::{
    adapters::{FsAdapter, CAP_FS_PERMISSIONS_READ, CAP_IO_FS_READ, CAP_IO_FS_WRITE},
    effects::{
        blocking_io_effect_labels, fs_sync_effect_labels, record_fs_sync_operation,
        record_io_operation,
    },
    metadata::FileMetadata,
    options::FileOptions,
    scope::FileHandleGuard,
    IoContext, IoError, IoErrorKind, IoResult,
};

/// File handle conforming to the `std.io` specification.
///
/// Wraps `std::fs::File` with permission checks and I/O effect tracking.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::File;
/// use std::io::Read;
/// use tempfile::tempdir;
///
/// let dir = tempdir()?;
/// let path = dir.path().join("sample.txt");
/// std::fs::write(&path, b"data")?;
///
/// let mut file = File::open(&path)?;
/// let mut buf = Vec::new();
/// file.read_to_end(&mut buf)?;
/// assert_eq!(buf, b"data");
/// # Ok::<(), reml_runtime::io::IoError>(())
/// ```
///
/// # Notes
///
/// - The `File` owns the underlying handle.
/// - The path is tied to the lifetime of the `File`.
/// - Thread safety follows `std::fs::File`.
///
/// See also: [`FileOptions`], [`FileMetadata`]
#[derive(Debug)]
pub struct File {
    /// OS file handle.
    handle: Option<std::fs::File>,
    /// Path used when opening the file.
    path: PathBuf,
    /// Guard for tracking leaked handles.
    #[allow(dead_code)]
    handle_guard: Option<FileHandleGuard>,
}

impl File {
    /// Opens an existing file for reading.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::File;
    /// use tempfile::tempdir;
    ///
    /// let dir = tempdir()?;
    /// let path = dir.path().join("read.txt");
    /// std::fs::write(&path, b"reml")?;
    ///
    /// let _file = File::open(&path)?;
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// - Returns `IoError` if the read permission check fails.
    /// - Returns `IoError` if `std::fs::File::open` fails.
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - Borrows `path` only for the duration of the call.
    /// - Thread safety follows `std::fs::File`.
    pub fn open<P: AsRef<Path>>(path: P) -> IoResult<Self> {
        let path_ref = path.as_ref();
        let context = operation_context("file.open", path_ref, CAP_IO_FS_READ);
        FsAdapter::global()
            .ensure_read_capability()
            .map_err(|err| err.with_context(context.clone()))?;

        record_io_operation(1);
        let handle =
            std::fs::File::open(path_ref).map_err(|err| IoError::from_std(err, context.clone()))?;
        Ok(Self {
            handle: Some(handle),
            path: path_ref.to_path_buf(),
            handle_guard: Some(FileHandleGuard::new()),
        })
    }

    /// Creates or opens a file with the specified options.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{File, FileOptions};
    /// use std::io::Write;
    /// use tempfile::tempdir;
    ///
    /// let dir = tempdir()?;
    /// let path = dir.path().join("created.txt");
    /// let options = FileOptions::new().write(true).create(true).truncate(true);
    ///
    /// let mut file = File::create(&path, options)?;
    /// file.write_all(b"data")?;
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// - Returns `IoError` if the write or permission-change check fails.
    /// - If reading is enabled, returns `IoError` if the read permission check fails.
    /// - Returns `IoError` if `std::fs::OpenOptions::open` fails.
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - The caller owns `options`, and the result does not retain a borrow.
    /// - Thread safety follows `std::fs::File`.
    pub fn create<P: AsRef<Path>>(path: P, options: FileOptions) -> IoResult<Self> {
        let path_ref = path.as_ref();
        let adapter = FsAdapter::global();

        let write_context = operation_context("file.create", path_ref, CAP_IO_FS_WRITE);
        let mut open_opts = OpenOptions::new();
        options
            .apply_to(&mut open_opts)
            .map_err(|err| err.with_context(write_context.clone()))?;
        adapter
            .ensure_write_capability()
            .map_err(|err| err.with_context(write_context.clone()))?;
        adapter
            .ensure_permissions_modify()
            .map_err(|err| err.with_context(write_context.clone()))?;

        if options.read_enabled() {
            let read_context = operation_context("file.create", path_ref, CAP_IO_FS_READ);
            adapter
                .ensure_read_capability()
                .map_err(|err| err.with_context(read_context))?;
        }

        record_io_operation(1);
        let handle = open_opts
            .open(path_ref)
            .map_err(|err| IoError::from_std(err, write_context.clone()))?;
        Ok(Self {
            handle: Some(handle),
            path: path_ref.to_path_buf(),
            handle_guard: Some(FileHandleGuard::new()),
        })
    }

    /// Returns the file path.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::File;
    /// use tempfile::tempdir;
    ///
    /// let dir = tempdir()?;
    /// let path = dir.path().join("path.txt");
    /// std::fs::write(&path, b"data")?;
    ///
    /// let file = File::open(&path)?;
    /// assert_eq!(file.path(), path.as_path());
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned path borrows from the `File`.
    /// - Returned references borrow from `self`.
    /// - Concurrent calls through shared references are safe.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Checks whether the handle is still open.
    ///
    /// Used for checks inside the Rust facade. The native handle remains private.
    pub fn is_open(&self) -> bool {
        self.handle.is_some()
    }

    /// Explicitly closes the OS file handle.
    ///
    /// Repeated calls succeed. The first call releases the resource and its leak tracker
    /// owner exactly once. Later I/O operations are rejected.
    pub fn close(&mut self) -> IoResult<()> {
        let Some(handle) = self.handle.take() else {
            return Ok(());
        };
        drop(handle);
        self.handle_guard.take();
        record_io_operation(1);
        Ok(())
    }

    /// Gets file metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::File;
    /// use tempfile::tempdir;
    ///
    /// let dir = tempdir()?;
    /// let path = dir.path().join("meta.txt");
    /// std::fs::write(&path, b"data")?;
    ///
    /// let file = File::open(&path)?;
    /// let metadata = file.metadata()?;
    /// assert_eq!(metadata.size(), 4);
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// - Returns `IoError` if the read or permission lookup check fails.
    /// - Returns `IoError` if `std::fs::metadata` fails.
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - Returns a snapshot taken at the time of the call.
    /// - Concurrent calls through shared references are safe.
    pub fn metadata(&self) -> IoResult<FileMetadata> {
        self.ensure_open("file.metadata")?;
        metadata_for_path(&self.path)
    }

    /// Gets metadata for the given path.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::File;
    /// use tempfile::tempdir;
    ///
    /// let dir = tempdir()?;
    /// let path = dir.path().join("meta_at.txt");
    /// std::fs::write(&path, b"data")?;
    ///
    /// let metadata = File::metadata_at(&path)?;
    /// assert_eq!(metadata.size(), 4);
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// - Returns `IoError` if the read or permission lookup check fails.
    /// - Returns `IoError` if `std::fs::metadata` fails.
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - Borrows `path` only for the duration of the call.
    /// - Concurrent calls through shared references are safe.
    pub fn metadata_at<P: AsRef<Path>>(path: P) -> IoResult<FileMetadata> {
        let path_ref = path.as_ref();
        metadata_for_path(path_ref)
    }

    /// Removes the file.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::File;
    /// use tempfile::tempdir;
    ///
    /// let dir = tempdir()?;
    /// let path = dir.path().join("remove.txt");
    /// std::fs::write(&path, b"data")?;
    ///
    /// File::remove(&path)?;
    /// assert!(!path.exists());
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// - Returns `IoError` if the write permission check fails.
    /// - Returns `IoError` if `std::fs::remove_file` fails.
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - Borrows `path` only for the duration of the call.
    /// - Concurrent calls through shared references are safe.
    pub fn remove<P: AsRef<Path>>(path: P) -> IoResult<()> {
        let path_ref = path.as_ref();
        let adapter = FsAdapter::global();
        let context = operation_context("file.remove", path_ref, CAP_IO_FS_WRITE);
        adapter
            .ensure_write_capability()
            .map_err(|err| err.with_context(context.clone()))?;

        record_io_operation(1);
        fs::remove_file(path_ref).map_err(|err| IoError::from_std(err, context))
    }

    /// Synchronizes file data and metadata to storage.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{File, FileOptions};
    /// use std::io::Write;
    /// use tempfile::tempdir;
    ///
    /// let dir = tempdir()?;
    /// let path = dir.path().join("sync_all.txt");
    /// let options = FileOptions::new().write(true).create(true).truncate(true);
    ///
    /// let mut file = File::create(&path, options)?;
    /// file.write_all(b"data")?;
    /// file.sync_all()?;
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `IoError` if `std::fs::File::sync_all` fails.
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - Includes all buffers managed by the OS for this file.
    /// - Requires exclusive access to the file wrapper.
    pub fn sync_all(&mut self) -> IoResult<()> {
        record_fs_sync_operation();
        self.handle_ref("file.sync_all")?.sync_all().map_err(|err| {
            IoError::from_std(
                err,
                self.sync_operation_context("file.sync_all", CAP_IO_FS_WRITE),
            )
        })
    }

    /// Synchronizes file data to storage.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{File, FileOptions};
    /// use std::io::Write;
    /// use tempfile::tempdir;
    ///
    /// let dir = tempdir()?;
    /// let path = dir.path().join("sync_data.txt");
    /// let options = FileOptions::new().write(true).create(true).truncate(true);
    ///
    /// let mut file = File::create(&path, options)?;
    /// file.write_all(b"data")?;
    /// file.sync_data()?;
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `IoError` if `std::fs::File::sync_data` fails.
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - Metadata synchronization depends on the OS.
    /// - Requires exclusive access to the file wrapper.
    pub fn sync_data(&mut self) -> IoResult<()> {
        record_fs_sync_operation();
        self.handle_ref("file.sync_data")?
            .sync_data()
            .map_err(|err| {
                IoError::from_std(
                    err,
                    self.sync_operation_context("file.sync_data", CAP_IO_FS_WRITE),
                )
            })
    }

    /// Specification alias for `sync`.
    ///
    /// The current runtime implements this as a full [`File::sync_all`].
    pub fn sync(&mut self) -> IoResult<()> {
        self.sync_all()
    }

    #[allow(dead_code)]
    /// Borrows the underlying `std::fs::File` for internal use.
    pub(crate) fn as_std(&self) -> Option<&std::fs::File> {
        self.handle.as_ref()
    }

    #[allow(dead_code)]
    /// Builds shared context for file operations.
    fn operation_context(&self, operation: &'static str, capability: &'static str) -> IoContext {
        IoContext::new(operation)
            .with_path(self.path.clone())
            .with_capability(capability)
            .with_effects(blocking_io_effect_labels())
    }

    /// Builds the I/O context for file synchronization.
    fn sync_operation_context(
        &self,
        operation: &'static str,
        capability: &'static str,
    ) -> IoContext {
        IoContext::new(operation)
            .with_path(self.path.clone())
            .with_capability(capability)
            .with_effects(fs_sync_effect_labels())
    }

    fn ensure_open(&self, operation: &'static str) -> IoResult<()> {
        if self.is_open() {
            Ok(())
        } else {
            Err(self.closed_error(operation))
        }
    }

    fn handle_ref(&self, operation: &'static str) -> IoResult<&std::fs::File> {
        self.handle
            .as_ref()
            .ok_or_else(|| self.closed_error(operation))
    }

    fn closed_error(&self, operation: &'static str) -> IoError {
        IoError::new(IoErrorKind::Closed, "file handle is closed")
            .with_context(self.operation_context(operation, CAP_IO_FS_WRITE))
    }
}

impl Drop for File {
    fn drop(&mut self) {
        if self.handle.take().is_some() {
            self.handle_guard.take();
            record_io_operation(1);
        }
    }
}

impl Read for File {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.handle.as_mut().ok_or_else(closed_std_error)?.read(buf)
    }
}

impl Write for File {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.handle
            .as_mut()
            .ok_or_else(closed_std_error)?
            .write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.handle.as_mut().ok_or_else(closed_std_error)?.flush()
    }
}

impl Seek for File {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.handle.as_mut().ok_or_else(closed_std_error)?.seek(pos)
    }
}

fn closed_std_error() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::NotConnected, "file handle is closed")
}

/// Builds an I/O context for the path and capability.
fn operation_context(operation: &'static str, path: &Path, capability: &'static str) -> IoContext {
    IoContext::new(operation)
        .with_path(path.to_path_buf())
        .with_capability(capability)
        .with_effects(blocking_io_effect_labels())
}

/// Gets `FileMetadata` with permission checks.
fn metadata_for_path(path: &Path) -> IoResult<FileMetadata> {
    let adapter = FsAdapter::global();
    let read_context = operation_context("file.metadata", path, CAP_IO_FS_READ);
    adapter
        .ensure_read_capability()
        .map_err(|err| err.with_context(read_context.clone()))?;
    let perm_context = operation_context("file.metadata", path, CAP_FS_PERMISSIONS_READ);
    adapter
        .ensure_permissions_read()
        .map_err(|err| err.with_context(perm_context.clone()))?;

    record_io_operation(1);
    fs::metadata(path)
        .map(FileMetadata::from_std)
        .map_err(|err| IoError::from_std(err, perm_context))
}
