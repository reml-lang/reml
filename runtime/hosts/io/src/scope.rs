//! Scoped resource management.
//!
//! Provides guards and helpers that clean up [`File`](crate::io::File) handles and temporary directories
//! when their scopes end.

use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, AtomicUsize, Ordering},
};

use super::{
    adapters::{FsAdapter, CAP_IO_FS_WRITE},
    effects::{blocking_io_effect_labels, record_io_operation},
    options::FileOptions,
    File, IoContext, IoError, IoResult,
};

/// General-purpose guard that runs cleanup on scope exit.
///
/// Passes the stored value to the cleanup function on drop.
/// Calling `into_inner` extracts the value and skips cleanup.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::ScopeGuard;
///
/// let mut cleaned = false;
/// {
///     let _guard = ScopeGuard::new((), |_| cleaned = true);
/// }
/// assert!(cleaned);
/// ```
///
/// # Notes
///
/// - The guard owns `T` and `F`.
/// - Extracting the value with `into_inner` skips cleanup.
#[allow(dead_code)]
#[derive(Debug)]
pub struct ScopeGuard<T, F>
where
    F: FnOnce(T),
{
    value: Option<T>,
    on_drop: Option<F>,
}

impl<T, F> ScopeGuard<T, F>
where
    F: FnOnce(T),
{
    /// Creates a guard that cleans up on scope exit.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::ScopeGuard;
    ///
    /// let mut dropped = false;
    /// {
    ///     let _guard = ScopeGuard::new(1, |_| dropped = true);
    /// }
    /// assert!(dropped);
    /// ```
    ///
    /// # Notes
    ///
    /// - Moves `value` and `on_drop` into the guard.
    pub fn new(value: T, on_drop: F) -> Self {
        Self {
            value: Some(value),
            on_drop: Some(on_drop),
        }
    }

    /// Borrows the contained value.
    ///
    /// # Panics
    ///
    /// Panics if the guard no longer contains a value.
    pub fn value(&self) -> &T {
        self.value.as_ref().expect("scope guard released value")
    }

    /// Mutably borrows the contained value.
    ///
    /// # Panics
    ///
    /// Panics if the guard no longer contains a value.
    pub fn value_mut(&mut self) -> &mut T {
        self.value.as_mut().expect("scope guard released value")
    }

    /// Extracts the value from the guard.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::ScopeGuard;
    ///
    /// let guard = ScopeGuard::new(42_u32, |_value| panic!("drop should not run"));
    /// let value = guard.into_inner();
    /// assert_eq!(value, 42);
    /// ```
    ///
    /// # Notes
    ///
    /// - Skips the cleanup function.
    pub fn into_inner(mut self) -> T {
        self.on_drop.take();
        self.value
            .take()
            .expect("scope guard released value before into_inner")
    }
}

impl<T, F> Drop for ScopeGuard<T, F>
where
    F: FnOnce(T),
{
    fn drop(&mut self) {
        if let (Some(value), Some(on_drop)) = (self.value.take(), self.on_drop.take()) {
            on_drop(value);
        }
    }
}

/// Scope mode for the [`File`] API.
///
/// Mode passed to [`with_file`].
///
/// # Examples
///
/// ```
/// use reml_runtime::io::{FileOptions, ScopedFileMode};
///
/// let mode = ScopedFileMode::create(FileOptions::new().write(true).create(true));
/// let _ = mode;
/// ```
///
/// # Notes
///
/// - Defaults to `Open`, which opens an existing file.
#[derive(Debug, Clone, Default)]
pub enum ScopedFileMode {
    /// Opens an existing file.
    #[default]
    Open,
    /// Creates or opens a file with the supplied options.
    Create(FileOptions),
}

