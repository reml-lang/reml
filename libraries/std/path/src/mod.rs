//! Minimal implementation of `std.path`.
//!
//! Provides `PathBuf`, `Path`, and `PathError` for the Reml path facade,
//! and exposes validation, normalization, and glob operations to the runtime.
//! The main entry points are [`PathBuf`](crate::path::PathBuf) and [`path`](fn@crate::path::path).
//! See [`SecurityPolicy`](crate::path::SecurityPolicy) and [`validate_path`](crate::path::validate_path)
//! for the security policy API.

use std::borrow::Cow;
use std::convert::TryFrom;
use std::error::Error;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::path::{Component, Path as StdPath, PathBuf as StdPathBuf};

use crate::prelude::{
    ensure::{DiagnosticSeverity, GuardDiagnostic, IntoDiagnostic},
    iter::EffectLabels,
};
use crate::text::Str;
use serde_json::{Map, Number, Value};

/// Internal glob expansion and diagnostics.
mod glob;
/// Path validation and security policies.
mod security;
/// Utilities for operating on paths as strings.
mod string_utils;

/// Lists paths that match the glob pattern.
pub use self::glob::glob;
/// Public API for path security validation.
pub use security::{
    is_safe_symlink, sandbox_path, validate_path, PathSecurityError, PathSecurityErrorKind,
    PathSecurityResult, SecurityError, SecurityErrorKind, SecurityPolicy, SecurityResult,
    SecurityViolationReason,
};
/// String-based path utilities.
pub use string_utils::{
    is_absolute_str, join_paths, join_paths_str, normalize_path, normalize_path_str, relative_to,
};

/// Result type for path operations.
///
/// # Examples
///
/// ```
/// use reml_runtime::path::{path, PathResult, PathBuf};
/// use reml_runtime::text::Str;
///
/// let result: PathResult<PathBuf> = path(Str::from("tmp"));
/// assert!(result.is_ok());
/// ```
pub type PathResult<T> = Result<T, PathError>;

/// Owned path type for the `std.path` facade.
///
/// Use [`path()`] or `TryFrom<&str>` to create a validated `PathBuf`.
/// Use [`PathBuf::from_std`] only with trusted values because it skips validation.
///
/// # Examples
///
/// ```
/// use reml_runtime::path::{path, PathBuf};
/// use reml_runtime::text::Str;
///
/// let path = path(Str::from("tmp/log")).expect("valid path");
/// let normalized = path.normalize();
/// assert_eq!(normalized.components_as_strings(), vec!["tmp", "log"]);
/// ```
///
/// # Notes
///
/// - The `PathBuf` owns its contents.
/// - Returned references borrow from `self`.
/// - `PathBuf` holds no mutable references and can safely be shared between threads.
///
/// `from_std` can retain an invalid path because it skips input validation.
#[derive(Clone, Debug, Default)]
pub struct PathBuf {
    /// Standard library `PathBuf` value.
    inner: StdPathBuf,
}

impl PartialEq for PathBuf {
    fn eq(&self, other: &Self) -> bool {
        self.inner.as_os_str() == other.inner.as_os_str()
    }
}

impl Eq for PathBuf {}

impl Hash for PathBuf {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.inner.as_os_str().hash(state);
    }
}

/// Borrowed path type returned by the `std.path` facade.
///
/// Borrows a `PathBuf` for lightweight path operations.
///
/// # Examples
///
/// ```
/// use reml_runtime::path::PathBuf;
///
/// let buf = PathBuf::try_from("tmp").expect("valid path");
/// let path = buf.as_path();
/// assert_eq!(path.to_string_lossy(), "tmp");
/// ```
///
/// # Notes
///
/// - `Path` holds a reference to the path data.
/// - The reference borrows from the original `PathBuf`.
/// - Access through shared references is thread-safe.
#[derive(Copy, Clone, Debug)]
pub struct Path<'a> {
    /// Reference to the standard library `Path`.
    inner: &'a StdPath,
}

