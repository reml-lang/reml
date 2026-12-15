//! Path validation and sandbox constraints.
//!
//! Applies the path facade's policy for relative paths, allowed roots, and symbolic links,
//! returning [`PathSecurityError`] when a constraint is violated.
//! Entry points are [`validate_path()`], [`sandbox_path()`], and [`is_safe_symlink()`].

use std::error::Error;
use std::fmt;
use std::path::{Component, Path as StdPath, PathBuf as StdPathBuf};

use serde_json::{Map, Value};

use crate::io::FsAdapter;
use crate::prelude::{
    ensure::{DiagnosticSeverity, GuardDiagnostic, IntoDiagnostic},
    iter::{EffectLabels, EffectSet},
};

use super::{encode_effect_labels, normalize_components, PathBuf};

#[path = "../../../../runtime/hosts/io/src/symlink.rs"]
mod symlink;

/// Capability ID required to validate a path against the security policy.
const CAPABILITY_SECURITY_POLICY: &str = "security.fs.policy";
/// Capability ID required to inspect symbolic links.
const CAPABILITY_SYMLINK_QUERY: &str = "fs.symlink.query";

/// Result type for path security validation.
///
/// `PathSecurityError` includes the reason, affected path, and policy information.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::path::{PathBuf, PathSecurityResult, SecurityPolicy, validate_path};
///
/// let policy = SecurityPolicy::new().allow_relative(true);
/// let path = PathBuf::from_std(std::path::PathBuf::from("spec"));
/// let result: PathSecurityResult<_> = validate_path(&path, &policy);
/// let _ = result;
/// ```
pub type PathSecurityResult<T> = Result<T, PathSecurityError>;

/// Specification alias for `PathSecurityError`.
///
/// Associates the specification's `SecurityError` name with the runtime type.
pub type SecurityError = PathSecurityError;

/// Specification alias for `PathSecurityErrorKind`.
pub type SecurityErrorKind = PathSecurityErrorKind;

/// Specification alias for `PathSecurityResult`.
pub type SecurityResult<T> = PathSecurityResult<T>;

/// Security policy for path validation.
///
/// Groups requirements for allowed roots, relative paths,
/// and symbolic links.
///
/// # Examples
///
/// ```
/// use reml_runtime::path::{PathBuf, SecurityPolicy};
///
/// let root = PathBuf::from_std(std::env::temp_dir());
/// let policy = SecurityPolicy::new()
///     .with_name("workspace")
///     .add_allowed_root(root)
///     .allow_relative(true)
///     .allow_symlinks(false);
/// let _ = policy;
/// ```
#[derive(Debug, Clone, Default)]
pub struct SecurityPolicy {
    /// Allowed roots.
    allowed_roots: Vec<PathBuf>,
    /// Whether relative paths are allowed.
    allow_relative: bool,
    /// Whether symbolic links are allowed.
    allow_symlinks: bool,
    /// Policy display name.
    name: Option<String>,
    /// Policy digest.
    digest: Option<String>,
}

impl SecurityPolicy {
    /// Creates a new policy.
    ///
    /// Relative paths and symbolic links are denied by default.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::SecurityPolicy;
    ///
    /// let policy = SecurityPolicy::new();
    /// let _ = policy;
    /// ```
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the policy name.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::SecurityPolicy;
    ///
    /// let policy = SecurityPolicy::new().with_name("workspace");
    /// assert_eq!(policy.policy_name(), Some("workspace"));
    /// ```
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Sets the policy digest.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::SecurityPolicy;
    ///
    /// let policy = SecurityPolicy::new().with_digest("sha256:deadbeef");
    /// assert_eq!(policy.policy_digest(), Some("sha256:deadbeef"));
    /// ```
    pub fn with_digest(mut self, digest: impl Into<String>) -> Self {
        self.digest = Some(digest.into());
        self
    }

    /// Adds an allowed root.
    ///
    /// Stores the root as supplied. It is validated and normalized when an operation uses the policy.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::{PathBuf, SecurityPolicy};
    ///
    /// let root = PathBuf::from_std(std::env::temp_dir());
    /// let policy = SecurityPolicy::new().add_allowed_root(root);
    /// assert_eq!(policy.allowed_roots().len(), 1);
    /// ```
    pub fn add_allowed_root(mut self, root: PathBuf) -> Self {
        self.allowed_roots.push(root);
        self
    }

