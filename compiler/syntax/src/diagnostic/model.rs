//! Data model for frontend diagnostics.

use crate::error::Recoverability;
use crate::span::Span;
use crate::streaming::TraceFrame;
use crate::unicode::UnicodeDetail;
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::collections::BTreeMap;
use thiserror::Error;
use uuid::Uuid;

use super::recover::{self, ExpectedToken, ExpectedTokenCollector, ExpectedTokensSummary};

/// Placeholder inserted when expected tokens are unset.
pub(crate) const EXPECTED_PLACEHOLDER_TOKEN: &str = "解析継続トークン";
/// Human-readable message for an empty expected-token list.
pub(crate) const EXPECTED_EMPTY_HUMANIZED: &str = "ここで解釈可能な構文が見つかりません";
/// Message key for an ordinary parse.expected diagnostic.
pub(crate) const PARSE_EXPECTED_KEY: &str = "parse.expected";
/// Message key for parse.expected with no expected tokens.
pub(crate) const PARSE_EXPECTED_EMPTY_KEY: &str = "parse.expected.empty";
/// Reserved prefix for plugin CLI input diagnostic codes.
pub const PLUGIN_INPUT_DIAGNOSTIC_PREFIX: &str = "plugin.input.";
/// Plugin CLI input code for a reserved flag.
pub const PLUGIN_INPUT_FLAG_RESERVED_CODE: &str = "plugin.input.flag_reserved";
/// Plugin CLI input code for a missing required argument.
pub const PLUGIN_INPUT_MISSING_BUNDLE_CODE: &str = "plugin.input.missing_bundle";
/// Plugin CLI input code for an unknown option.
pub const PLUGIN_INPUT_UNKNOWN_OPTION_CODE: &str = "plugin.input.unknown_option";
/// Plugin CLI input code for an invalid `--policy` value.
pub const PLUGIN_INPUT_INVALID_POLICY_CODE: &str = "plugin.input.invalid_policy";
/// Plugin CLI input code for an invalid `--stage` value.
pub const PLUGIN_INPUT_INVALID_STAGE_CODE: &str = "plugin.input.invalid_stage";
/// Plugin CLI input code for an invalid `--output` value.
pub const PLUGIN_INPUT_INVALID_OUTPUT_CODE: &str = "plugin.input.invalid_output";
/// Prefix for diagnostics from runtime plugin decisions.
pub const RUNTIME_PLUGIN_DIAGNOSTIC_PREFIX: &str = "runtime.plugin.";
/// Diagnostic codes reserved for plugin CLI input validation.
pub const PLUGIN_INPUT_RESERVED_CODES: &[&str] = &[
    PLUGIN_INPUT_FLAG_RESERVED_CODE,
    PLUGIN_INPUT_MISSING_BUNDLE_CODE,
    PLUGIN_INPUT_UNKNOWN_OPTION_CODE,
    PLUGIN_INPUT_INVALID_POLICY_CODE,
    PLUGIN_INPUT_INVALID_STAGE_CODE,
    PLUGIN_INPUT_INVALID_OUTPUT_CODE,
];
/// Diagnostic codes reserved for runtime plugin decisions.
pub const RUNTIME_PLUGIN_RESERVED_CODES: &[&str] = &[
    "runtime.plugin.load_failed",
    "runtime.plugin.verify_failed",
    "runtime.plugin.policy_violation",
    "runtime.plugin.io_error",
    "runtime.plugin.already_loaded",
    "runtime.plugin.not_loaded",
    "runtime.plugin.bridge_error",
    "runtime.plugin.bundle_install_failed",
];

/// The layer responsible for a plugin diagnostic code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginDiagnosticLayer {
    /// Frontend input validation.
    FrontendInput,
    /// Final runtime decision.
    RuntimeDecision,
    /// A code outside the plugin diagnostic namespaces.
    Unknown,
}

/// Checks whether the code belongs to the reserved plugin CLI input namespace.
pub fn is_plugin_input_diagnostic_code(code: &str) -> bool {
    code.starts_with(PLUGIN_INPUT_DIAGNOSTIC_PREFIX)
}

/// Checks whether the code comes from a runtime plugin decision.
pub fn is_runtime_plugin_diagnostic_code(code: &str) -> bool {
    code.starts_with(RUNTIME_PLUGIN_DIAGNOSTIC_PREFIX)
}

/// Returns the layer responsible for the plugin diagnostic code.
pub fn plugin_diagnostic_layer(code: &str) -> PluginDiagnosticLayer {
    if is_plugin_input_diagnostic_code(code) {
        PluginDiagnosticLayer::FrontendInput
    } else if is_runtime_plugin_diagnostic_code(code) {
        PluginDiagnosticLayer::RuntimeDecision
    } else {
        PluginDiagnosticLayer::Unknown
    }
}

/// A bundle of audit metadata.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone)]
pub struct AuditEnvelope {
    /// The audit metadata itself.
    pub metadata: Map<String, Value>,
    /// The audit ID.
    pub audit_id: Option<Uuid>,
    /// The change set.
    pub change_set: Option<Value>,
    /// The capability label for the audit.
    pub capability: Option<String>,
}

impl AuditEnvelope {
    /// Creates empty audit metadata.
    pub fn new() -> Self {
        Self {
            metadata: Map::new(),
            audit_id: None,
            change_set: None,
            capability: None,
        }
    }

