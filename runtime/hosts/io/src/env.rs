//! Captures environment information for time operations in `std.io`.
//!
//! Reads variables such as `TZ`, `LC_TIME`, and `LANG` and keeps a snapshot
//! for time errors and diagnostics.

use std::env;

/// Time zone and locale environment information available to `std.io`.
///
/// Stores the values read by `time_env_snapshot` for
/// time zone and locale resolution.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::time_env_snapshot;
///
/// let snapshot = time_env_snapshot();
/// let _ = snapshot.platform();
/// ```
///
/// # Notes
///
/// - The caller owns the `TimeEnvSnapshot`.
/// - The snapshot owns the captured environment values.
/// - Shared reads are thread-safe.
#[derive(Debug, Clone)]
pub struct TimeEnvSnapshot {
    /// Value of `TZ`, with empty strings treated as absent.
    timezone_env: Option<String>,
    /// Value of `LC_TIME` or `LANG`, with empty strings treated as absent.
    locale_env: Option<String>,
    /// OS name from `std::env::consts::OS`.
    platform: &'static str,
}

impl TimeEnvSnapshot {
    /// Returns the value of `TZ`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::time_env_snapshot;
    ///
    /// let snapshot = time_env_snapshot();
    /// let _ = snapshot.timezone_env();
    /// ```
    ///
    /// # Notes
    ///
    /// - The result is borrowed.
    /// - The returned `&str` borrows from `self`.
    /// - Shared reads are thread-safe.
    pub fn timezone_env(&self) -> Option<&str> {
        self.timezone_env.as_deref()
    }

    /// Returns the locale environment value.
    ///
    /// Uses `LANG` when `LC_TIME` is absent.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::time_env_snapshot;
    ///
    /// let snapshot = time_env_snapshot();
    /// let _ = snapshot.locale_env();
    /// ```
    ///
    /// # Notes
    ///
    /// - The result is borrowed.
    /// - The returned `&str` borrows from `self`.
    /// - Shared reads are thread-safe.
    pub fn locale_env(&self) -> Option<&str> {
        self.locale_env.as_deref()
    }

    /// Returns the operating system name.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::time_env_snapshot;
    ///
    /// let snapshot = time_env_snapshot();
    /// let _ = snapshot.platform();
    /// ```
    ///
    /// # Notes
    ///
    /// - The result is borrowed.
    /// - Returns an `&'static str`.
    /// - Shared reads are thread-safe.
    pub fn platform(&self) -> &'static str {
        self.platform
    }
}

/// Reads `TZ`, `LC_TIME`, and `LANG` into an environment snapshot.
///
/// Falls back to `LANG` when `LC_TIME` is absent and treats empty values
/// as `None`. The [`TimeEnvSnapshot`] owns the captured values.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::time_env_snapshot;
///
/// std::env::set_var("TZ", "UTC");
/// let snapshot = time_env_snapshot();
/// assert_eq!(snapshot.timezone_env(), Some("UTC"));
/// std::env::remove_var("TZ");
/// ```
///
/// # Notes
///
/// - The caller owns the returned [`TimeEnvSnapshot`].
/// - The snapshot owns the captured environment values.
/// - Shared reads are thread-safe.
///
/// See also: [`TimeEnvSnapshot`]
pub fn time_env_snapshot() -> TimeEnvSnapshot {
    let timezone_env = read_var("TZ");
    let locale_env = read_var("LC_TIME").or_else(|| read_var("LANG"));
    TimeEnvSnapshot {
        timezone_env,
        locale_env,
        platform: std::env::consts::OS,
    }
}

/// Reads an environment variable and maps an empty string to `None`.
fn read_var(name: &str) -> Option<String> {
    match env::var(name) {
        Ok(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        Err(_) => None,
    }
}