    /// Sets whether relative paths are allowed.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::SecurityPolicy;
    ///
    /// let policy = SecurityPolicy::new().allow_relative(true);
    /// assert!(policy.allows_relative());
    /// ```
    pub fn allow_relative(mut self, allow: bool) -> Self {
        self.allow_relative = allow;
        self
    }

    /// Sets whether symbolic links are allowed.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::SecurityPolicy;
    ///
    /// let policy = SecurityPolicy::new().allow_symlinks(true);
    /// assert!(policy.allows_symlinks());
    /// ```
    pub fn allow_symlinks(mut self, allow: bool) -> Self {
        self.allow_symlinks = allow;
        self
    }

    /// Returns the allowed roots.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::{PathBuf, SecurityPolicy};
    ///
    /// let root = PathBuf::from_std(std::env::temp_dir());
    /// let policy = SecurityPolicy::new().add_allowed_root(root);
    /// assert_eq!(policy.allowed_roots().len(), 1);
    /// ```
    pub fn allowed_roots(&self) -> &[PathBuf] {
        &self.allowed_roots
    }

    /// Returns whether relative paths are allowed.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::SecurityPolicy;
    ///
    /// let policy = SecurityPolicy::new().allow_relative(false);
    /// assert!(!policy.allows_relative());
    /// ```
    pub fn allows_relative(&self) -> bool {
        self.allow_relative
    }

    /// Returns whether symbolic links are allowed.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::SecurityPolicy;
    ///
    /// let policy = SecurityPolicy::new().allow_symlinks(false);
    /// assert!(!policy.allows_symlinks());
    /// ```
    pub fn allows_symlinks(&self) -> bool {
        self.allow_symlinks
    }

    /// Returns the policy name.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::SecurityPolicy;
    ///
    /// let policy = SecurityPolicy::new().with_name("sandbox");
    /// assert_eq!(policy.policy_name(), Some("sandbox"));
    /// ```
    pub fn policy_name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Returns the policy digest.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::path::SecurityPolicy;
    ///
    /// let policy = SecurityPolicy::new().with_digest("sha256:abc");
    /// assert_eq!(policy.policy_digest(), Some("sha256:abc"));
    /// ```
    pub fn policy_digest(&self) -> Option<&str> {
        self.digest.as_deref()
    }
}

/// Security error during path validation.
///
/// Holds the violation reason, affected path, and metadata for the applied policy.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::path::{PathBuf, SecurityPolicy, validate_path};
///
/// let policy = SecurityPolicy::new().allow_relative(false);
/// let path = PathBuf::from_std(std::path::PathBuf::from("relative"));
/// let err = validate_path(&path, &policy).unwrap_err();
/// let _ = err;
/// ```
#[derive(Debug, Clone)]
pub struct PathSecurityError {
    /// Error kind.
    kind: PathSecurityErrorKind,
    /// Reason for the security violation.
    reason: SecurityViolationReason,
    /// User-facing explanation.
    message: Box<str>,
    /// Path that caused the error.
    offending_path: Option<Box<PathBuf>>,
    /// Normalized path evaluated against the policy.
    normalized_path: Option<Box<PathBuf>>,
    /// Base root of the sandbox.
    sandbox_root: Option<Box<PathBuf>>,
    /// Name of the applied policy.
    policy_name: Option<Box<str>>,
    /// Digest of the applied policy.
    policy_digest: Option<Box<str>>,
    /// Associated capability ID.
    capability: Option<&'static str>,
    /// Security effect labels.
    effects: Box<EffectLabels>,
}

/// Path security error kind.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::path::{PathBuf, PathSecurityErrorKind, SecurityPolicy, validate_path};
///
/// let policy = SecurityPolicy::new().allow_relative(false);
/// let path = PathBuf::from_std(std::path::PathBuf::from("relative"));
/// let err = validate_path(&path, &policy).unwrap_err();
/// assert_eq!(err.kind(), PathSecurityErrorKind::InvalidInput);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathSecurityErrorKind {
    /// An invalid path or value was provided.
    InvalidInput,
    /// The path violated the sandbox constraint.
    SandboxViolation,
    /// Symbolic link inspection failed.
    SymlinkViolation,
    /// A required capability was denied.
    CapabilityDenied,
    /// An I/O error occurred.
    Io,
}

