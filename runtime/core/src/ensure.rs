//! Prelude guard diagnostics and `ensure` helpers.
//!
//! Represents runtime guard failures as diagnostics with audit metadata.

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{option::Option as RemlOption, result::Result as RemlResult};

/// Alias for the standard library's `Option`.
type StdOption<T> = std::option::Option<T>;

/// Key for guard extension metadata.
const GUARD_EXTENSION_KEY: &str = "prelude.guard";
/// Key prefix for guard audit metadata.
const GUARD_AUDIT_PREFIX: &str = "prelude.guard.";
/// Diagnostic code for an `ensure` failure.
const ENSURE_DIAGNOSTIC_CODE: &str = "prelude.ensure_failed";
/// Runtime diagnostic domain name.
const RUNTIME_DOMAIN: &str = "runtime";

/// Kind of guard.
///
/// Classification used in diagnostics and audit metadata when a guard fails.
///
/// # Examples
///
/// ```
/// use reml_runtime::prelude::ensure::PreludeGuardKind;
///
/// let kind = PreludeGuardKind::Ensure;
/// let _ = kind;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreludeGuardKind {
    /// Boolean condition check from `ensure`.
    Ensure,
    /// Presence check from `ensure_not_null`.
    EnsureNotNull,
}

impl PreludeGuardKind {
    /// Returns the guard kind as an audit string.
    fn as_str(&self) -> &'static str {
        match self {
            PreludeGuardKind::Ensure => "ensure",
            PreludeGuardKind::EnsureNotNull => "ensure_not_null",
        }
    }
}

/// Metadata recorded after a guard failure.
///
/// Stores the guard kind, trigger, and associated context.
///
/// # Examples
///
/// ```
/// use reml_runtime::prelude::ensure::{PreludeGuardKind, PreludeGuardMetadata};
///
/// let metadata = PreludeGuardMetadata::new(PreludeGuardKind::Ensure, "value_check")
///     .with_module_path("reml_runtime::prelude::ensure")
///     .with_pointer_class("core")
///     .with_stage("runtime");
/// let _ = metadata;
/// ```
#[derive(Debug, Clone)]
pub struct PreludeGuardMetadata {
    /// Guard kind.
    kind: PreludeGuardKind,
    /// Name of the trigger that activated the guard.
    trigger: String,
    /// Kind of pointer being checked.
    pointer_class: StdOption<String>,
    /// Stage required by the guard.
    stage: StdOption<String>,
    /// Module path of the caller.
    module_path: StdOption<String>,
}

impl PreludeGuardMetadata {
    /// Creates guard metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::ensure::{PreludeGuardKind, PreludeGuardMetadata};
    ///
    /// let metadata = PreludeGuardMetadata::new(PreludeGuardKind::Ensure, "value_check");
    /// let _ = metadata;
    /// ```
    pub fn new(kind: PreludeGuardKind, trigger: impl Into<String>) -> Self {
        Self {
            kind,
            trigger: trigger.into(),
            pointer_class: StdOption::None,
            stage: StdOption::None,
            module_path: StdOption::None,
        }
    }

    /// Sets the name of the calling module that triggered the guard.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::ensure::{PreludeGuardKind, PreludeGuardMetadata};
    ///
    /// let metadata = PreludeGuardMetadata::new(PreludeGuardKind::Ensure, "value_check")
    ///     .with_module_path("reml_runtime::prelude::ensure");
    /// let _ = metadata;
    /// ```
    pub fn with_module_path(mut self, module_path: impl Into<String>) -> Self {
        self.module_path = StdOption::Some(module_path.into());
        self
    }

    /// Sets the kind of pointer handled by the guard, such as `ffi`, `plugin`, or `core`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::ensure::{PreludeGuardKind, PreludeGuardMetadata};
    ///
    /// let metadata = PreludeGuardMetadata::new(PreludeGuardKind::EnsureNotNull, "ffi_ptr")
    ///     .with_pointer_class("ffi");
    /// let _ = metadata;
    /// ```
    pub fn with_pointer_class(mut self, class: impl Into<String>) -> Self {
        self.pointer_class = StdOption::Some(class.into());
        self
    }

    /// Records the stage requirement.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::ensure::{PreludeGuardKind, PreludeGuardMetadata};
    ///
    /// let metadata = PreludeGuardMetadata::new(PreludeGuardKind::Ensure, "value_check")
    ///     .with_stage("runtime");
    /// let _ = metadata;
    /// ```
    pub fn with_stage(mut self, stage: impl Into<String>) -> Self {
        self.stage = StdOption::Some(stage.into());
        self
    }

