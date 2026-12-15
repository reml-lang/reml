//! OS-specific file permissions.
//!
//! Holds permissions from Unix and Windows in one representation.
//! [`FileOptions`](crate::io::FileOptions) and [`FileMetadata`](crate::io::FileMetadata)
//! use it for opening files and reporting metadata.

use std::fs::{Metadata as StdMetadata, OpenOptions};

use super::{IoError, IoErrorKind, IoResult};

#[cfg(target_family = "unix")]
const UNIX_PERMISSION_BITS_MASK: u32 = 0o7777;

/// Cross-platform representation of file permissions.
///
/// Preserves platform values for reading and applying permissions.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::FilePermissions;
///
/// let perms = FilePermissions::unix_mode(0o644);
/// assert_eq!(perms.unix_mode_value(), Some(0o644));
/// ```
///
/// # Notes
///
/// - `FilePermissions` owns its values.
/// - The type holds no borrowed references.
/// - The `Copy` values can safely be shared between threads.
///
/// See [`FileOptions`](crate::io::FileOptions) and [`FileMetadata`](crate::io::FileMetadata).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FilePermissions {
    /// Unix `st_mode` value.
    unix_mode: Option<u32>,
    /// Windows `FILE_ATTRIBUTE_*` value.
    windows_attributes: Option<u32>,
}

impl FilePermissions {
    /// Creates permissions from a Unix mode value.
    ///
    /// Stores the mode as given and validates the permission bits when applying it.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::FilePermissions;
    ///
    /// let perms = FilePermissions::unix_mode(0o600);
    /// assert_eq!(perms.unix_mode_value(), Some(0o600));
    /// ```
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - The result retains no references.
    /// - The `Copy` value can safely be shared between threads.
    pub const fn unix_mode(mode: u32) -> Self {
        Self {
            unix_mode: Some(mode),
            windows_attributes: None,
        }
    }

    /// Creates permissions from Windows `FILE_ATTRIBUTE_*` values.
    ///
    /// Stores the attributes unchanged without validation.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::FilePermissions;
    ///
    /// let perms = FilePermissions::windows_attributes(0x1);
    /// assert_eq!(perms.windows_attributes_value(), Some(0x1));
    /// ```
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - The result retains no references.
    /// - The `Copy` value can safely be shared between threads.
    pub const fn windows_attributes(attributes: u32) -> Self {
        Self {
            unix_mode: None,
            windows_attributes: Some(attributes),
        }
    }

    /// Returns the Unix mode value.
    ///
    /// Returns `None` if `unix_mode` is absent.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::FilePermissions;
    ///
    /// let perms = FilePermissions::unix_mode(0o644);
    /// assert_eq!(perms.unix_mode_value(), Some(0o644));
    /// ```
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - The result is copied without borrowing.
    /// - Concurrent calls through shared references are safe.
    pub fn unix_mode_value(&self) -> Option<u32> {
        self.unix_mode
    }

    /// Returns the Windows attribute value.
    ///
    /// Returns `None` if `windows_attributes` is absent.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::FilePermissions;
    ///
    /// let perms = FilePermissions::windows_attributes(0x1);
    /// assert_eq!(perms.windows_attributes_value(), Some(0x1));
    /// ```
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - The result is copied without borrowing.
    /// - Concurrent calls through shared references are safe.
    pub fn windows_attributes_value(&self) -> Option<u32> {
        self.windows_attributes
    }

    /// Builds `FilePermissions` from operating system metadata.
    pub(crate) fn from_metadata(metadata: &StdMetadata) -> Self {
        let mut result = FilePermissions::default();
        #[cfg(target_family = "unix")]
        {
            use std::os::unix::fs::MetadataExt;
            result.unix_mode = Some(metadata.mode() & UNIX_PERMISSION_BITS_MASK);
        }
        #[cfg(target_family = "windows")]
        {
            use std::os::windows::fs::MetadataExt;
            result.windows_attributes = Some(metadata.file_attributes());
        }
        result
    }

    /// Applies the stored permissions to `OpenOptions`.
    pub(crate) fn apply_to_open_options(&self, opts: &mut OpenOptions) -> IoResult<()> {
        #[cfg(target_family = "unix")]
        {
            if self.windows_attributes.is_some() {
                return Err(IoError::new(
                    IoErrorKind::UnsupportedPlatform,
                    "windows file attributes are not supported on this target",
                ));
            }
            if let Some(mode) = self.unix_mode {
                if mode & !UNIX_PERMISSION_BITS_MASK != 0 {
                    return Err(IoError::new(
                        IoErrorKind::InvalidInput,
                        "unix file mode contains bits outside the permission subset",
                    ));
                }
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(mode);
            }
        }
        #[cfg(target_family = "windows")]
        {
            if self.unix_mode.is_some() {
                return Err(IoError::new(
                    IoErrorKind::UnsupportedPlatform,
                    "unix file mode is not supported on this target",
                ));
            }
            if let Some(attributes) = self.windows_attributes {
                use std::os::windows::fs::OpenOptionsExt;
                opts.attributes(attributes);
            }
        }
        #[cfg(not(any(target_family = "unix", target_family = "windows")))]
        if !self.is_empty() {
            return Err(IoError::new(
                IoErrorKind::UnsupportedPlatform,
                "file permissions are not supported on this target",
            ));
        }
        Ok(())
    }

    /// Checks whether permission information is absent.
    ///
    /// Returns `true` when both `unix_mode` and `windows_attributes` are `None`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::FilePermissions;
    ///
    /// let perms = FilePermissions::default();
    /// assert!(perms.is_empty());
    /// ```
    ///
    /// # Notes
    ///
    /// - Only reads the stored values.
    /// - Returns a plain `bool`.
    /// - Concurrent calls through shared references are safe.
    pub fn is_empty(&self) -> bool {
        self.unix_mode.is_none() && self.windows_attributes.is_none()
    }
}