/// Path validation error.
///
/// Error type returned by path APIs. It also produces diagnostics.
///
/// # Examples
///
/// ```
/// use reml_runtime::path::{PathError, PathErrorKind};
///
/// let error = PathError::new(PathErrorKind::Empty, "path must not be empty");
/// assert_eq!(error.kind(), PathErrorKind::Empty);
/// ```
///
/// # Notes
///
/// - The caller owns the error.
/// - The error owns its additional information.
/// - `PathError` can safely be shared between threads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathError {
    /// Error kind.
    kind: PathErrorKind,
    /// Associated message.
    message: String,
    /// Input text, when available.
    invalid_input: Option<String>,
    /// Context in which the error originated.
    origin: Box<PathErrorOrigin>,
    /// Related effect labels.
    effects: Option<Box<EffectLabels>>,
}

/// Path error kind.
///
/// # Examples
///
/// ```
/// use reml_runtime::path::PathErrorKind;
///
/// let kind = PathErrorKind::InvalidPattern;
/// let _ = kind;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathErrorKind {
    /// Empty input string.
    Empty,
    /// Input contains a NUL byte.
    NullByte,
    /// Input is invalid UTF-8.
    InvalidEncoding,
    /// The execution environment is unsupported.
    UnsupportedPlatform,
    /// The glob pattern is invalid.
    InvalidPattern,
    /// An I/O error occurred.
    Io,
}

/// Internal classification of a path error's origin.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PathErrorOrigin {
    /// General path error.
    Generic,
    /// Error from glob processing.
    Glob(GlobContext),
}

/// Additional context for a glob error.
#[derive(Debug, Clone, PartialEq, Eq)]
struct GlobContext {
    /// Glob pattern.
    pattern: Option<String>,
    /// Path that caused the error.
    offending_path: Option<String>,
}

impl GlobContext {
    /// Creates context initialized with the glob pattern.
    fn new(pattern: impl Into<String>) -> Self {
        Self {
            pattern: Some(pattern.into()),
            offending_path: None,
        }
    }
}

/// Path syntax for operations on strings.
///
/// # Examples
///
/// ```
/// use reml_runtime::path::PathStyle;
///
/// let style = PathStyle::Posix;
/// let _ = style;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathStyle {
    /// Native path syntax of the execution environment.
    Native,
    /// POSIX path syntax.
    Posix,
    /// Windows path syntax.
    Windows,
}

/// Diagnostic code for an invalid glob pattern.
const PATH_GLOB_INVALID_PATTERN_CODE: &str = "path.glob.invalid_pattern";
/// Diagnostic code for a glob I/O error.
const PATH_GLOB_IO_ERROR_CODE: &str = "path.glob.io_error";
/// Diagnostic code for invalid glob input.
const PATH_GLOB_INVALID_INPUT_CODE: &str = "path.glob.invalid_input";
/// Diagnostic code for glob on an unsupported platform.
const PATH_GLOB_UNSUPPORTED_PLATFORM_CODE: &str = "path.glob.unsupported_platform";
/// General diagnostic code for path operations.
const PATH_GENERIC_ERROR_CODE: &str = "path.error";

impl PathBuf {
    /// Creates an empty `PathBuf`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::PathBuf;
    ///
    /// let path = PathBuf::new().join("tmp").expect("join succeeds");
    /// assert_eq!(path.to_string_lossy(), "tmp");
    /// ```
    pub fn new() -> Self {
        Self {
            inner: StdPathBuf::new(),
        }
    }

    /// Converts a standard library `PathBuf` to the runtime path facade's `PathBuf`.
    ///
    /// Use only with trusted input because no validation is performed.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::PathBuf;
    /// use std::path::PathBuf as StdPathBuf;
    ///
    /// let std_path = StdPathBuf::from("tmp");
    /// let path = PathBuf::from_std(std_path);
    /// assert_eq!(path.to_string_lossy(), "tmp");
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned `PathBuf` owns the value.
    /// - Returned references borrow from `self`.
    /// - Access through shared references is thread-safe.
    pub fn from_std(inner: StdPathBuf) -> Self {
        Self { inner }
    }