/// Tag identifying the reason for a security violation.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::path::{SecurityViolationReason, PathSecurityErrorKind};
///
/// let _ = (SecurityViolationReason::TraversalDetected, PathSecurityErrorKind::SandboxViolation);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecurityViolationReason {
    /// An allowed root is empty or relative.
    InvalidAllowedRoot,
    /// The sandbox root is empty or relative.
    InvalidSandboxRoot,
    /// Relative paths are forbidden.
    RelativePathDenied,
    /// Path traversal was detected, such as a `..` component.
    TraversalDetected,
    /// The path lies outside the allowed roots.
    OutsideAllowedRoot,
    /// A capability was denied.
    CapabilityDenied,
    /// The symbolic link target is absolute.
    SymlinkAbsoluteTarget,
    /// The symbolic link target contains path traversal.
    SymlinkTraversal,
    /// Symbolic link inspection failed.
    SymlinkInspectionFailed,
    /// An I/O error occurred.
    IoError,
}

impl PathSecurityError {
    /// Returns the error kind.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use reml_runtime::path::{PathBuf, PathSecurityErrorKind, SecurityPolicy, validate_path};
    ///
    /// let policy = SecurityPolicy::new().allow_relative(false);
    /// let path = PathBuf::from_std(std::path::PathBuf::from("relative"));
    /// let err = validate_path(&path, &policy).unwrap_err();
    /// assert_eq!(err.kind(), PathSecurityErrorKind::InvalidInput);
    /// ```
    pub fn kind(&self) -> PathSecurityErrorKind {
        self.kind
    }

    /// Returns a user-facing explanation.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Returns the path that caused the error.
    pub fn path(&self) -> Option<&PathBuf> {
        self.offending_path.as_deref()
    }

    /// Returns a stable snake_case reason identifier for auditing and branching.
    pub fn reason(&self) -> &'static str {
        self.reason.as_str()
    }

    /// Creates an error with common metadata.
    fn new(
        kind: PathSecurityErrorKind,
        reason: SecurityViolationReason,
        message: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            reason,
            message: message.into().into_boxed_str(),
            offending_path: None,
            normalized_path: None,
            sandbox_root: None,
            policy_name: None,
            policy_digest: None,
            capability: None,
            effects: Box::new(security_effect_labels()),
        }
    }

    /// Attaches the path that violated the policy.
    fn with_path(mut self, path: PathBuf) -> Self {
        self.offending_path = Some(Box::new(path));
        self
    }

    /// Attaches the normalized path.
    fn with_normalized(mut self, path: PathBuf) -> Self {
        self.normalized_path = Some(Box::new(path));
        self
    }

    /// Attaches the base root of the sandbox.
    fn with_root(mut self, root: PathBuf) -> Self {
        self.sandbox_root = Some(Box::new(root));
        self
    }

    /// Attaches policy information.
    fn with_policy(mut self, policy: &SecurityPolicy) -> Self {
        if let Some(name) = policy.policy_name() {
            self.policy_name = Some(name.to_string().into_boxed_str());
        }
        if let Some(digest) = policy.policy_digest() {
            self.policy_digest = Some(digest.to_string().into_boxed_str());
        }
        self
    }

    /// Attaches a capability ID.
    fn with_capability(mut self, capability: &'static str) -> Self {
        self.capability = Some(capability);
        self
    }

    /// Creates an error for a denied capability.
    fn capability_denied(
        capability: &'static str,
        detail: impl Into<String>,
        policy: Option<&SecurityPolicy>,
    ) -> Self {
        let err = PathSecurityError::new(
            PathSecurityErrorKind::CapabilityDenied,
            SecurityViolationReason::CapabilityDenied,
            detail,
        )
        .with_capability(capability);
        if let Some(policy) = policy {
            err.with_policy(policy)
        } else {
            err
        }
    }

    /// Returns the error code.
    fn code(&self) -> &'static str {
        match self.kind {
            PathSecurityErrorKind::InvalidInput => "path.security.invalid",
            PathSecurityErrorKind::SandboxViolation => "path.security.violation",
            PathSecurityErrorKind::SymlinkViolation => "path.security.symlink",
            PathSecurityErrorKind::CapabilityDenied => "path.security.capability_denied",
            PathSecurityErrorKind::Io => "path.security.io_error",
        }
    }

    /// Builds a display string for a path.
    fn path_string(path: &PathBuf) -> String {
        path.to_string_lossy().into_owned()
    }
}

impl fmt::Display for PathSecurityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code(), self.message)
    }
}

impl Error for PathSecurityError {}