    /// Builds audit metadata from its components.
    pub fn from_parts(
        metadata: Map<String, Value>,
        audit_id: Option<Uuid>,
        change_set: Option<Value>,
        capability: Option<String>,
    ) -> Self {
        Self {
            metadata,
            audit_id,
            change_set,
            capability,
        }
    }
}

impl Default for AuditEnvelope {
    fn default() -> Self {
        Self::new()
    }
}

/// Severity of a diagnostic.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticSeverity {
    /// An error.
    Error,
    /// A warning.
    Warning,
    /// An informational message.
    Info,
    /// A hint.
    Hint,
}

impl DiagnosticSeverity {
    /// Returns the severity label.
    pub fn as_str(&self) -> &'static str {
        match self {
            DiagnosticSeverity::Error => "error",
            DiagnosticSeverity::Warning => "warning",
            DiagnosticSeverity::Info => "info",
            DiagnosticSeverity::Hint => "hint",
        }
    }
}

/// A suggested response associated with the severity.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeverityHint {
    /// Suggests rolling back.
    Rollback,
    /// Suggests retrying.
    Retry,
    /// Suggests ignoring the issue.
    Ignore,
    /// Suggests escalating the issue.
    Escalate,
}

impl SeverityHint {
    /// Returns the hint label.
    pub fn as_str(&self) -> &'static str {
        match self {
            SeverityHint::Rollback => "rollback",
            SeverityHint::Retry => "retry",
            SeverityHint::Ignore => "ignore",
            SeverityHint::Escalate => "escalate",
        }
    }
}

/// Domain of a diagnostic.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiagnosticDomain {
    /// Effects.
    Effect,
    /// Targets.
    Target,
    /// Plugins.
    Plugin,
    /// Language server protocol.
    Lsp,
    /// Runtime.
    Runtime,
    /// Parsing.
    Parser,
    /// Types.
    Type,
    /// Configuration.
    Config,
    /// Networking.
    Network,
    /// Data.
    Data,
    /// Auditing.
    Audit,
    /// Security.
    Security,
    /// Command-line interface.
    Cli,
    /// Other domains.
    Other(String),
}

impl DiagnosticDomain {
    /// Returns the domain label.
    pub fn label(&self) -> Cow<'static, str> {
        match self {
            DiagnosticDomain::Effect => Cow::Borrowed("effect"),
            DiagnosticDomain::Target => Cow::Borrowed("target"),
            DiagnosticDomain::Plugin => Cow::Borrowed("plugin"),
            DiagnosticDomain::Lsp => Cow::Borrowed("lsp"),
            DiagnosticDomain::Runtime => Cow::Borrowed("runtime"),
            DiagnosticDomain::Parser => Cow::Borrowed("parser"),
            DiagnosticDomain::Type => Cow::Borrowed("type"),
            DiagnosticDomain::Config => Cow::Borrowed("config"),
            DiagnosticDomain::Network => Cow::Borrowed("network"),
            DiagnosticDomain::Data => Cow::Borrowed("data"),
            DiagnosticDomain::Audit => Cow::Borrowed("audit"),
            DiagnosticDomain::Security => Cow::Borrowed("security"),
            DiagnosticDomain::Cli => Cow::Borrowed("cli"),
            DiagnosticDomain::Other(ref value) => Cow::Owned(value.clone()),
        }
    }
}

/// A label for a secondary span or similar location.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone)]
pub struct DiagnosticSpanLabel {
    /// The span being labeled.
    pub span: Option<Span>,
    /// The accompanying message.
    pub message: Option<String>,
}

impl DiagnosticSpanLabel {
    /// Creates a label from a span and message.
    pub fn new(span: Option<Span>, message: Option<String>) -> Self {
        Self { span, message }
    }
}

/// A diagnostic hint with optional structured details.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone)]
pub struct DiagnosticHint {
    /// The display message.
    pub message: Option<String>,
    /// The suggested actions.
    pub actions: Vec<DiagnosticFixIt>,
    /// The hint ID.
    pub id: Option<String>,
    /// The title.
    pub title: Option<String>,
    /// The kind label.
    pub kind: Option<String>,
    /// The associated span.
    pub span: Option<Span>,
    /// The extension payload.
    pub payload: Option<Value>,
}

impl DiagnosticHint {
    /// Creates a hint with the given message.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: Some(message.into()),
            actions: Vec::new(),
            id: None,
            title: None,
            kind: None,
            span: None,
            payload: None,
        }
    }

    /// Sets the entire action list.
    pub fn with_actions(mut self, actions: Vec<DiagnosticFixIt>) -> Self {
        self.actions = actions;
        self
    }

    /// Appends an action.
    pub fn push_action(&mut self, action: DiagnosticFixIt) {
        self.actions.push(action);
    }

    /// Sets the hint ID.
    pub fn with_id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Sets the title.
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Sets the hint kind.
    pub fn with_kind(mut self, kind: impl Into<String>) -> Self {
        self.kind = Some(kind.into());
        self
    }

    /// Sets the associated span.
    pub fn with_span(mut self, span: Span) -> Self {
        self.span = Some(span);
        self
    }

    /// Sets the extension payload.
    pub fn set_payload(&mut self, payload: Value) {
        self.payload = Some(payload);
    }
}

/// A suggested source edit at a specific location.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone)]
pub enum DiagnosticFixIt {
    /// Inserts text at the specified position.
    Insert {
        /// The insertion position.
        span: Span,
        /// The text to insert.
        text: String,
    },
    /// Replaces the specified range.
    Replace {
        /// The span to replace.
        span: Span,
        /// The replacement text.
        text: String,
    },
    /// Deletes the specified range.
    Delete {
        /// The span to delete.
        span: Span,
    },
}