    /// Takes the owned standard library `PathBuf`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::PathBuf;
    ///
    /// let path = PathBuf::try_from("tmp").expect("valid path");
    /// let std_path = path.into_std();
    /// assert_eq!(std_path.to_string_lossy(), "tmp");
    /// ```
    ///
    /// # Notes
    ///
    /// - Ownership transfers to the caller.
    /// - The returned value is independent of the original `self`.
    /// - Access through shared references is thread-safe.
    pub fn into_std(self) -> StdPathBuf {
        self.inner
    }

    /// Gets a borrowed path.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::PathBuf;
    ///
    /// let path = PathBuf::try_from("tmp").expect("valid path");
    /// let view = path.as_path();
    /// assert_eq!(view.to_string_lossy(), "tmp");
    /// ```
    ///
    /// # Notes
    ///
    /// - The `Path` borrows from `self`.
    /// - The path view remains valid for the lifetime of the borrow.
    /// - Access through shared references is thread-safe.
    pub fn as_path(&self) -> Path<'_> {
        Path { inner: &self.inner }
    }

    /// Borrows the standard library `Path`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::PathBuf;
    ///
    /// let path = PathBuf::try_from("tmp").expect("valid path");
    /// let std_path = path.as_std_path();
    /// assert_eq!(std_path.to_string_lossy(), "tmp");
    /// ```
    ///
    /// # Notes
    ///
    /// - The reference borrows from `self`.
    /// - Access through shared references is thread-safe.
    pub fn as_std_path(&self) -> &StdPath {
        &self.inner
    }

    /// Returns a normalized `PathBuf`.
    ///
    /// Resolves `.` and `..` and normalizes an empty path to `.`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::PathBuf;
    ///
    /// let path = PathBuf::try_from("a/../b/.").expect("valid path");
    /// let normalized = path.normalize();
    /// assert_eq!(normalized.to_string_lossy(), "b");
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a newly owned `PathBuf`.
    /// - The result is independent of `self`.
    /// - Access through shared references is thread-safe.
    pub fn normalize(&self) -> PathBuf {
        PathBuf {
            inner: normalize_components(&self.inner),
        }
    }

    /// Checks whether the path is absolute.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::PathBuf;
    ///
    /// let path = PathBuf::try_from("tmp").expect("valid path");
    /// assert!(!path.is_absolute());
    /// ```
    pub fn is_absolute(&self) -> bool {
        self.inner.is_absolute()
    }

    /// Appends a segment and returns a new `PathBuf`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::PathBuf;
    ///
    /// let base = PathBuf::try_from("tmp").expect("valid path");
    /// let joined = base.join("log").expect("valid segment");
    /// assert_eq!(joined.components_as_strings(), vec!["tmp", "log"]);
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` if the segment is empty or contains a NUL byte.
    ///
    /// # Notes
    ///
    /// - Returns a newly owned `PathBuf`.
    /// - The result is independent of `self`.
    /// - Access through shared references is thread-safe.
    pub fn join(&self, segment: impl AsRef<str>) -> PathResult<PathBuf> {
        let segment_ref = segment.as_ref();
        validate_input(segment_ref)?;
        let mut joined = self.inner.clone();
        if !segment_ref.is_empty() {
            joined.push(segment_ref);
        }
        Ok(PathBuf {
            inner: normalize_components(&joined),
        })
    }

    /// Returns the parent directory.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::PathBuf;
    ///
    /// let path = PathBuf::try_from("tmp/log").expect("valid path");
    /// let parent = path.parent().expect("has parent");
    /// assert_eq!(parent.to_string_lossy(), "tmp");
    /// ```
    pub fn parent(&self) -> Option<PathBuf> {
        self.inner.parent().map(|parent| PathBuf {
            inner: parent.to_path_buf(),
        })
    }

    /// Converts the path to text, replacing invalid UTF-8 when necessary.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::PathBuf;
    ///
    /// let path = PathBuf::try_from("tmp").expect("valid path");
    /// let text = path.to_string_lossy();
    /// assert_eq!(text, "tmp");
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value may borrow from `self`.
    /// - The lifetime of the `Cow<'_, str>` is tied to the borrow of `self`.
    /// - Access through shared references is thread-safe.
    pub fn to_string_lossy(&self) -> Cow<'_, str> {
        self.inner.to_string_lossy()
    }

    /// Returns the path components as UTF-8 strings.
    ///
    /// Represents `.` and `..` with their literal strings.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::PathBuf;
    ///
    /// let path = PathBuf::try_from("a/../b").expect("valid path");
    /// let components = path.components_as_strings();
    /// assert_eq!(components, vec!["a", "..", "b"]);
    /// ```
    pub fn components_as_strings(&self) -> Vec<String> {
        self.inner
            .components()
            .map(|component| match component {
                Component::CurDir => ".".to_string(),
                Component::ParentDir => "..".to_string(),
                _ => component.as_os_str().to_string_lossy().into_owned(),
            })
            .collect()
    }
}