impl ScopedFileMode {
    /// Builds a create mode.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{FileOptions, ScopedFileMode};
    ///
    /// let options = FileOptions::new().write(true).create(true);
    /// let _mode = ScopedFileMode::create(options);
    /// ```
    ///
    /// # Notes
    ///
    /// - Creation follows `FileOptions`.
    pub fn create(options: FileOptions) -> Self {
        Self::Create(options)
    }
}

/// Manages a [`File`] within a scope.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::{with_file, FileOptions, ScopedFileMode};
///
/// # fn run() -> reml_runtime::io::IoResult<()> {
/// let path = std::env::temp_dir().join("reml_with_file.txt");
/// let options = FileOptions::new().write(true).create(true).truncate(true);
/// with_file(&path, ScopedFileMode::create(options), |_file| Ok(()))?;
/// let _ = std::fs::remove_file(&path);
/// # Ok(())
/// # }
/// # run().unwrap();
/// ```
///
/// # Errors
///
/// Returns `Err` if `File::open` or `File::create` fails.
///
/// # Notes
///
/// - The scope owns the file handle.
pub fn with_file<P, F, T>(path: P, mode: ScopedFileMode, f: F) -> IoResult<T>
where
    P: AsRef<Path>,
    F: FnOnce(&mut File) -> IoResult<T>,
{
    let path_ref = path.as_ref();
    let mut file = match mode {
        ScopedFileMode::Open => File::open(path_ref)?,
        ScopedFileMode::Create(options) => File::create(path_ref, options)?,
    };
    f(&mut file)
}

/// Creates a temporary directory and removes it when the scope ends.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::with_temp_dir;
///
/// # fn run() -> reml_runtime::io::IoResult<()> {
/// with_temp_dir("reml-example", |dir| {
///     assert!(dir.path().is_dir());
///     Ok(())
/// })?;
/// # Ok(())
/// # }
/// # run().unwrap();
/// ```
///
/// # Errors
///
/// Returns `Err` if the directory cannot be created.
///
/// # Notes
///
/// - Dropping the [`TempDirGuard`] removes the directory.
pub fn with_temp_dir<F, T>(prefix: impl AsRef<str>, f: F) -> IoResult<T>
where
    F: FnOnce(&TempDirGuard) -> IoResult<T>,
{
    let adapter = FsAdapter::global();

    let path = unique_temp_dir(prefix.as_ref());
    let context = temp_dir_context("temp_dir.create", &path);
    adapter
        .ensure_write_capability()
        .map_err(|err| err.with_context(context.clone()))?;
    record_io_operation(1);
    fs::create_dir_all(&path).map_err(|err| IoError::from_std(err, context))?;

    let guard = TempDirGuard::new(path);
    f(&guard)
}

/// Snapshot of tracked resources.
///
/// `open_files` and `temp_dirs` are counts of currently live resources
/// created using the scope guards.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::leak_tracker_snapshot;
///
/// let snapshot = leak_tracker_snapshot();
/// let _ = snapshot;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeakTrackerSnapshot {
    /// Number of tracked file handles.
    pub open_files: usize,
    /// Number of tracked temporary directories.
    pub temp_dirs: usize,
}

/// Returns the current leak tracker counts.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::leak_tracker_snapshot;
///
/// let snapshot = leak_tracker_snapshot();
/// assert!(snapshot.open_files >= 0);
/// ```
pub fn leak_tracker_snapshot() -> LeakTrackerSnapshot {
    LeakTrackerSnapshot {
        open_files: FILE_HANDLES.load(Ordering::SeqCst),
        temp_dirs: TEMP_DIRS.load(Ordering::SeqCst),
    }
}

/// Resets the leak tracker.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::{leak_tracker_snapshot, reset_leak_tracker};
///
/// reset_leak_tracker();
/// let snapshot = leak_tracker_snapshot();
/// assert_eq!(snapshot.open_files, 0);
/// assert_eq!(snapshot.temp_dirs, 0);
/// ```
pub fn reset_leak_tracker() {
    FILE_HANDLES.store(0, Ordering::SeqCst);
    TEMP_DIRS.store(0, Ordering::SeqCst);
}