impl DiagnosticFixIt {
    /// Creates an insertion.
    pub fn insert(span: Span, text: impl Into<String>) -> Self {
        Self::Insert {
            span,
            text: text.into(),
        }
    }

    /// Creates a replacement.
    pub fn replace(span: Span, text: impl Into<String>) -> Self {
        Self::Replace {
            span,
            text: text.into(),
        }
    }

    /// Creates a deletion.
    pub fn delete(span: Span) -> Self {
        Self::Delete { span }
    }

    /// Returns the edit span.
    pub fn span(&self) -> Span {
        match self {
            DiagnosticFixIt::Insert { span, .. } => *span,
            DiagnosticFixIt::Replace { span, .. } => *span,
            DiagnosticFixIt::Delete { span } => *span,
        }
    }

    /// Returns the edit kind label.
    pub fn kind(&self) -> &'static str {
        match self {
            DiagnosticFixIt::Insert { .. } => "insert",
            DiagnosticFixIt::Replace { .. } => "replace",
            DiagnosticFixIt::Delete { .. } => "delete",
        }
    }

    /// Returns the replacement or insertion text.
    pub fn text(&self) -> Option<&str> {
        match self {
            DiagnosticFixIt::Insert { text, .. } => Some(text),
            DiagnosticFixIt::Replace { text, .. } => Some(text),
            DiagnosticFixIt::Delete { .. } => None,
        }
    }

    /// Checks that the source identity and version match and that the edit is within bounds on UTF-8 boundaries.
    pub fn validate_for_target(
        &self,
        producer_source_id: &str,
        producer_version: i64,
        target: FixItTarget<'_>,
    ) -> Result<ValidatedDiagnosticFixIt, FixItValidationError> {
        if producer_source_id != target.source_id {
            return Err(FixItValidationError::SourceMismatch {
                producer: producer_source_id.to_string(),
                target: target.source_id.to_string(),
            });
        }
        if producer_version != target.version {
            return Err(FixItValidationError::VersionMismatch {
                producer: producer_version,
                target: target.version,
            });
        }
        let span = self.span();
        let start = span.start as usize;
        let end = span.end as usize;
        if start > end || end > target.source.len() {
            return Err(FixItValidationError::OutOfBounds {
                start,
                end,
                source_len: target.source.len(),
            });
        }
        if !target.source.is_char_boundary(start) || !target.source.is_char_boundary(end) {
            return Err(FixItValidationError::InvalidUtf8Boundary { start, end });
        }
        Ok(ValidatedDiagnosticFixIt {
            fixit: self.clone(),
            source_id: target.source_id.to_string(),
            version: target.version,
        })
    }
}

/// The target document used to validate a FixIt just before applying it.
#[derive(Debug, Clone, Copy)]
pub struct FixItTarget<'a> {
    /// A source identity such as a document URI.
    pub source_id: &'a str,
    /// Document version.
    pub version: i64,
    /// The source text at this version.
    pub source: &'a str,
}

/// A FixIt validated against a source identity, version, and byte boundaries.
#[derive(Debug, Clone)]
pub struct ValidatedDiagnosticFixIt {
    fixit: DiagnosticFixIt,
    source_id: String,
    version: i64,
}

impl ValidatedDiagnosticFixIt {
    /// Returns the validated FixIt.
    pub fn fixit(&self) -> &DiagnosticFixIt {
        &self.fixit
    }

    /// Returns the validated source identity.
    pub fn source_id(&self) -> &str {
        &self.source_id
    }

    /// Returns the validated document version.
    pub fn version(&self) -> i64 {
        self.version
    }
}

/// An error validating a FixIt against the current document.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FixItValidationError {
    /// The producing and target source identities differ.
    #[error("fix-it source mismatch: producer={producer}, target={target}")]
    SourceMismatch { producer: String, target: String },
    /// The producing and target document versions differ.
    #[error("fix-it version mismatch: producer={producer}, target={target}")]
    VersionMismatch { producer: i64, target: i64 },
    /// The span is outside the source text.
    #[error("fix-it span [{start}, {end}) is outside source length {source_len}")]
    OutOfBounds {
        start: usize,
        end: usize,
        source_len: usize,
    },
    /// A span endpoint falls within a UTF-8 code point.
    #[error("fix-it span [{start}, {end}) is not on UTF-8 boundaries")]
    InvalidUtf8Boundary { start: usize, end: usize },
    /// FixIt spans in the same diagnostic conflict, making the result depend on application order.
    #[error(
        "fix-it spans [{first_start}, {first_end}) and [{second_start}, {second_end}) overlap"
    )]
    Overlap {
        first_start: usize,
        first_end: usize,
        second_start: usize,
        second_end: usize,
    },
}

/// Validates source identity, version, UTF-8 boundaries, and non-overlap for a diagnostic's FixIts.
pub fn validate_fixit_set_for_target(
    fixits: &[DiagnosticFixIt],
    producer_source_id: &str,
    producer_version: i64,
    target: FixItTarget<'_>,
) -> Result<Vec<ValidatedDiagnosticFixIt>, FixItValidationError> {
    let validated = fixits
        .iter()
        .map(|fixit| fixit.validate_for_target(producer_source_id, producer_version, target))
        .collect::<Result<Vec<_>, _>>()?;
    let mut spans = fixits
        .iter()
        .map(|fixit| {
            let span = fixit.span();
            (span.start as usize, span.end as usize)
        })
        .collect::<Vec<_>>();
    spans.sort_unstable();
    for pair in spans.windows(2) {
        let (first_start, first_end) = pair[0];
        let (second_start, second_end) = pair[1];
        let same_empty_position =
            first_start == first_end && second_start == second_end && first_start == second_start;
        if second_start < first_end || same_empty_position {
            return Err(FixItValidationError::Overlap {
                first_start,
                first_end,
                second_start,
                second_end,
            });
        }
    }
    Ok(validated)
}

