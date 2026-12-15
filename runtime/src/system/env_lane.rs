//! Implements environment operations for `std.platform.system.env`.
//!
//! Wave C Patch M-2 consolidates `get_env`, `set_env`, `remove_env`, and their
//! error and context types here. Platform information and target metadata have separate providers.
//! Cache, config, working, home, and temporary path queries use these same error types.
//! Only native targets expose providers for the portable surface.
//! On Wasm, calls fail closed because the provider is unavailable.

use serde::{Deserialize, Serialize};
use std::env;
use std::error::Error;
use std::fmt;
use std::path::{PathBuf, MAIN_SEPARATOR};

use super::platform_info_lane::PlatformInfo;

/// Result type for environment variable operations.
pub type EnvResult<T> = Result<T, Box<EnvError>>;

/// Context of an environment variable operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvContext {
    /// Operation name, such as get, set, or remove.
    pub operation_name: String,
    /// Runtime platform information.
    pub platform: PlatformInfo,
}

/// Environment variable error kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EnvErrorKind {
    /// The requested environment variable is absent.
    NotFound,
    /// Permission for the operation was denied.
    PermissionDenied,
    /// The environment variable contains invalid UTF-8.
    InvalidEncoding,
    /// The current platform is unsupported.
    UnsupportedPlatform,
    /// The operation failed because of an I/O error.
    IoFailure,
}

/// Error from an environment variable operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvError {
    /// Error kind.
    pub kind: EnvErrorKind,
    /// Supplemental human-readable message.
    pub message: String,
    /// Key associated with the failure, when known.
    pub key: Option<String>,
    /// Operation context, when available.
    pub context: Option<EnvContext>,
}

impl EnvError {
    /// Builds an error from a kind and message.
    pub fn new(kind: EnvErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            key: None,
            context: None,
        }
    }

    /// Attaches the key.
    pub fn with_key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// Attaches operation context.
    pub fn with_context(mut self, context: EnvContext) -> Self {
        self.context = Some(context);
        self
    }
}

impl fmt::Display for EnvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.message)
    }
}

impl Error for EnvError {}

/// Reads an environment variable.
pub fn get_env(key: &str) -> EnvResult<Option<String>> {
    validate_key(key)?;
    let context = context_for("get");
    match env::var(key) {
        Ok(value) => Ok(Some(value)),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(env::VarError::NotUnicode(_)) => Err(Box::new(
            EnvError::new(
                EnvErrorKind::InvalidEncoding,
                "environment variable is not valid UTF-8",
            )
            .with_key(key)
            .with_context(context),
        )),
    }
}

/// Sets an environment variable.
pub fn set_env(key: &str, value: &str) -> EnvResult<()> {
    validate_key(key)?;
    if value.contains('\0') {
        return Err(Box::new(
            EnvError::new(
                EnvErrorKind::InvalidEncoding,
                "environment variable value contains NUL",
            )
            .with_key(key)
            .with_context(context_for("set")),
        ));
    }
    let _context = context_for("set");
    env::set_var(key, value);
    Ok(())
}

/// Removes an environment variable.
pub fn remove_env(key: &str) -> EnvResult<()> {
    validate_key(key)?;
    let _context = context_for("remove");
    env::remove_var(key);
    Ok(())
}

/// Returns the application-specific cache directory.
pub fn cache_dir(app: &str) -> EnvResult<PathBuf> {
    validate_app_name(app, "cache_dir")?;
    let base = platform_directory_base(DirectoryKind::Cache)?;
    Ok(base.join(app))
}

/// Returns the application-specific configuration directory.
pub fn config_dir(app: &str) -> EnvResult<PathBuf> {
    validate_app_name(app, "config_dir")?;
    let base = platform_directory_base(DirectoryKind::Config)?;
    Ok(base.join(app))
}

/// Returns the current working directory.
pub fn current_dir() -> EnvResult<PathBuf> {
    env::current_dir().map_err(|error| io_error("current_dir", error))
}

/// Returns the current executable path.
pub fn current_exe() -> EnvResult<PathBuf> {
    env::current_exe().map_err(|error| io_error("current_exe", error))
}

/// Returns the home directory. An unset value is a successful absent result.
pub fn home_dir() -> EnvResult<Option<PathBuf>> {
    #[cfg(windows)]
    const HOME_KEYS: &[&str] = &["USERPROFILE"];
    #[cfg(not(windows))]
    const HOME_KEYS: &[&str] = &["HOME"];

    for key in HOME_KEYS {
        let Some(value) = env::var_os(key) else {
            continue;
        };
        let path = PathBuf::from(value);
        validate_native_path("home_dir", Some(key), &path)?;
        return Ok(Some(path));
    }
    Ok(None)
}

/// Returns the native temporary directory.
pub fn temp_dir() -> EnvResult<PathBuf> {
    let path = env::temp_dir();
    validate_native_path("temp_dir", None, &path)?;
    Ok(path)
}

#[derive(Clone, Copy)]
enum DirectoryKind {
    Cache,
    Config,
}