impl IntoDiagnostic for PathSecurityError {
    fn into_diagnostic(self) -> GuardDiagnostic {
        let code = self.code();
        let PathSecurityError {
            kind: _,
            reason,
            message,
            offending_path,
            normalized_path,
            sandbox_root,
            policy_name,
            policy_digest,
            capability,
            effects,
        } = self;

        let mut security_meta = Map::new();
        if let Some(path) = offending_path.as_ref() {
            security_meta.insert(
                "path".into(),
                Value::String(PathSecurityError::path_string(path)),
            );
        }
        if let Some(path) = normalized_path.as_ref() {
            security_meta.insert(
                "normalized".into(),
                Value::String(PathSecurityError::path_string(path)),
            );
        }
        if let Some(root) = sandbox_root.as_ref() {
            security_meta.insert(
                "sandbox_root".into(),
                Value::String(PathSecurityError::path_string(root)),
            );
        }
        security_meta.insert("reason".into(), Value::String(reason.as_str().to_string()));
        if let Some(name) = policy_name.as_ref() {
            security_meta.insert("policy".into(), Value::String(name.to_string()));
        }
        if let Some(digest) = policy_digest.as_ref() {
            security_meta.insert("policy_digest".into(), Value::String(digest.to_string()));
        }
        if let Some(cap) = capability.as_ref() {
            security_meta.insert("capability".into(), Value::String(cap.to_string()));
        }

        let mut extensions = Map::new();
        extensions.insert("security".into(), Value::Object(security_meta.clone()));
        extensions.insert("message".into(), Value::String(message.to_string()));
        extensions.insert(
            "effects".into(),
            Value::Object(encode_effect_labels(*effects)),
        );

        let mut audit_metadata = Map::new();
        if let Some(path) = offending_path.as_ref() {
            audit_metadata.insert(
                "security.path".into(),
                Value::String(PathSecurityError::path_string(path)),
            );
        }
        if let Some(root) = sandbox_root.as_ref() {
            audit_metadata.insert(
                "security.root".into(),
                Value::String(PathSecurityError::path_string(root)),
            );
        }
        audit_metadata.insert(
            "security.reason".into(),
            Value::String(reason.as_str().to_string()),
        );
        if let Some(name) = policy_name {
            audit_metadata.insert("security.policy".into(), Value::String(name.into()));
        }
        if let Some(digest) = policy_digest {
            audit_metadata.insert(
                "security.policy_digest".into(),
                Value::String(digest.into()),
            );
        }
        if let Some(cap) = capability {
            audit_metadata.insert("security.capability".into(), Value::String(cap.into()));
        }

        GuardDiagnostic {
            code,
            domain: "runtime",
            severity: DiagnosticSeverity::Error,
            message: message.to_string(),
            notes: Vec::new(),
            extensions,
            audit_metadata,
        }
    }
}

impl SecurityViolationReason {
    /// Returns the identifier used for auditing and diagnostics.
    pub fn as_str(&self) -> &'static str {
        match self {
            SecurityViolationReason::InvalidAllowedRoot => "invalid_allowed_root",
            SecurityViolationReason::InvalidSandboxRoot => "invalid_sandbox_root",
            SecurityViolationReason::RelativePathDenied => "relative_path_denied",
            SecurityViolationReason::TraversalDetected => "traversal_detected",
            SecurityViolationReason::OutsideAllowedRoot => "outside_allowed_root",
            SecurityViolationReason::CapabilityDenied => "capability_denied",
            SecurityViolationReason::SymlinkAbsoluteTarget => "symlink_absolute_target",
            SecurityViolationReason::SymlinkTraversal => "symlink_traversal",
            SecurityViolationReason::SymlinkInspectionFailed => "symlink_inspection_failed",
            SecurityViolationReason::IoError => "io_error",
        }
    }
}