/// Core record for a diagnostic produced by the Rust frontend.
///
/// Extended alongside the Serde schema for the W4 diagnostic compatibility tests.
///
/// # Examples
///
/// ```
/// # use reml_syntax::diagnostic::{DiagnosticDomain, DiagnosticSeverity, FrontendDiagnostic};
/// let diag = FrontendDiagnostic::new("parse error")
///     .with_severity(DiagnosticSeverity::Error)
///     .with_domain(DiagnosticDomain::Parser)
///     .with_code("parser.sample");
/// assert!(diag.has_primary_span() == false);
/// ```
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone)]
pub struct FrontendDiagnostic {
    /// The diagnostic ID.
    pub id: Option<Uuid>,
    /// The primary diagnostic code.
    pub code: Option<String>,
    /// The list of diagnostic codes.
    pub codes: Vec<String>,
    /// The primary message.
    pub message: String,
    /// The diagnostic timestamp.
    pub timestamp: String,
    /// The severity.
    pub severity: Option<DiagnosticSeverity>,
    /// The hint associated with the severity.
    pub severity_hint: Option<SeverityHint>,
    /// The diagnostic domain.
    pub domain: Option<DiagnosticDomain>,
    /// The primary span.
    span: Span,
    /// Whether the primary span is valid.
    has_primary_span: bool,
    /// The span trace.
    pub span_trace: Vec<TraceFrame>,
    /// The secondary spans.
    pub secondary_spans: Vec<DiagnosticSpanLabel>,
    /// Whether recovery is possible.
    pub recoverability: Recoverability,
    /// Additional notes.
    pub notes: Vec<DiagnosticNote>,
    /// Supplementary hints.
    pub hints: Vec<DiagnosticHint>,
    /// Suggested fixes.
    pub fixits: Vec<DiagnosticFixIt>,
    /// Expected tokens formatted for display.
    pub expected_tokens: Vec<String>,
    /// Localization arguments for the expected tokens.
    pub expected_locale_args: Vec<String>,
    /// Human-readable message about the expected tokens.
    pub expected_humanized: Option<String>,
    /// The expected-token message key.
    pub expected_message_key: Option<String>,
    /// Detailed expected-token alternatives.
    pub expected_alternatives: Vec<ExpectedToken>,
    /// The expected-token summary.
    pub expected_summary: Option<ExpectedTokensSummary>,
    /// Audit metadata.
    pub audit_metadata: Map<String, Value>,
    /// The audit envelope.
    pub audit: AuditEnvelope,
    /// Unicode error details.
    pub unicode: Option<UnicodeDetail>,
    /// Extension fields.
    pub extensions: Map<String, Value>,
}