fn platform_directory_base(kind: DirectoryKind) -> EnvResult<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let home = required_home(match kind {
            DirectoryKind::Cache => "cache_dir",
            DirectoryKind::Config => "config_dir",
        })?;
        Ok(match kind {
            DirectoryKind::Cache => home.join("Library").join("Caches"),
            DirectoryKind::Config => home.join("Library").join("Application Support"),
        })
    }
    #[cfg(windows)]
    {
        let key = match kind {
            DirectoryKind::Cache => "LOCALAPPDATA",
            DirectoryKind::Config => "APPDATA",
        };
        return required_directory_env(key, key);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let (xdg_key, fallback) = match kind {
            DirectoryKind::Cache => ("XDG_CACHE_HOME", ".cache"),
            DirectoryKind::Config => ("XDG_CONFIG_HOME", ".config"),
        };
        if env::var_os(xdg_key).is_some() {
            return required_directory_env(xdg_key, xdg_key);
        }
        return Ok(required_home(xdg_key)?.join(fallback));
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = kind;
        Err(Box::new(EnvError::new(
            EnvErrorKind::UnsupportedPlatform,
            "platform directory provider is unavailable",
        )))
    }
}

fn required_home(operation: &str) -> EnvResult<PathBuf> {
    home_dir()?.ok_or_else(|| {
        Box::new(
            EnvError::new(EnvErrorKind::NotFound, "home directory is not configured")
                .with_context(context_for(operation)),
        )
    })
}

#[cfg(any(windows, all(unix, not(target_os = "macos"))))]
fn required_directory_env(key: &str, operation: &str) -> EnvResult<PathBuf> {
    let value = env::var_os(key).ok_or_else(|| {
        Box::new(
            EnvError::new(
                EnvErrorKind::NotFound,
                "platform directory is not configured",
            )
            .with_key(key)
            .with_context(context_for(operation)),
        )
    })?;
    let path = PathBuf::from(value);
    validate_native_path(operation, Some(key), &path)?;
    Ok(path)
}

fn validate_app_name(app: &str, operation: &str) -> EnvResult<()> {
    if app.is_empty()
        || app.contains('\0')
        || app.chars().any(std::path::is_separator)
        || app.contains(MAIN_SEPARATOR)
    {
        return Err(Box::new(
            EnvError::new(
                EnvErrorKind::IoFailure,
                "application name must be one native path component",
            )
            .with_key(app)
            .with_context(context_for(operation)),
        ));
    }
    Ok(())
}

fn validate_native_path(
    operation: &str,
    key: Option<&str>,
    path: &std::path::Path,
) -> EnvResult<()> {
    if path.as_os_str().is_empty() {
        return Err(Box::new(
            EnvError::new(EnvErrorKind::NotFound, "native path is empty")
                .with_context(context_for(operation)),
        ));
    }
    if path.to_str().is_none() {
        let mut error = EnvError::new(
            EnvErrorKind::InvalidEncoding,
            "native path is not valid UTF-8",
        )
        .with_context(context_for(operation));
        if let Some(key) = key {
            error = error.with_key(key);
        }
        return Err(Box::new(error));
    }
    Ok(())
}

fn io_error(operation: &str, error: std::io::Error) -> Box<EnvError> {
    let kind = match error.kind() {
        std::io::ErrorKind::PermissionDenied => EnvErrorKind::PermissionDenied,
        std::io::ErrorKind::NotFound => EnvErrorKind::NotFound,
        _ => EnvErrorKind::IoFailure,
    };
    Box::new(EnvError::new(kind, error.to_string()).with_context(context_for(operation)))
}

fn validate_key(key: &str) -> EnvResult<()> {
    if key.is_empty() || key.contains('=') || key.contains('\0') {
        return Err(Box::new(
            EnvError::new(
                EnvErrorKind::IoFailure,
                "environment variable key cannot be represented by the native provider",
            )
            .with_key(key)
            .with_context(context_for("validate")),
        ));
    }
    Ok(())
}

/// Builds environment operation context for the named operation.
fn context_for(operation: &str) -> EnvContext {
    EnvContext {
        operation_name: operation.to_string(),
        platform: PlatformInfo::from_current(),
    }
}

#[cfg(test)]
mod tests {
    use super::{cache_dir, config_dir, current_dir, current_exe, home_dir, temp_dir};

    #[test]
    fn native_directories_are_typed_and_app_scoped() {
        for directory in [cache_dir("reml-test"), config_dir("reml-test")] {
            let directory = directory.expect("native directory");
            assert_eq!(
                directory.file_name().and_then(|value| value.to_str()),
                Some("reml-test")
            );
        }
        assert!(current_dir().expect("current dir").is_absolute());
        assert!(current_exe().expect("current exe").is_absolute());
        assert!(temp_dir().expect("temp dir").is_absolute());
        if let Some(home) = home_dir().expect("home query") {
            assert!(home.is_absolute());
        }
    }

    #[test]
    fn app_name_rejects_empty_nul_and_separator_before_lookup() {
        for app in ["", "bad/name", "bad\0name"] {
            assert!(cache_dir(app).is_err(), "cache_dir accepted {app:?}");
            assert!(config_dir(app).is_err(), "config_dir accepted {app:?}");
        }
    }
}