/// Scope guard for a temporary directory.
///
/// Manages the lifetime of the directory supplied through [`with_temp_dir`].
///
/// # Examples
///
/// ```
/// use reml_runtime::io::with_temp_dir;
///
/// # fn run() -> reml_runtime::io::IoResult<()> {
/// with_temp_dir("reml-guard", |dir| {
///     assert!(dir.path().is_dir());
///     Ok(())
/// })?;
/// # Ok(())
/// # }
/// # run().unwrap();
/// ```
///
/// # Notes
///
/// - Removes the directory on drop.
#[derive(Debug)]
pub struct TempDirGuard {
    path: PathBuf,
    #[allow(dead_code)]
    tracker: ResourceGuard,
}

impl TempDirGuard {
    /// Creates a temporary directory guard for the given path.
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            tracker: ResourceGuard::new(ResourceKind::TempDir),
        }
    }

    /// Returns the temporary directory path.
    ///
    /// # Notes
    ///
    /// - The returned path is borrowed.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
        // Decrement the counter when the ResourceGuard is dropped.
    }
}

/// Guard that increments and decrements the file handle counter.
#[derive(Debug)]
pub(crate) struct FileHandleGuard {
    #[allow(dead_code)]
    tracker: ResourceGuard,
}

impl FileHandleGuard {
    /// Creates a guard to track a live file handle.
    pub(crate) fn new() -> Self {
        Self {
            tracker: ResourceGuard::new(ResourceKind::FileHandle),
        }
    }
}

/// Updates the appropriate resource counter automatically.
#[derive(Debug)]
struct ResourceGuard {
    kind: ResourceKind,
}

impl ResourceGuard {
    /// Increments the selected counter and creates a guard.
    fn new(kind: ResourceKind) -> Self {
        increment_counter(kind);
        Self { kind }
    }
}

impl Drop for ResourceGuard {
    fn drop(&mut self) {
        decrement_counter(self.kind);
    }
}

/// Resource kind tracked for leaks.
#[derive(Debug, Clone, Copy)]
enum ResourceKind {
    /// A `File` handle.
    FileHandle,
    /// A temporary directory.
    TempDir,
}

/// Increments the counter for the resource kind.
fn increment_counter(kind: ResourceKind) {
    match kind {
        ResourceKind::FileHandle => {
            FILE_HANDLES.fetch_add(1, Ordering::SeqCst);
        }
        ResourceKind::TempDir => {
            TEMP_DIRS.fetch_add(1, Ordering::SeqCst);
        }
    }
}

/// Decrements the counter for the resource kind.
fn decrement_counter(kind: ResourceKind) {
    match kind {
        ResourceKind::FileHandle => {
            FILE_HANDLES.fetch_sub(1, Ordering::SeqCst);
        }
        ResourceKind::TempDir => {
            TEMP_DIRS.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// Builds an I/O context for a temporary directory.
fn temp_dir_context(operation: &'static str, path: &Path) -> IoContext {
    IoContext::new(operation)
        .with_path(path.to_path_buf())
        .with_capability(CAP_IO_FS_WRITE)
        .with_effects(blocking_io_effect_labels())
}

/// Generates a unique temporary directory path.
fn unique_temp_dir(prefix: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let suffix = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut base = env::temp_dir();
    let pid = std::process::id();
    let sanitized = prefix
        .chars()
        .map(|ch| if matches!(ch, '/' | '\\') { '_' } else { ch })
        .collect::<String>();
    base.push(format!("{sanitized}-reml-{pid}-{suffix}"));
    base
}

/// Counter for tracked file handles.
static FILE_HANDLES: AtomicUsize = AtomicUsize::new(0);
/// Counter for tracked temporary directories.
static TEMP_DIRS: AtomicUsize = AtomicUsize::new(0);