impl FrontendDiagnostic {
    /// Creates a diagnostic with the given message.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            id: None,
            code: None,
            codes: Vec::new(),
            message: message.into(),
            severity: None,
            severity_hint: None,
            domain: None,
            span: Span::default(),
            has_primary_span: false,
            span_trace: Vec::new(),
            secondary_spans: Vec::new(),
            recoverability: Recoverability::Fatal,
            notes: Vec::new(),
            hints: Vec::new(),
            fixits: Vec::new(),
            expected_tokens: Vec::new(),
            expected_locale_args: Vec::new(),
            expected_humanized: None,
            expected_message_key: None,
            expected_alternatives: Vec::new(),
            expected_summary: None,
            timestamp: String::new(),
            audit_metadata: Map::new(),
            audit: AuditEnvelope::new(),
            unicode: None,
            extensions: Map::new(),
        }
    }

    /// Returns the diagnostic with its ID set.
    pub fn with_id(mut self, id: Uuid) -> Self {
        self.id = Some(id);
        self
    }

    /// Replaces the diagnostic ID.
    pub fn set_id(&mut self, id: Uuid) {
        self.id = Some(id);
    }

    /// Returns the ID, generating one if needed.
    pub fn ensure_id(&mut self) -> Uuid {
        if let Some(id) = self.id {
            id
        } else {
            let generated = Uuid::new_v4();
            self.id = Some(generated);
            generated
        }
    }

    /// Returns the diagnostic with a primary span.
    pub fn with_span(mut self, span: Span) -> Self {
        self.set_span(span);
        self
    }

    /// Sets the primary span.
    pub fn set_span(&mut self, span: Span) {
        self.span = span;
        self.has_primary_span = true;
    }

    /// Clears the primary span.
    pub fn clear_primary_span(&mut self) {
        self.span = Span::default();
        self.has_primary_span = false;
    }

    /// Returns whether a primary span is present.
    pub fn has_primary_span(&self) -> bool {
        self.has_primary_span
    }

    /// Returns the primary span.
    pub fn primary_span(&self) -> Option<Span> {
        if self.has_primary_span {
            Some(self.span)
        } else {
            None
        }
    }

    /// Returns the diagnostic with the given code.
    pub fn with_code(mut self, code: impl Into<String>) -> Self {
        self.push_code_value(code.into());
        self
    }

    /// Adds a diagnostic code.
    pub fn push_code(&mut self, code: impl Into<String>) {
        self.push_code_value(code.into());
    }

    /// Updates the primary code and the deduplicated code list.
    fn push_code_value(&mut self, code: String) {
        if self.code.is_none() {
            self.code = Some(code.clone());
        }
        if !self.codes.iter().any(|existing| existing == &code) {
            self.codes.push(code);
        }
    }

    /// Returns the diagnostic with its severity set.
    pub fn with_severity(mut self, severity: DiagnosticSeverity) -> Self {
        self.severity = Some(severity);
        self
    }

    /// Returns the diagnostic with a severity hint.
    pub fn with_severity_hint(mut self, hint: SeverityHint) -> Self {
        self.severity_hint = Some(hint);
        self
    }

    /// Replaces the severity.
    pub fn set_severity(&mut self, severity: DiagnosticSeverity) {
        self.severity = Some(severity);
    }

    /// Returns Error if severity is unset.
    pub fn severity_or_default(&self) -> DiagnosticSeverity {
        self.severity.unwrap_or(DiagnosticSeverity::Error)
    }

    /// Returns the diagnostic with its domain set.
    pub fn with_domain(mut self, domain: DiagnosticDomain) -> Self {
        self.domain = Some(domain);
        self
    }

    /// Returns the diagnostic with its recoverability set.
    pub fn with_recoverability(mut self, recoverability: Recoverability) -> Self {
        self.recoverability = recoverability;
        self
    }

    /// Adds a note.
    pub fn add_note(&mut self, note: DiagnosticNote) {
        self.notes.push(note);
    }

    /// Returns the diagnostic with a span trace.
    pub fn with_span_trace(mut self, trace: Vec<TraceFrame>) -> Self {
        self.span_trace = trace;
        self
    }

    /// Replaces the span trace.
    pub fn set_span_trace(&mut self, trace: Vec<TraceFrame>) {
        self.span_trace = trace;
    }

    /// Adds a secondary span.
    pub fn add_secondary_span(&mut self, span_label: DiagnosticSpanLabel) {
        self.secondary_spans.push(span_label);
    }

    /// Returns the diagnostic with an additional secondary span.
    pub fn with_secondary_span(mut self, span_label: DiagnosticSpanLabel) -> Self {
        self.add_secondary_span(span_label);
        self
    }

    /// Adds a hint.
    pub fn add_hint(&mut self, hint: DiagnosticHint) {
        self.hints.push(hint);
    }

    /// Adds a suggested fix.
    pub fn add_fixit(&mut self, fixit: DiagnosticFixIt) {
        self.fixits.push(fixit);
    }

    /// Sets Unicode error details.
    pub fn set_unicode_detail(&mut self, detail: UnicodeDetail) {
        self.unicode = Some(detail);
    }

    /// Returns the diagnostic with Unicode error details.
    pub fn with_unicode_detail(mut self, detail: UnicodeDetail) -> Self {
        self.set_unicode_detail(detail);
        self
    }

    /// Returns a mutable reference to the extension fields.
    pub fn extensions_mut(&mut self) -> &mut Map<String, Value> {
        &mut self.extensions
    }

    /// Replaces all extension fields.
    pub fn set_extensions(&mut self, extensions: Map<String, Value>) {
        self.extensions = extensions;
    }

    /// Merges extension fields.
    pub fn merge_extensions(&mut self, other: &Map<String, Value>) {
        for (key, value) in other {
            self.extensions.insert(key.clone(), value.clone());
        }
    }

    /// Sets the timestamp.
    pub fn set_timestamp(&mut self, timestamp: impl Into<String>) {
        self.timestamp = timestamp.into();
    }

    /// Returns the diagnostic with expected tokens and a human-readable message.
    pub fn set_expected_tokens(mut self, tokens: Vec<String>, humanized: Option<String>) -> Self {
        if tokens.is_empty() {
            self.expected_tokens = vec![EXPECTED_PLACEHOLDER_TOKEN.to_string()];
            self.expected_locale_args = Vec::new();
            self.expected_message_key = Some(PARSE_EXPECTED_EMPTY_KEY.to_string());
            self.expected_humanized = match humanized {
                Some(text) if !text.trim().is_empty() => Some(text),
                _ => Some(EXPECTED_EMPTY_HUMANIZED.to_string()),
            };
            self.expected_alternatives.clear();
        } else {
            self.expected_locale_args = tokens.clone();
            self.expected_tokens = tokens;
            self.expected_message_key = Some(PARSE_EXPECTED_KEY.to_string());
            self.expected_humanized = humanized;
            self.expected_alternatives = self
                .expected_tokens
                .iter()
                .cloned()
                .map(ExpectedToken::custom)
                .collect();
        }
        self.expected_summary = None;
        self
    }

    /// Returns the diagnostic with an expected-token summary applied.
    pub fn apply_expected_summary(mut self, summary: &ExpectedTokensSummary) -> Self {
        self.overwrite_expected_summary(summary);
        self
    }

    /// Returns whether there are expected tokens.
    pub fn has_expected_tokens(&self) -> bool {
        !self.expected_tokens.is_empty()
    }

    /// Returns the expected-token alternatives.
    pub fn expected_alternatives(&self) -> &[ExpectedToken] {
        &self.expected_alternatives
    }

    /// Merges the summary into the existing expected tokens.
    pub fn merge_expected_summary(&mut self, summary: &ExpectedTokensSummary) {
        if summary.alternatives.is_empty() {
            return;
        }
        let mut collector = ExpectedTokenCollector::with_capacity(
            self.expected_alternatives.len() + summary.alternatives.len(),
        );
        if !self.expected_alternatives.is_empty() {
            collector.extend(self.expected_alternatives.clone());
        } else {
            for token in &self.expected_tokens {
                collector.push(ExpectedToken::custom(token.clone()));
            }
        }
        collector.extend(summary.alternatives.clone());
        let merged = collector.summarize();
        self.overwrite_expected_summary(&merged);
    }

    /// Updates the diagnostic fields from the expected-token summary.
    fn overwrite_expected_summary(&mut self, summary: &ExpectedTokensSummary) {
        if summary.has_alternatives() {
            self.expected_locale_args = summary.locale_args.clone();
            self.expected_tokens = summary.tokens();
            self.expected_message_key = summary
                .message_key
                .clone()
                .or_else(|| Some(PARSE_EXPECTED_KEY.to_string()));
            self.expected_humanized = summary.humanized.clone();
            self.expected_alternatives = summary.alternatives.clone();
        } else {
            self.expected_tokens = vec![EXPECTED_PLACEHOLDER_TOKEN.to_string()];
            self.expected_locale_args.clear();
            self.expected_message_key = summary
                .message_key
                .clone()
                .or_else(|| Some(PARSE_EXPECTED_EMPTY_KEY.to_string()));
            self.expected_humanized = Some(
                summary
                    .humanized
                    .clone()
                    .unwrap_or_else(|| EXPECTED_EMPTY_HUMANIZED.to_string()),
            );
            self.expected_alternatives.clear();
        }
        self.expected_summary = Some(summary.clone());
    }

    /// During streaming Pending or Resume, add the default expected-token set from
    /// `ExpectedTokenCollector` even when recovery does not run.
    pub fn ensure_streaming_expected(mut self) -> Self {
        let needs_override = self.expected_tokens.is_empty()
            || (self.expected_tokens.len() == 1
                && self.expected_tokens[0] == EXPECTED_PLACEHOLDER_TOKEN);
        if !needs_override {
            return self;
        }
        let summary = recover::streaming_expression_summary();
        debug_assert!(
            summary.has_alternatives(),
            "streaming_expression_summary should provide alternatives"
        );
        self.overwrite_expected_summary(&summary);
        self
    }

    /// During streaming recovery, replace the expected tokens with the default set
    /// even if the diagnostic already has expected tokens.
    pub fn force_streaming_expected(mut self) -> Self {
        let summary = recover::streaming_expression_summary();
        self.overwrite_expected_summary(&summary);
        self
    }
}