impl<'a> Path<'a> {
    /// Borrows the standard library `Path`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::PathBuf;
    ///
    /// let buf = PathBuf::try_from("tmp").expect("valid path");
    /// let path = buf.as_path();
    /// let std_path = path.as_std();
    /// assert_eq!(std_path.to_string_lossy(), "tmp");
    /// ```
    ///
    /// # Notes
    ///
    /// - The reference's lifetime is tied to `self`.
    /// - Access through shared references is thread-safe.
    pub fn as_std(&self) -> &'a StdPath {
        self.inner
    }

    /// Checks whether the path is absolute.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::PathBuf;
    ///
    /// let buf = PathBuf::try_from("tmp").expect("valid path");
    /// let path = buf.as_path();
    /// assert!(!path.is_absolute());
    /// ```
    pub fn is_absolute(&self) -> bool {
        self.inner.is_absolute()
    }

    /// Returns a string representation of the path.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::PathBuf;
    ///
    /// let buf = PathBuf::try_from("tmp").expect("valid path");
    /// let path = buf.as_path();
    /// assert_eq!(path.to_string_lossy(), "tmp");
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value may borrow the underlying path.
    /// - The lifetime of the `Cow<'_, str>` is tied to the underlying path.
    /// - Access through shared references is thread-safe.
    pub fn to_string_lossy(&self) -> Cow<'a, str> {
        self.inner.to_string_lossy()
    }
}