    /// Builds the JSON payload for extension metadata.
    fn extension_payload(&self) -> Value {
        let mut obj = Map::new();
        obj.insert("kind".into(), Value::String(self.kind.as_str().into()));
        obj.insert("trigger".into(), Value::String(self.trigger.clone()));
        obj.insert(
            "pointer_class".into(),
            self.pointer_class
                .clone()
                .map(Value::String)
                .unwrap_or(Value::Null),
        );
        obj.insert(
            "stage".into(),
            self.stage.clone().map(Value::String).unwrap_or(Value::Null),
        );
        obj.insert(
            "module".into(),
            self.module_path
                .clone()
                .map(Value::String)
                .unwrap_or(Value::Null),
        );
        Value::Object(obj)
    }

    /// Builds the audit metadata map.
    fn audit_metadata(&self) -> Map<String, Value> {
        let mut metadata = Map::new();
        metadata.insert(
            format!("{GUARD_AUDIT_PREFIX}kind"),
            Value::String(self.kind.as_str().into()),
        );
        metadata.insert(
            format!("{GUARD_AUDIT_PREFIX}trigger"),
            Value::String(self.trigger.clone()),
        );
        metadata.insert(
            format!("{GUARD_AUDIT_PREFIX}pointer_class"),
            self.pointer_class
                .clone()
                .map(Value::String)
                .unwrap_or(Value::Null),
        );
        metadata.insert(
            format!("{GUARD_AUDIT_PREFIX}stage"),
            self.stage.clone().map(Value::String).unwrap_or(Value::Null),
        );
        metadata.insert(
            format!("{GUARD_AUDIT_PREFIX}module"),
            self.module_path
                .clone()
                .map(Value::String)
                .unwrap_or(Value::Null),
        );
        metadata
    }
}

/// Diagnostic severity.
///
/// # Examples
///
/// ```
/// use reml_runtime::prelude::ensure::DiagnosticSeverity;
///
/// let severity = DiagnosticSeverity::Error;
/// let _ = severity;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiagnosticSeverity {
    /// Error.
    Error,
    /// Warning.
    Warning,
    /// Information.
    Info,
    /// Hint.
    Hint,
}

impl DiagnosticSeverity {
    /// Returns the severity as a string.
    fn as_str(&self) -> &'static str {
        match self {
            DiagnosticSeverity::Error => "error",
            DiagnosticSeverity::Warning => "warning",
            DiagnosticSeverity::Info => "info",
            DiagnosticSeverity::Hint => "hint",
        }
    }
}

/// Diagnostic for a guard failure.
///
/// Stores the reason for the failure and its metadata.
///
/// # Examples
///
/// ```
/// use reml_runtime::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic};
/// use serde_json::Map;
///
/// let diag = GuardDiagnostic {
///     code: "prelude.ensure_failed",
///     domain: "runtime",
///     severity: DiagnosticSeverity::Error,
///     message: "failed".to_string(),
///     notes: Vec::new(),
///     extensions: Map::new(),
///     audit_metadata: Map::new(),
/// };
/// let _ = diag;
/// ```
#[derive(Debug, Clone)]
pub struct GuardDiagnostic {
    /// Diagnostic code.
    pub code: &'static str,
    /// Diagnostic domain.
    pub domain: &'static str,
    /// Diagnostic severity.
    pub severity: DiagnosticSeverity,
    /// Diagnostic message.
    pub message: String,
    /// Notes.
    pub notes: Vec<DiagnosticNote>,
    /// Extension metadata.
    pub extensions: Map<String, Value>,
    /// Audit metadata.
    pub audit_metadata: Map<String, Value>,
}

/// Additional information attached to a diagnostic.
///
/// # Examples
///
/// ```
/// use reml_runtime::prelude::ensure::DiagnosticNote;
///
/// let note = DiagnosticNote {
///     message: "Additional context".to_string(),
/// };
/// let _ = note;
/// ```
#[derive(Debug, Clone)]
pub struct DiagnosticNote {
    /// Note message.
    pub message: String,
}