/// A supplementary diagnostic note.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone)]
pub struct DiagnosticNote {
    /// The note label.
    pub label: String,
    /// The note text.
    pub message: String,
    /// The associated span.
    pub span: Option<Span>,
}

impl DiagnosticNote {
    /// Creates a note from a label and message.
    pub fn new(label: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            message: message.into(),
            span: None,
        }
    }

    /// Sets the note span.
    pub fn with_span(mut self, span: Span) -> Self {
        self.span = Some(span);
        self
    }
}

/// Builds diagnostics using the parser_expectation deduplication rules.
///
/// # Examples
///
/// ```
/// # use reml_syntax::diagnostic::{
/// #     DiagnosticBuilder, DiagnosticDomain, DiagnosticSeverity, FrontendDiagnostic,
/// # };
/// let mut builder = DiagnosticBuilder::new();
/// let diag = FrontendDiagnostic::new("example")
///     .with_severity(DiagnosticSeverity::Error)
///     .with_domain(DiagnosticDomain::Parser)
///     .with_code("parser.example");
/// builder.push(diag).expect("push");
/// let items = builder.into_vec();
/// assert_eq!(items.len(), 1);
/// ```
#[derive(Debug)]
pub struct DiagnosticBuilder {
    /// The collected diagnostics.
    diagnostics: Vec<FrontendDiagnostic>,
    /// Index for deduplicating parse.expected diagnostics.
    parse_expected_index: BTreeMap<(u32, u32), usize>,
    /// Whether to merge parse.expected diagnostics.
    merge_parse_expected: bool,
}

impl Default for DiagnosticBuilder {
    fn default() -> Self {
        Self::new()
    }
}

/// Reports missing required diagnostic fields during construction.
/// A diagnostic must include a severity, a domain, and a code.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum DiagnosticBuilderError {
    /// The severity is missing.
    #[error("diagnostic.severity が未設定です（3-6-core-diagnostics-audit.md §1 参照）")]
    MissingSeverity,
    /// The domain is missing.
    #[error("diagnostic.domain が未設定です（3-6-core-diagnostics-audit.md §1 参照）")]
    MissingDomain,
    /// The diagnostic code is missing.
    #[error("diagnostic.code が未設定です（3-6-core-diagnostics-audit.md §1 参照）")]
    MissingCode,
}

impl DiagnosticBuilder {
    /// Creates a builder with default options.
    pub fn new() -> Self {
        Self::with_merge_parse_expected(true)
    }

    /// Creates a builder with parse.expected merging explicitly enabled or disabled.
    pub fn with_merge_parse_expected(merge: bool) -> Self {
        Self {
            diagnostics: Vec::new(),
            parse_expected_index: BTreeMap::new(),
            merge_parse_expected: merge,
        }
    }