impl PathError {
    /// Builds a `PathError` from a kind and message.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::{PathError, PathErrorKind};
    ///
    /// let error = PathError::new(PathErrorKind::Empty, "path must not be empty");
    /// assert_eq!(error.kind(), PathErrorKind::Empty);
    /// ```
    pub fn new(kind: PathErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            invalid_input: None,
            origin: Box::new(PathErrorOrigin::Generic),
            effects: None,
        }
    }

    /// Attaches the invalid input string.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::{PathError, PathErrorKind};
    ///
    /// let error = PathError::new(PathErrorKind::NullByte, "contains null");
    /// let error = error.with_input("a\0b");
    /// assert_eq!(error.kind(), PathErrorKind::NullByte);
    /// ```
    pub fn with_input(mut self, input: impl Into<String>) -> Self {
        self.invalid_input = Some(input.into());
        self
    }

    /// Returns the error kind.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::{PathError, PathErrorKind};
    ///
    /// let error = PathError::new(PathErrorKind::InvalidPattern, "bad pattern");
    /// assert_eq!(error.kind(), PathErrorKind::InvalidPattern);
    /// ```
    pub fn kind(&self) -> PathErrorKind {
        self.kind
    }

    /// Attaches the glob pattern to the error.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::{PathError, PathErrorKind};
    ///
    /// let error = PathError::new(PathErrorKind::InvalidPattern, "bad pattern")
    ///     .with_glob_pattern("[");
    /// let _ = error;
    /// ```
    pub fn with_glob_pattern(mut self, pattern: impl Into<String>) -> Self {
        let ctx = match self.origin.as_mut() {
            PathErrorOrigin::Glob(existing) => {
                existing.pattern = Some(pattern.into());
                return self;
            }
            _ => GlobContext::new(pattern.into()),
        };
        self.origin = Box::new(PathErrorOrigin::Glob(ctx));
        self
    }

    /// Attaches the path that caused the glob error.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::{PathError, PathErrorKind};
    ///
    /// let error = PathError::new(PathErrorKind::Io, "io error")
    ///     .with_glob_offending_path("tmp/secret");
    /// let _ = error;
    /// ```
    pub fn with_glob_offending_path(mut self, path: impl Into<String>) -> Self {
        match self.origin.as_mut() {
            PathErrorOrigin::Glob(ctx) => {
                ctx.offending_path = Some(path.into());
            }
            _ => {
                let mut ctx = GlobContext::new(String::new());
                ctx.offending_path = Some(path.into());
                self.origin = Box::new(PathErrorOrigin::Glob(ctx));
            }
        }
        self
    }

    /// Attaches the related effect labels.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::{PathError, PathErrorKind};
    /// use reml_runtime::prelude::iter::EffectLabels;
    ///
    /// # fn empty_effect_labels() -> EffectLabels {
    /// #     EffectLabels {
    /// #         mem: false,
    /// #         mutating: false,
    /// #         debug: false,
    /// #         async_pending: false,
    /// #         audit: false,
    /// #         cell: false,
    /// #         rc: false,
    /// #         unicode: false,
    /// #         io: false,
    /// #         io_blocking: false,
    /// #         io_async: false,
    /// #         security: false,
    /// #         transfer: false,
    /// #         fs_sync: false,
    /// #         mem_bytes: 0,
    /// #         predicate_calls: 0,
    /// #         rc_ops: 0,
    /// #         time: false,
    /// #         time_calls: 0,
    /// #         io_blocking_calls: 0,
    /// #         io_async_calls: 0,
    /// #         fs_sync_calls: 0,
    /// #         security_events: 0,
    /// #     }
    /// # }
    /// let error = PathError::new(PathErrorKind::Io, "io error")
    ///     .with_effects(empty_effect_labels());
    /// let _ = error;
    /// ```
    pub fn with_effects(mut self, effects: EffectLabels) -> Self {
        self.effects = Some(Box::new(effects));
        self
    }
}

impl IntoDiagnostic for PathError {
    fn into_diagnostic(self) -> GuardDiagnostic {
        let PathError {
            kind,
            message,
            invalid_input,
            origin,
            effects,
        } = self;
        match *origin {
            PathErrorOrigin::Glob(context) => {
                glob_diagnostic(kind, message, invalid_input, context, effects.map(|v| *v))
            }
            PathErrorOrigin::Generic => generic_path_diagnostic(kind, message),
        }
    }
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.message)?;
        if let Some(ref input) = self.invalid_input {
            write!(f, " ({input})")?;
        }
        Ok(())
    }
}

impl Error for PathError {}

impl<'a> TryFrom<Str<'a>> for PathBuf {
    type Error = PathError;

    fn try_from(value: Str<'a>) -> Result<Self, Self::Error> {
        PathBuf::try_from(value.as_str())
    }
}

impl TryFrom<&str> for PathBuf {
    type Error = PathError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        validate_input(value)?;
        Ok(PathBuf {
            inner: StdPathBuf::from(value),
        })
    }
}

impl From<PathBuf> for StdPathBuf {
    fn from(value: PathBuf) -> Self {
        value.into_std()
    }
}

/// Entry point for `path(str)`.
///
/// # Examples
///
/// ```
/// use reml_runtime::path::{path, PathBuf};
/// use reml_runtime::text::Str;
///
/// let path: PathBuf = path(Str::from("tmp")).expect("valid path");
/// assert_eq!(path.to_string_lossy(), "tmp");
/// ```
///
/// # Errors
///
/// Returns `Err` if the input is empty or contains a NUL byte.
///
/// # Notes
///
/// - Ownership of the result transfers to the caller.
/// - The result owns its path data independently of the input.
/// - `PathBuf` can safely be shared between threads.
pub fn path(text: Str<'_>) -> PathResult<PathBuf> {
    PathBuf::try_from(text)
}

