//! Manages file options passed to `std::fs::OpenOptions`.
//!
//! Groups read, write, creation, and permission settings for
//! `std.io.file` APIs such as `File::create`.

use std::fs::OpenOptions;

use super::permissions::FilePermissions;
use super::{IoError, IoErrorKind, IoResult};

/// File options for `std.io.file` applied to `std::fs::OpenOptions`.
///
/// Groups read, write, creation, and permission settings for APIs such as `File::create`.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::FileOptions;
///
/// let options = FileOptions::new().read(true).write(true);
/// assert!(options.read_enabled());
/// ```
///
/// # Notes
///
/// - The `FileOptions` owns its settings.
/// - Holds no borrowed references.
/// - Concurrent reads through shared references are safe.
///
/// See also: [`crate::io::File`], [`crate::io::FilePermissions`]
#[derive(Debug, Clone)]
pub struct FileOptions {
    /// Enables reading.
    read: bool,
    /// Enables writing.
    write: bool,
    /// Enables appending.
    append: bool,
    /// Enables truncation.
    truncate: bool,
    /// Enables creation if needed.
    create: bool,
    /// Requires creating a new file.
    create_new: bool,
    /// OS-specific permissions.
    permissions: Option<FilePermissions>,
}

impl FileOptions {
    /// Creates the default file options.
    ///
    /// Enables only reading by default.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::FileOptions;
    ///
    /// let options = FileOptions::new();
    /// assert!(options.read_enabled());
    /// assert!(!options.write_enabled());
    /// ```
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - The result retains no references.
    /// - Reads through shared references are thread-safe.
    pub fn new() -> Self {
        Self {
            read: true,
            write: false,
            append: false,
            truncate: false,
            create: false,
            create_new: false,
            permissions: None,
        }
    }

    /// Sets the read flag.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::FileOptions;
    ///
    /// let options = FileOptions::new().read(false);
    /// assert!(!options.read_enabled());
    /// ```
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - The result retains no references.
    /// - Reads through shared references are thread-safe.
    pub fn read(mut self, read: bool) -> Self {
        self.read = read;
        self
    }

    /// Sets the write flag.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::FileOptions;
    ///
    /// let options = FileOptions::new().write(true);
    /// assert!(options.write_enabled());
    /// ```
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - The result retains no references.
    /// - Reads through shared references are thread-safe.
    pub fn write(mut self, write: bool) -> Self {
        self.write = write;
        self
    }

    /// Sets the append flag.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::FileOptions;
    ///
    /// let options = FileOptions::new().append(true);
    /// assert!(options.write_enabled());
    /// ```
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - The result retains no references.
    /// - Reads through shared references are thread-safe.
    pub fn append(mut self, append: bool) -> Self {
        self.append = append;
        self
    }

    /// Sets the truncate flag.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::FileOptions;
    ///
    /// let options = FileOptions::new().truncate(true);
    /// assert!(options.write_enabled());
    /// ```
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - The result retains no references.
    /// - Reads through shared references are thread-safe.
    pub fn truncate(mut self, truncate: bool) -> Self {
        self.truncate = truncate;
        self
    }

    /// Sets the create flag.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::FileOptions;
    ///
    /// let options = FileOptions::new().create(true);
    /// assert!(options.write_enabled());
    /// ```
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - The result retains no references.
    /// - Reads through shared references are thread-safe.
    pub fn create(mut self, create: bool) -> Self {
        self.create = create;
        self
    }

    /// Sets the create-new flag.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::FileOptions;
    ///
    /// let options = FileOptions::new().create_new(true);
    /// assert!(options.write_enabled());
    /// ```
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - The result retains no references.
    /// - Reads through shared references are thread-safe.
    pub fn create_new(mut self, create_new: bool) -> Self {
        self.create_new = create_new;
        self
    }

    /// Sets the permissions.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{FileOptions, FilePermissions};
    ///
    /// let permissions = FilePermissions::unix_mode(0o644);
    /// let options = FileOptions::new().permissions(permissions);
    /// assert!(options.permissions_snapshot().is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - Copies the `FilePermissions`.
    /// - Reads through shared references are thread-safe.
    pub fn permissions(mut self, permissions: FilePermissions) -> Self {
        self.permissions = Some(permissions);
        self
    }

    /// Checks whether reading is enabled.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::FileOptions;
    ///
    /// let options = FileOptions::new();
    /// assert!(options.read_enabled());
    /// ```
    ///
    /// # Notes
    ///
    /// - The result is copied without borrowing.
    /// - Only reads the stored flags.
    /// - Concurrent calls through shared references are safe.
    pub fn read_enabled(&self) -> bool {
        self.read
    }

    /// Checks whether writing is enabled.
    ///
    /// Returns `true` when any of `write`, `append`, `truncate`,
    /// `create`, or `create_new` is enabled.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::FileOptions;
    ///
    /// let options = FileOptions::new().append(true);
    /// assert!(options.write_enabled());
    /// ```
    ///
    /// # Notes
    ///
    /// - The result is copied without borrowing.
    /// - Only reads the stored flags.
    /// - Concurrent calls through shared references are safe.
    pub fn write_enabled(&self) -> bool {
        self.write || self.append || self.truncate || self.create || self.create_new
    }

    /// Returns the specified permissions.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{FileOptions, FilePermissions};
    ///
    /// let options = FileOptions::new().permissions(FilePermissions::unix_mode(0o600));
    /// assert!(options.permissions_snapshot().is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies the `Option<FilePermissions>`.
    /// - The result holds no borrowed references.
    /// - Concurrent calls through shared references are safe.
    pub fn permissions_snapshot(&self) -> Option<FilePermissions> {
        self.permissions
    }

    /// Applies the stored settings to `std::fs::OpenOptions`.
    pub(crate) fn apply_to(&self, opts: &mut OpenOptions) -> IoResult<()> {
        if self.append && self.truncate {
            return Err(IoError::new(
                IoErrorKind::InvalidInput,
                "append and truncate cannot both be enabled",
            ));
        }
        opts.read(self.read)
            .write(self.write)
            .append(self.append)
            .truncate(self.truncate)
            .create(self.create)
            .create_new(self.create_new);
        if let Some(permissions) = self.permissions {
            permissions.apply_to_open_options(opts)?;
        }
        Ok(())
    }
}

impl Default for FileOptions {
    fn default() -> Self {
        Self::new()
    }
}