impl DiagnosticNote {
    /// Creates a note from a string.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::ensure::DiagnosticNote;
    ///
    /// let note = DiagnosticNote::plain("Additional information");
    /// let _ = note;
    /// ```
    pub fn plain(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl GuardDiagnostic {
    /// Converts the diagnostic to JSON for tests and logging.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic};
    /// use serde_json::Map;
    ///
    /// let diag = GuardDiagnostic {
    ///     code: "prelude.ensure_failed",
    ///     domain: "runtime",
    ///     severity: DiagnosticSeverity::Error,
    ///     message: "failed".to_string(),
    ///     notes: Vec::new(),
    ///     extensions: Map::new(),
    ///     audit_metadata: Map::new(),
    /// };
    /// let json = diag.into_json();
    /// let _ = json;
    /// ```
    pub fn into_json(self) -> Value {
        let mut root = Map::new();
        root.insert("code".into(), Value::String(self.code.into()));
        root.insert("domain".into(), Value::String(self.domain.into()));
        root.insert(
            "severity".into(),
            Value::String(self.severity.as_str().into()),
        );
        root.insert("message".into(), Value::String(self.message));
        root.insert(
            "notes".into(),
            Value::Array(
                self.notes
                    .into_iter()
                    .map(|note| json!({ "message": note.message }))
                    .collect(),
            ),
        );
        root.insert("extensions".into(), Value::Object(self.extensions));
        root.insert("audit".into(), Value::Object(self.audit_metadata));
        Value::Object(root)
    }
}

/// Trait for conversion to a guard diagnostic.
///
/// # Examples
///
/// ```
/// use reml_runtime::prelude::ensure::{EnsureError, IntoDiagnostic, PreludeGuardKind, PreludeGuardMetadata};
///
/// let metadata = PreludeGuardMetadata::new(PreludeGuardKind::Ensure, "value_check");
/// let err = EnsureError::new("failed", metadata);
/// let diag = err.into_diagnostic();
/// let _ = diag;
/// ```
pub trait IntoDiagnostic {
    /// Converts to a guard diagnostic.
    fn into_diagnostic(self) -> GuardDiagnostic;
}

impl IntoDiagnostic for GuardDiagnostic {
    /// Returns the existing guard diagnostic unchanged.
    fn into_diagnostic(self) -> GuardDiagnostic {
        self
    }
}

/// Guard error.
///
/// # Examples
///
/// ```
/// use reml_runtime::prelude::ensure::{EnsureError, PreludeGuardKind, PreludeGuardMetadata};
///
/// let metadata = PreludeGuardMetadata::new(PreludeGuardKind::Ensure, "value_check");
/// let err = EnsureError::new("failed", metadata);
/// let _ = err;
/// ```
#[derive(Debug, Clone)]
pub struct EnsureError {
    /// Error message.
    message: String,
    /// Guard metadata.
    metadata: PreludeGuardMetadata,
}

impl EnsureError {
    /// Creates a guard error.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::ensure::{EnsureError, PreludeGuardKind, PreludeGuardMetadata};
    ///
    /// let metadata = PreludeGuardMetadata::new(PreludeGuardKind::Ensure, "value_check");
    /// let err = EnsureError::new("failed", metadata);
    /// let _ = err;
    /// ```
    pub fn new(message: impl Into<String>, metadata: PreludeGuardMetadata) -> Self {
        Self {
            message: message.into(),
            metadata,
        }
    }

    /// Returns the metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::ensure::{EnsureError, PreludeGuardKind, PreludeGuardMetadata};
    ///
    /// let metadata = PreludeGuardMetadata::new(PreludeGuardKind::Ensure, "value_check");
    /// let err = EnsureError::new("failed", metadata);
    /// let meta = err.metadata();
    /// let _ = meta;
    /// ```
    pub fn metadata(&self) -> &PreludeGuardMetadata {
        &self.metadata
    }

    /// Returns the message.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::ensure::{EnsureError, PreludeGuardKind, PreludeGuardMetadata};
    ///
    /// let metadata = PreludeGuardMetadata::new(PreludeGuardKind::Ensure, "value_check");
    /// let err = EnsureError::new("failed", metadata);
    /// let message = err.message();
    /// let _ = message;
    /// ```
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl IntoDiagnostic for EnsureError {
    /// Converts a guard error into a diagnostic.
    fn into_diagnostic(self) -> GuardDiagnostic {
        let mut extensions = Map::new();
        extensions.insert(
            GUARD_EXTENSION_KEY.into(),
            self.metadata.extension_payload(),
        );

        GuardDiagnostic {
            code: ENSURE_DIAGNOSTIC_CODE,
            domain: RUNTIME_DOMAIN,
            severity: DiagnosticSeverity::Error,
            message: self.message,
            notes: Vec::new(),
            extensions,
            audit_metadata: self.metadata.audit_metadata(),
        }
    }
}

/// Builder for an `ensure` failure.
///
/// # Examples
///
/// ```
/// use reml_runtime::prelude::ensure::{EnsureErrorBuilder, PreludeGuardKind};
///
/// let err = EnsureErrorBuilder::new(PreludeGuardKind::Ensure, "value_check")
///     .message("custom message")
///     .build();
/// let _ = err;
/// ```
#[derive(Debug, Clone)]
pub struct EnsureErrorBuilder {
    /// Guard metadata.
    metadata: PreludeGuardMetadata,
    /// Message override.
    message: StdOption<String>,
}

impl EnsureErrorBuilder {
    /// Starts a builder with the guard kind and trigger.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::ensure::{EnsureErrorBuilder, PreludeGuardKind};
    ///
    /// let builder = EnsureErrorBuilder::new(PreludeGuardKind::Ensure, "value_check");
    /// let _ = builder;
    /// ```
    pub fn new(kind: PreludeGuardKind, trigger: impl Into<String>) -> Self {
        Self {
            metadata: PreludeGuardMetadata::new(kind, trigger),
            message: StdOption::None,
        }
    }

    /// Overrides the error message.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::ensure::{EnsureErrorBuilder, PreludeGuardKind};
    ///
    /// let builder = EnsureErrorBuilder::new(PreludeGuardKind::Ensure, "value_check")
    ///     .message("custom message");
    /// let _ = builder;
    /// ```
    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.message = StdOption::Some(message.into());
        self
    }

    /// Sets the module information.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::ensure::{EnsureErrorBuilder, PreludeGuardKind};
    ///
    /// let builder = EnsureErrorBuilder::new(PreludeGuardKind::Ensure, "value_check")
    ///     .module_path("reml_runtime::prelude::ensure");
    /// let _ = builder;
    /// ```
    pub fn module_path(mut self, module: impl Into<String>) -> Self {
        self.metadata = self.metadata.with_module_path(module);
        self
    }

    /// Sets the pointer kind.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::ensure::{EnsureErrorBuilder, PreludeGuardKind};
    ///
    /// let builder = EnsureErrorBuilder::new(PreludeGuardKind::EnsureNotNull, "ffi_ptr")
    ///     .pointer_class("ffi");
    /// let _ = builder;
    /// ```
    pub fn pointer_class(mut self, class: impl Into<String>) -> Self {
        self.metadata = self.metadata.with_pointer_class(class);
        self
    }

    /// Sets the stage information.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::ensure::{EnsureErrorBuilder, PreludeGuardKind};
    ///
    /// let builder = EnsureErrorBuilder::new(PreludeGuardKind::Ensure, "value_check")
    ///     .stage("runtime");
    /// let _ = builder;
    /// ```
    pub fn stage(mut self, stage: impl Into<String>) -> Self {
        self.metadata = self.metadata.with_stage(stage);
        self
    }

    /// Builds an `EnsureError`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::ensure::{EnsureErrorBuilder, PreludeGuardKind};
    ///
    /// let err = EnsureErrorBuilder::new(PreludeGuardKind::Ensure, "value_check").build();
    /// let _ = err;
    /// ```
    pub fn build(self) -> EnsureError {
        let default = format!(
            "{} guard `{}` failed",
            self.metadata.kind.as_str(),
            self.metadata.trigger
        );
        EnsureError::new(self.message.unwrap_or(default), self.metadata)
    }
}

/// The `ensure` helper succeeds when its condition is true.
///
/// If the condition is false, evaluates `err` lazily and returns its result as `Err`.
///
/// # Examples
///
/// ```
/// use reml_runtime::prelude::ensure::ensure;
///
/// let result = ensure(true, || "failed");
/// assert!(result.is_ok());
/// ```
///
/// # Errors
///
/// When `condition` is `false`, returns the result of `err()` as `Err`.
///
/// # Notes
///
/// - Calls `err` only on failure.
#[inline]
pub fn ensure<E>(condition: bool, err: impl FnOnce() -> E) -> RemlResult<(), E> {
    if condition {
        RemlResult::Ok(())
    } else {
        RemlResult::Err(err())
    }
}

/// The `ensure_not_null` helper succeeds when the `Option` is `Some`.
///
/// For `None`, evaluates `err` lazily and returns its result as `Err`.
///
/// # Examples
///
/// ```
/// use reml_runtime::prelude::ensure::ensure_not_null;
///
/// let result = ensure_not_null(Some(42), || "missing");
/// assert_eq!(result, Ok(42));
/// ```
///
/// # Errors
///
/// When `value` is `None`, returns the result of `err()` as `Err`.
///
/// # Notes
///
/// - Calls `err` only when the input is `None`.
#[inline]
pub fn ensure_not_null<T, E>(value: RemlOption<T>, err: impl FnOnce() -> E) -> RemlResult<T, E> {
    match value {
        RemlOption::Some(value) => RemlResult::Ok(value),
        RemlOption::None => RemlResult::Err(err()),
    }
}