/// Implements `join(base, segment)`.
///
/// # Examples
///
/// ```
/// use reml_runtime::path::{join, PathBuf};
///
/// let base = PathBuf::try_from("tmp").expect("valid path");
/// let joined = join(&base, "log").expect("valid segment");
/// assert_eq!(joined.components_as_strings(), vec!["tmp", "log"]);
/// ```
///
/// # Errors
///
/// Returns `Err` if the segment is empty or contains a NUL byte.
///
/// # Notes
///
/// - Ownership of the result transfers to the caller.
/// - The result is independent of `base`.
/// - Access through shared references is thread-safe.
pub fn join(base: &PathBuf, segment: impl AsRef<str>) -> PathResult<PathBuf> {
    base.join(segment)
}

/// Implements `normalize(path)`.
///
/// # Examples
///
/// ```
/// use reml_runtime::path::{normalize, PathBuf};
///
/// let path = PathBuf::try_from("a/../b/.").expect("valid path");
/// let normalized = normalize(&path);
/// assert_eq!(normalized.to_string_lossy(), "b");
/// ```
///
/// # Notes
///
/// - Ownership of the result transfers to the caller.
/// - The result is independent of `path`.
/// - Access through shared references is thread-safe.
pub fn normalize(path: &PathBuf) -> PathBuf {
    path.normalize()
}

/// Implements `parent(path)`.
///
/// # Examples
///
/// ```
/// use reml_runtime::path::{parent, PathBuf};
///
/// let path = PathBuf::try_from("tmp/log").expect("valid path");
/// let parent = parent(&path).expect("has parent");
/// assert_eq!(parent.to_string_lossy(), "tmp");
/// ```
pub fn parent(path: &PathBuf) -> Option<PathBuf> {
    path.parent()
}

/// Implements `is_absolute(path)`.
///
/// # Examples
///
/// ```
/// use reml_runtime::path::{is_absolute, PathBuf};
///
/// let path = PathBuf::try_from("tmp").expect("valid path");
/// assert!(!is_absolute(&path));
/// ```
pub fn is_absolute(path: &PathBuf) -> bool {
    path.is_absolute()
}

/// Implements `components(path)`.
///
/// # Examples
///
/// ```
/// use reml_runtime::path::{components, PathBuf};
///
/// let path = PathBuf::try_from("a/../b").expect("valid path");
/// let components = components(&path);
/// assert_eq!(components, vec!["a", "..", "b"]);
/// ```
pub fn components(path: &PathBuf) -> Vec<String> {
    path.components_as_strings()
}

/// Validates path input.
pub(super) fn validate_input(value: &str) -> PathResult<()> {
    if value.is_empty() {
        return Err(PathError::new(
            PathErrorKind::Empty,
            "path must not be empty",
        ));
    }
    if value.as_bytes().contains(&0) {
        return Err(
            PathError::new(PathErrorKind::NullByte, "path contains null byte").with_input(value),
        );
    }
    Ok(())
}

/// Normalizes the path while resolving `.` and `..`.
pub(super) fn normalize_components(path: &StdPath) -> StdPathBuf {
    let mut normalized = StdPathBuf::new();
    let is_absolute = path.is_absolute();
    for component in path.components() {
        match component {
            Component::CurDir => continue,
            Component::ParentDir => {
                if !normalized.pop() && !is_absolute {
                    normalized.push(component.as_os_str());
                }
            }
            _ => normalized.push(component.as_os_str()),
        }
    }

    if normalized.as_os_str().is_empty() {
        if is_absolute {
            normalized.push(std::path::MAIN_SEPARATOR.to_string());
        } else {
            normalized.push(".");
        }
    }

    normalized
}