    /// Creates a builder with the given initial capacity.
    pub fn with_capacity(capacity: usize) -> Self {
        let mut builder = Self::with_merge_parse_expected(true);
        builder.diagnostics = Vec::with_capacity(capacity);
        builder
    }

    /// Adds a diagnostic.
    pub fn push(&mut self, diagnostic: FrontendDiagnostic) -> Result<(), DiagnosticBuilderError> {
        self.push_internal(diagnostic, false).map(|_| ())
    }

    /// Adds a diagnostic and returns its index.
    pub fn push_with_index(
        &mut self,
        diagnostic: FrontendDiagnostic,
    ) -> Result<usize, DiagnosticBuilderError> {
        self.push_internal(diagnostic, true)
            .map(|index| index.expect("push_with_index must return an index"))
    }

    /// Inserts a diagnostic, applying expected-token deduplication.
    fn push_internal(
        &mut self,
        diagnostic: FrontendDiagnostic,
        wants_index: bool,
    ) -> Result<Option<usize>, DiagnosticBuilderError> {
        let mut diagnostic = diagnostic;
        Self::ensure_fields(&diagnostic)?;
        diagnostic.ensure_id();
        if self.merge_parse_expected {
            if let Some(key) = Self::parse_expected_key(&diagnostic) {
                if let Some(&index) = self.parse_expected_index.get(&key) {
                    self.diagnostics[index] = diagnostic;
                    return Ok(if wants_index { Some(index) } else { None });
                }
                let index = self.diagnostics.len();
                self.diagnostics.push(diagnostic);
                self.parse_expected_index.insert(key, index);
                return Ok(if wants_index { Some(index) } else { None });
            }
        }
        if let Some(key) = Self::parse_expected_key(&diagnostic) {
            if let Some(&index) = self.parse_expected_index.get(&key) {
                self.diagnostics[index] = diagnostic;
                return Ok(if wants_index { Some(index) } else { None });
            }
            let index = self.diagnostics.len();
            self.diagnostics.push(diagnostic);
            self.parse_expected_index.insert(key, index);
            return Ok(if wants_index { Some(index) } else { None });
        }
        let index = self.diagnostics.len();
        self.diagnostics.push(diagnostic);
        Ok(if wants_index { Some(index) } else { None })
    }

    /// Adds a batch of diagnostics.
    pub fn extend<I>(&mut self, diagnostics: I) -> Result<(), DiagnosticBuilderError>
    where
        I: IntoIterator<Item = FrontendDiagnostic>,
    {
        for diagnostic in diagnostics {
            self.push(diagnostic)?;
        }
        Ok(())
    }

    /// Returns the collected diagnostics as a vector.
    pub fn into_vec(self) -> Vec<FrontendDiagnostic> {
        self.diagnostics
    }

    pub(crate) fn as_slice(&self) -> &[FrontendDiagnostic] {
        &self.diagnostics
    }

    /// Merges the expected-token summary into an existing diagnostic.
    pub fn merge_expected_summary_at(&mut self, index: usize, summary: &ExpectedTokensSummary) {
        if let Some(diagnostic) = self.diagnostics.get_mut(index) {
            diagnostic.merge_expected_summary(summary);
        }
    }

    /// Returns the deduplication key for parse.expected diagnostics.
    fn parse_expected_key(diagnostic: &FrontendDiagnostic) -> Option<(u32, u32)> {
        if diagnostic.extensions.contains_key("syntax_insertion") {
            return None;
        }
        match diagnostic.expected_message_key.as_deref()? {
            key if key == PARSE_EXPECTED_KEY || key == PARSE_EXPECTED_EMPTY_KEY => {
                diagnostic.primary_span().map(|span| (span.start, span.end))
            }
            _ => None,
        }
    }