/// Normalizes a path and validates it against the policy.
///
/// Checks allowed roots, relative paths, and path traversal,
/// returning a [`PathSecurityError`] on failure.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::path::{PathBuf, SecurityPolicy, validate_path};
///
/// let policy = SecurityPolicy::new().allow_relative(true);
/// let path = PathBuf::from_std(std::path::PathBuf::from("spec"));
/// let normalized = validate_path(&path, &policy)?;
/// let _ = normalized;
/// # Ok::<(), reml_runtime::path::PathSecurityError>(())
/// ```
///
/// # Errors
///
/// - Returns `InvalidInput` if relative paths are forbidden.
/// - Returns `SandboxViolation` for path traversal or paths outside the allowed roots.
/// - Returns `CapabilityDenied` when the capability is denied.
///
/// # Notes
///
/// - The caller owns the returned `PathBuf`.
/// - The inputs are borrowed only for the duration of the call.
/// - Concurrent calls are safe. The global capability check may fail depending on the environment.
///
/// Validation uses the normalized path, so the result can differ from the input.
pub fn validate_path(path: &PathBuf, policy: &SecurityPolicy) -> PathSecurityResult<PathBuf> {
    ensure_security_capability(Some(policy))?;
    if has_parent_components(path.as_std_path()) {
        return Err(PathSecurityError::new(
            PathSecurityErrorKind::SandboxViolation,
            SecurityViolationReason::TraversalDetected,
            "path contains traversal components",
        )
        .with_path(path.clone()));
    }
    let normalized = path.normalize();

    let mut normalized_roots = Vec::with_capacity(policy.allowed_roots().len());
    for root in policy.allowed_roots() {
        if root.as_std_path().as_os_str().is_empty()
            || has_parent_components(root.as_std_path())
            || !root.is_absolute()
        {
            return Err(PathSecurityError::new(
                PathSecurityErrorKind::InvalidInput,
                SecurityViolationReason::InvalidAllowedRoot,
                "allowed roots must be non-empty absolute paths without parent components",
            )
            .with_path(root.clone())
            .with_policy(policy));
        }
        normalized_roots.push(root.normalize());
    }

    if !policy.allows_relative() && !normalized.is_absolute() {
        return Err(PathSecurityError::new(
            PathSecurityErrorKind::InvalidInput,
            SecurityViolationReason::RelativePathDenied,
            "relative paths are not permitted by the active security policy",
        )
        .with_path(path.clone())
        .with_normalized(normalized)
        .with_policy(policy));
    }

    if !policy.allowed_roots().is_empty() && normalized.is_absolute() {
        let found = normalized_roots
            .iter()
            .any(|root| path_within_root(&normalized, root));
        if !found {
            return Err(PathSecurityError::new(
                PathSecurityErrorKind::SandboxViolation,
                SecurityViolationReason::OutsideAllowedRoot,
                "path is outside of the allowed roots",
            )
            .with_path(path.clone())
            .with_normalized(normalized)
            .with_policy(policy));
        }
    } else if !policy.allowed_roots().is_empty() && !normalized.is_absolute() {
        return Err(PathSecurityError::new(
            PathSecurityErrorKind::SandboxViolation,
            SecurityViolationReason::RelativePathDenied,
            "policy enforces absolute paths within allowed roots",
        )
        .with_path(path.clone())
        .with_normalized(normalized)
        .with_policy(policy));
    }

    Ok(normalized)
}

/// Resolves a path within the sandbox root.
///
/// Resolves relative paths beneath `root` and rejects traversal and paths outside the root.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::path::{PathBuf, sandbox_path};
///
/// let root = PathBuf::from_std(std::env::temp_dir());
/// let path = PathBuf::from_std(std::path::PathBuf::from("workspace/log.txt"));
/// let resolved = sandbox_path(&path, &root)?;
/// let _ = resolved;
/// # Ok::<(), reml_runtime::path::PathSecurityError>(())
/// ```
///
/// # Errors
///
/// - Returns `InvalidInput` if `root` is relative.
/// - Returns `SandboxViolation` for path traversal or paths outside the root.
///
/// # Notes
///
/// - The caller owns the returned `PathBuf`.
/// - The inputs are borrowed only for the duration of the call.
/// - This lexical operation does not perform filesystem I/O, canonicalization, symlink inspection, or capability checks.
///
/// Returns a normalized absolute path under `root`.
pub fn sandbox_path(path: &PathBuf, root: &PathBuf) -> PathSecurityResult<PathBuf> {
    if has_parent_components(root.as_std_path()) {
        return Err(PathSecurityError::new(
            PathSecurityErrorKind::InvalidInput,
            SecurityViolationReason::TraversalDetected,
            "sandbox root must not contain parent components",
        )
        .with_path(root.clone())
        .with_root(root.clone()));
    }
    let normalized_root = root.normalize();
    if !normalized_root.is_absolute() {
        return Err(PathSecurityError::new(
            PathSecurityErrorKind::InvalidInput,
            SecurityViolationReason::InvalidSandboxRoot,
            "sandbox root must be an absolute path",
        )
        .with_path(root.clone())
        .with_root(normalized_root));
    }

    if has_parent_components(path.as_std_path()) {
        return Err(PathSecurityError::new(
            PathSecurityErrorKind::SandboxViolation,
            SecurityViolationReason::TraversalDetected,
            "path attempts to traverse outside sandbox",
        )
        .with_path(path.clone())
        .with_root(normalized_root));
    }
    let normalized_path = path.normalize();

    let resolved = if normalized_path.is_absolute() {
        normalized_path
    } else {
        normalized_root
            .join(normalized_path.to_string_lossy())
            .map_err(|err| {
                PathSecurityError::new(
                    PathSecurityErrorKind::InvalidInput,
                    SecurityViolationReason::RelativePathDenied,
                    err.to_string(),
                )
                .with_path(path.clone())
                .with_root(normalized_root.clone())
            })?
    };

    if !path_within_root(&resolved, &normalized_root) {
        return Err(PathSecurityError::new(
            PathSecurityErrorKind::SandboxViolation,
            SecurityViolationReason::OutsideAllowedRoot,
            "resolved path escapes sandbox root",
        )
        .with_path(path.clone())
        .with_normalized(resolved)
        .with_root(normalized_root));
    }

    Ok(resolved)
}