/// Builds a `GuardDiagnostic` for a glob error.
fn glob_diagnostic(
    kind: PathErrorKind,
    message: String,
    invalid_input: Option<String>,
    context: GlobContext,
    effects: Option<EffectLabels>,
) -> GuardDiagnostic {
    let mut glob_map = Map::new();
    if let Some(pattern) = context.pattern {
        glob_map.insert("pattern".into(), Value::String(pattern));
    }
    if let Some(offending) = context.offending_path {
        glob_map.insert("offending_path".into(), Value::String(offending));
    }
    if let Some(input) = invalid_input {
        glob_map.insert("input".into(), Value::String(input));
    }

    let mut extensions = Map::new();
    if !glob_map.is_empty() {
        let mut io_extensions = Map::new();
        io_extensions.insert("glob".into(), Value::Object(glob_map.clone()));
        extensions.insert("io".into(), Value::Object(io_extensions));
    }

    let mut effects_for_audit = None;
    if let Some(labels) = effects {
        let encoded = encode_effect_labels(labels);
        effects_for_audit = Some(encoded.clone());
        extensions.insert("effects".into(), Value::Object(encoded));
    }
    extensions.insert("message".into(), Value::String(message.clone()));

    let mut audit_metadata = Map::new();
    for (key, value) in glob_map {
        audit_metadata.insert(format!("io.glob.{key}"), value);
    }
    if let Some(effects_map) = effects_for_audit {
        for (key, value) in effects_map {
            audit_metadata.insert(format!("io.effects.{key}"), value);
        }
    }

    GuardDiagnostic {
        code: glob_diagnostic_code(kind),
        domain: "runtime",
        severity: DiagnosticSeverity::Error,
        message: format!("std.path glob failed: {message}"),
        notes: Vec::new(),
        extensions,
        audit_metadata,
    }
}

/// Builds a general `std.path` `GuardDiagnostic`.
fn generic_path_diagnostic(kind: PathErrorKind, message: String) -> GuardDiagnostic {
    let formatted = format!("std.path {:?} error: {}", kind, message);
    let mut extensions = Map::new();
    extensions.insert("message".into(), Value::String(message));
    GuardDiagnostic {
        code: PATH_GENERIC_ERROR_CODE,
        domain: "runtime",
        severity: DiagnosticSeverity::Error,
        message: formatted,
        notes: Vec::new(),
        extensions,
        audit_metadata: Map::new(),
    }
}

/// Selects the glob diagnostic code for the error kind.
fn glob_diagnostic_code(kind: PathErrorKind) -> &'static str {
    match kind {
        PathErrorKind::InvalidPattern => PATH_GLOB_INVALID_PATTERN_CODE,
        PathErrorKind::UnsupportedPlatform => PATH_GLOB_UNSUPPORTED_PLATFORM_CODE,
        PathErrorKind::Io => PATH_GLOB_IO_ERROR_CODE,
        PathErrorKind::Empty | PathErrorKind::NullByte | PathErrorKind::InvalidEncoding => {
            PATH_GLOB_INVALID_INPUT_CODE
        }
    }
}