    /// Checks that the diagnostic has all required fields.
    fn ensure_fields(diagnostic: &FrontendDiagnostic) -> Result<(), DiagnosticBuilderError> {
        if diagnostic.severity.is_none() {
            return Err(DiagnosticBuilderError::MissingSeverity);
        }
        if diagnostic.domain.is_none() {
            return Err(DiagnosticBuilderError::MissingDomain);
        }
        if diagnostic.code.is_none() && diagnostic.codes.is_empty() {
            return Err(DiagnosticBuilderError::MissingCode);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        is_plugin_input_diagnostic_code, is_runtime_plugin_diagnostic_code,
        plugin_diagnostic_layer, validate_fixit_set_for_target, DiagnosticBuilder,
        DiagnosticDomain, DiagnosticFixIt, DiagnosticSeverity, FixItTarget, FixItValidationError,
        FrontendDiagnostic, PluginDiagnosticLayer, PARSE_EXPECTED_KEY,
        PLUGIN_INPUT_FLAG_RESERVED_CODE, PLUGIN_INPUT_RESERVED_CODES,
        RUNTIME_PLUGIN_RESERVED_CODES,
    };
    use crate::span::Span;

    fn parser_diag(label: &str) -> FrontendDiagnostic {
        FrontendDiagnostic::new(label)
            .with_severity(DiagnosticSeverity::Error)
            .with_domain(DiagnosticDomain::Parser)
            .with_code("parser.test")
    }

    #[test]
    fn builder_merges_parse_expected_with_same_span() {
        let mut builder = DiagnosticBuilder::new();

        let mut first = parser_diag("first").with_span(Span::new(10, 20));
        first.expected_message_key = Some(PARSE_EXPECTED_KEY.to_string());
        first.expected_tokens = vec!["fn".to_string()];
        builder.push(first).expect("first diagnostic");

        let mut second = parser_diag("second").with_span(Span::new(10, 20));
        second.expected_message_key = Some(PARSE_EXPECTED_KEY.to_string());
        second.expected_tokens = vec!["let".to_string()];
        builder.push(second).expect("second diagnostic");

        let diags = builder.into_vec();
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].message, "second");
        assert_eq!(diags[0].expected_tokens, vec!["let".to_string()]);
    }

    #[test]
    fn builder_keeps_distinct_keys_or_spans() {
        let mut builder = DiagnosticBuilder::new();

        let mut expected = parser_diag("expected").with_span(Span::new(0, 5));
        expected.expected_message_key = Some(PARSE_EXPECTED_KEY.to_string());
        builder.push(expected).expect("expected diagnostic");

        builder
            .push(parser_diag("other"))
            .expect("other diagnostic");

        let mut different_span = parser_diag("expected-other").with_span(Span::new(6, 10));
        different_span.expected_message_key = Some(PARSE_EXPECTED_KEY.to_string());
        builder.push(different_span).expect("different span");

        let diags = builder.into_vec();
        assert_eq!(diags.len(), 3);
    }

    #[test]
    fn ensure_streaming_expected_populates_tokens() {
        let diag = parser_diag("streaming").ensure_streaming_expected();
        assert!(
            !diag.expected_tokens.is_empty(),
            "streaming_expected should supply non-empty tokens"
        );
        assert_eq!(
            diag.expected_message_key.as_deref(),
            Some(PARSE_EXPECTED_KEY)
        );
    }

    #[test]
    fn plugin_input_namespace_does_not_overlap_runtime_plugin_namespace() {
        assert!(is_plugin_input_diagnostic_code(
            PLUGIN_INPUT_FLAG_RESERVED_CODE
        ));
        assert!(!is_runtime_plugin_diagnostic_code(
            PLUGIN_INPUT_FLAG_RESERVED_CODE
        ));
        assert!(is_runtime_plugin_diagnostic_code(
            "runtime.plugin.verify_failed"
        ));
        assert!(!is_plugin_input_diagnostic_code(
            "runtime.plugin.verify_failed"
        ));
    }

    #[test]
    fn plugin_reserved_codes_are_layered_without_collision() {
        for code in PLUGIN_INPUT_RESERVED_CODES {
            assert_eq!(
                plugin_diagnostic_layer(code),
                PluginDiagnosticLayer::FrontendInput
            );
            assert!(
                !RUNTIME_PLUGIN_RESERVED_CODES.contains(code),
                "input/runtime 予約コードが衝突しています: {code}"
            );
        }
        for code in RUNTIME_PLUGIN_RESERVED_CODES {
            assert_eq!(
                plugin_diagnostic_layer(code),
                PluginDiagnosticLayer::RuntimeDecision
            );
            assert!(
                !PLUGIN_INPUT_RESERVED_CODES.contains(code),
                "runtime/input 予約コードが衝突しています: {code}"
            );
        }
    }

    #[test]
    fn fixit_validation_rejects_stale_document_version() {
        let fixit = DiagnosticFixIt::replace(Span::new(0, 1), "x");
        let error = fixit
            .validate_for_target(
                "file:///same.reml",
                3,
                FixItTarget {
                    source_id: "file:///same.reml",
                    version: 4,
                    source: "a",
                },
            )
            .expect_err("stale fix-it must be rejected");
        assert!(matches!(
            error,
            FixItValidationError::VersionMismatch {
                producer: 3,
                target: 4
            }
        ));
    }

    #[test]
    fn fixit_validation_rejects_cross_source_and_invalid_utf8_boundary() {
        let fixit = DiagnosticFixIt::delete(Span::new(1, 2));
        let cross_source = fixit
            .validate_for_target(
                "file:///producer.reml",
                1,
                FixItTarget {
                    source_id: "file:///target.reml",
                    version: 1,
                    source: "é",
                },
            )
            .expect_err("cross-source fix-it must be rejected");
        assert!(matches!(
            cross_source,
            FixItValidationError::SourceMismatch { .. }
        ));

        let invalid_boundary = fixit
            .validate_for_target(
                "file:///same.reml",
                1,
                FixItTarget {
                    source_id: "file:///same.reml",
                    version: 1,
                    source: "é",
                },
            )
            .expect_err("mid-codepoint fix-it must be rejected");
        assert!(matches!(
            invalid_boundary,
            FixItValidationError::InvalidUtf8Boundary { .. }
        ));
    }

    #[test]
    fn fixit_set_accepts_disjoint_edits_and_rejects_overlap() {
        let target = FixItTarget {
            source_id: "file:///same.reml",
            version: 1,
            source: "abcd",
        };
        let disjoint = [
            DiagnosticFixIt::replace(Span::new(0, 1), "A"),
            DiagnosticFixIt::delete(Span::new(2, 3)),
        ];
        assert_eq!(
            validate_fixit_set_for_target(&disjoint, target.source_id, 1, target)
                .expect("disjoint fix-its")
                .len(),
            2
        );

        let overlapping = [
            DiagnosticFixIt::replace(Span::new(0, 2), "A"),
            DiagnosticFixIt::delete(Span::new(1, 3)),
        ];
        assert!(matches!(
            validate_fixit_set_for_target(&overlapping, target.source_id, 1, target),
            Err(FixItValidationError::Overlap { .. })
        ));
    }
}