/// Checks whether a symbolic link can safely be resolved.
///
/// Absolute targets and targets containing `..` are considered unsafe.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::path::{is_safe_symlink, PathBuf};
///
/// let path = PathBuf::from_std(std::env::temp_dir().join("link"));
/// let is_safe = is_safe_symlink(&path)?;
/// let _ = is_safe;
/// # Ok::<(), reml_runtime::path::PathSecurityError>(())
/// ```
///
/// # Errors
///
/// - Returns `CapabilityDenied` if the capability is denied.
/// - Returns `SymlinkViolation` if symbolic link inspection fails.
/// - Returns `Io` for an I/O error.
///
/// # Notes
///
/// - The caller can use the returned `bool` independently.
/// - The inputs are borrowed only for the duration of the call.
/// - Concurrent calls are safe, but results depend on filesystem state.
///
/// Returns `Ok(false)` when the supplied path is not a symbolic link.
pub fn is_safe_symlink(path: &PathBuf) -> PathSecurityResult<bool> {
    ensure_security_capability(None)?;
    FsAdapter::global().ensure_symlink_query().map_err(|err| {
        PathSecurityError::capability_denied(
            CAPABILITY_SYMLINK_QUERY,
            err.message().to_string(),
            None,
        )
    })?;

    let Some(target) = symlink::read_target(path)? else {
        return Ok(false);
    };

    if target.is_absolute() {
        return Err(PathSecurityError::new(
            PathSecurityErrorKind::SymlinkViolation,
            SecurityViolationReason::SymlinkAbsoluteTarget,
            "symlink target is absolute",
        )
        .with_path(path.clone())
        .with_normalized(PathBuf::from_std(target)));
    }

    let normalized_target = PathBuf::from_std(normalize_components(&target));
    if has_parent_components(normalized_target.as_std_path()) {
        return Err(PathSecurityError::new(
            PathSecurityErrorKind::SymlinkViolation,
            SecurityViolationReason::SymlinkTraversal,
            "symlink target traverses outside its parent",
        )
        .with_path(path.clone())
        .with_normalized(normalized_target));
    }

    Ok(true)
}

/// Checks the capability for security policy validation.
fn ensure_security_capability(policy: Option<&SecurityPolicy>) -> PathSecurityResult<()> {
    FsAdapter::global().ensure_security_policy().map_err(|err| {
        PathSecurityError::capability_denied(
            CAPABILITY_SECURITY_POLICY,
            format!("security capability unavailable: {}", err),
            policy,
        )
    })
}

/// Checks whether `target` is beneath `root`.
fn path_within_root(target: &PathBuf, root: &PathBuf) -> bool {
    target.as_std_path().starts_with(root.as_std_path())
}

/// Checks for a `..` path component.
fn has_parent_components(path: &StdPath) -> bool {
    path.components()
        .any(|component| matches!(component, Component::ParentDir))
}

/// Builds effect labels for security validation.
fn security_effect_labels() -> EffectLabels {
    let mut set = EffectSet::PURE;
    set.mark_security();
    set.to_labels()
}

/// Converts a standard library `PathBuf` to a Reml `PathBuf`.
impl From<StdPathBuf> for PathBuf {
    fn from(value: StdPathBuf) -> Self {
        PathBuf::from_std(value)
    }
}