/// Converts `EffectLabels` to JSON for diagnostic extensions.
///
/// # Examples
///
/// ```ignore
/// use reml_runtime::prelude::iter::EffectLabels;
///
/// # fn empty_effect_labels() -> EffectLabels {
/// #     EffectLabels {
/// #         mem: false,
/// #         mutating: false,
/// #         debug: false,
/// #         async_pending: false,
/// #         audit: false,
/// #         cell: false,
/// #         rc: false,
/// #         unicode: false,
/// #         io: false,
/// #         io_blocking: false,
/// #         io_async: false,
/// #         security: false,
/// #         transfer: false,
/// #         fs_sync: false,
/// #         mem_bytes: 0,
/// #         predicate_calls: 0,
/// #         rc_ops: 0,
/// #         time: false,
/// #         time_calls: 0,
/// #         io_blocking_calls: 0,
/// #         io_async_calls: 0,
/// #         fs_sync_calls: 0,
/// #         security_events: 0,
/// #     }
/// # }
/// let labels = empty_effect_labels();
/// let encoded = serde_json::to_value(labels).unwrap();
/// assert!(encoded.get("mem").is_some());
/// ```
///
/// # Notes
///
/// - The caller owns the returned `Map`.
/// - The result is independent of the input lifetime.
/// - Access through shared references is thread-safe.
pub(crate) fn encode_effect_labels(labels: EffectLabels) -> Map<String, Value> {
    let mut effects = Map::new();
    effects.insert("mem".into(), Value::Bool(labels.mem));
    effects.insert("mutating".into(), Value::Bool(labels.mutating));
    effects.insert("debug".into(), Value::Bool(labels.debug));
    effects.insert("async_pending".into(), Value::Bool(labels.async_pending));
    effects.insert("audit".into(), Value::Bool(labels.audit));
    effects.insert("cell".into(), Value::Bool(labels.cell));
    effects.insert("rc".into(), Value::Bool(labels.rc));
    effects.insert("unicode".into(), Value::Bool(labels.unicode));
    effects.insert("io".into(), Value::Bool(labels.io));
    effects.insert("io_blocking".into(), Value::Bool(labels.io_blocking));
    effects.insert("io_async".into(), Value::Bool(labels.io_async));
    effects.insert("security".into(), Value::Bool(labels.security));
    effects.insert("transfer".into(), Value::Bool(labels.transfer));
    effects.insert("fs_sync".into(), Value::Bool(labels.fs_sync));
    effects.insert(
        "mem_bytes".into(),
        Value::Number(Number::from(labels.mem_bytes as u64)),
    );
    effects.insert(
        "predicate_calls".into(),
        Value::Number(Number::from(labels.predicate_calls as u64)),
    );
    effects.insert(
        "rc_ops".into(),
        Value::Number(Number::from(labels.rc_ops as u64)),
    );
    effects.insert("time".into(), Value::Bool(labels.time));
    effects.insert(
        "time_calls".into(),
        Value::Number(Number::from(labels.time_calls as u64)),
    );
    effects.insert(
        "io_blocking_calls".into(),
        Value::Number(Number::from(labels.io_blocking_calls as u64)),
    );
    effects.insert(
        "io_async_calls".into(),
        Value::Number(Number::from(labels.io_async_calls as u64)),
    );
    effects.insert(
        "fs_sync_calls".into(),
        Value::Number(Number::from(labels.fs_sync_calls as u64)),
    );
    effects.insert(
        "security_events".into(),
        Value::Number(Number::from(labels.security_events as u64)),
    );
    effects
}

#[cfg(all(test, feature = "path"))]
mod tests {
    use super::{glob, validate_path, PathBuf, SecurityPolicy};
    use crate::prelude::ensure::{GuardDiagnostic, IntoDiagnostic};
    use crate::text::Str;
    use serde_json::Value;
    use std::path::PathBuf as StdPathBuf;

    fn boolean_extension(diag: &GuardDiagnostic, key: &str) -> Option<bool> {
        diag.extensions
            .get("effects")
            .and_then(Value::as_object)
            .and_then(|effects| effects.get(key))
            .and_then(Value::as_bool)
    }

    #[test]
    fn glob_invalid_pattern_records_io_effects() {
        let error = glob(Str::from("[")).expect_err("invalid pattern should produce a PathError");
        let diagnostic = error.into_diagnostic();
        assert_eq!(
            boolean_extension(&diagnostic, "io"),
            Some(true),
            "glob errors must mark io effect"
        );
        assert_eq!(
            boolean_extension(&diagnostic, "io_blocking"),
            Some(true),
            "glob errors must mark io_blocking effect"
        );
    }

    #[test]
    fn validate_path_violation_marks_security_effect() {
        let path = PathBuf::from_std(StdPathBuf::from("../etc/passwd"));
        let policy = SecurityPolicy::new();
        let error = validate_path(&path, &policy)
            .expect_err("relative path should violate the default policy");
        let diagnostic = error.into_diagnostic();
        assert_eq!(
            boolean_extension(&diagnostic, "security"),
            Some(true),
            "security policy diagnostics must set the security effect flag"
        );
    }
}
