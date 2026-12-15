//! Construction API for `std.errors.diagnostic`.

use super::system_api::{apply_catalog_template, resolve_catalog};
use crate::audit::AuditEnvelope;
use crate::parse::{InputPosition, ParseError, ParseFixIt, Span};
use crate::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic};
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::PathBuf;

pub use crate::availability::{
    denied, require, unavailable, unsupported, AvailabilityError, CapabilityInfo, DenialReason,
    ProfileId, UnavailableReason,
};

pub type Uuid = String;
pub type Hint = String;
pub type Severity = DiagnosticSeverity;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RedactionPolicy {
    None,
    Secrets,
    Strict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticStyle {
    Human,
    Compact,
    Json,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiagnosticDomain {
    Parser,
    Effect,
    Runtime,
    Time,
    Text,
    Template,
    Io,
    Path,
    Net,
    Config,
    Data,
    Type,
    Target,
    Bridge,
}

impl DiagnosticDomain {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Parser => "parser",
            Self::Effect => "effect",
            Self::Runtime => "runtime",
            Self::Time => "time",
            Self::Text => "text",
            Self::Template => "template",
            Self::Io => "io",
            Self::Path => "path",
            Self::Net => "net",
            Self::Config => "config",
            Self::Data => "data",
            Self::Type => "type",
            Self::Target => "target",
            Self::Bridge => "bridge",
        }
    }

    pub fn from_label(value: &str) -> Option<Self> {
        match value {
            "parser" => Some(Self::Parser),
            "effect" | "effects" => Some(Self::Effect),
            "runtime" => Some(Self::Runtime),
            "time" => Some(Self::Time),
            "text" => Some(Self::Text),
            "template" => Some(Self::Template),
            "io" => Some(Self::Io),
            "path" => Some(Self::Path),
            "net" | "network" => Some(Self::Net),
            "config" => Some(Self::Config),
            "data" => Some(Self::Data),
            "type" => Some(Self::Type),
            "target" => Some(Self::Target),
            "bridge" | "ffi" => Some(Self::Bridge),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SeverityHint {
    Rollback,
    Retry,
    Ignore,
    Escalate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Recoverability {
    Recoverable,
    Fatal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpanLabel {
    pub span: Span,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticNote {
    pub label: String,
    pub message: String,
    pub span: Option<Span>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Location {
    pub file: PathBuf,
    pub line: i64,
    pub column: i64,
    pub end_line: i64,
    pub end_column: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceFrame {
    pub label: Option<String>,
    pub span: Span,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum FixIt {
    Insert { span: Span, text: String },
    Replace { span: Span, text: String },
    Delete { span: Span },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StructuredHint {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub span: Option<Location>,
    pub payload: Option<Value>,
    pub actions: Vec<FixIt>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExpectedToken {
    pub kind: String,
    pub label: String,
    pub token: String,
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExpectationSummary {
    pub message: Option<String>,
    pub expected_tokens: Vec<ExpectedToken>,
}

/// Canonical 23-field runtime representation of `std.errors.diagnostic.Diagnostic`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Diagnostic {
    pub schema_version: String,
    pub id: Option<Uuid>,
    pub message: String,
    pub severity: Severity,
    pub severity_hint: Option<SeverityHint>,
    pub domain: Option<DiagnosticDomain>,
    pub source_dsl: Option<String>,
    pub code: Option<String>,
    pub codes: Vec<String>,
    pub primary: Span,
    pub location: Option<Location>,
    pub span_trace: Vec<TraceFrame>,
    pub secondary: Vec<SpanLabel>,
    pub notes: Vec<DiagnosticNote>,
    pub hints: Vec<Hint>,
    pub structured_hints: Vec<StructuredHint>,
    pub fixits: Vec<FixIt>,
    pub expected: Option<ExpectationSummary>,
    pub recoverability: Recoverability,
    pub extensions: Map<String, Value>,
    pub audit_metadata: Map<String, Value>,
    pub audit: AuditEnvelope,
    pub timestamp: Timestamp,
}

fn empty_span() -> Span {
    let position = InputPosition {
        byte: 0,
        line: 1,
        column: 1,
    };
    Span::new(position, position)
}

impl From<GuardDiagnostic> for Diagnostic {
    fn from(guard: GuardDiagnostic) -> Self {
        let mut extensions = guard.extensions;
        let domain = DiagnosticDomain::from_label(guard.domain);
        if domain.is_none() {
            extensions.insert(
                "legacy_domain".into(),
                Value::String(guard.domain.to_string()),
            );
        }
        let code = guard.code.to_string();
        Self {
            schema_version: "4.0.0".into(),
            id: None,
            message: guard.message,
            severity: guard.severity,
            severity_hint: None,
            domain,
            source_dsl: None,
            code: Some(code.clone()),
            codes: vec![code],
            primary: empty_span(),
            location: None,
            span_trace: Vec::new(),
            secondary: Vec::new(),
            notes: guard
                .notes
                .into_iter()
                .map(|note| DiagnosticNote {
                    label: "legacy".into(),
                    message: note.message,
                    span: None,
                })
                .collect(),
            hints: Vec::new(),
            structured_hints: Vec::new(),
            fixits: Vec::new(),
            expected: None,
            recoverability: Recoverability::Fatal,
            extensions,
            audit_metadata: guard.audit_metadata,
            audit: AuditEnvelope::new(),
            timestamp: Timestamp::unix_epoch(),
        }
    }
}

pub fn diagnostic(message: impl Into<String>) -> DiagnosticBuilder {
    DiagnosticBuilder::new(message)
}

/// Canonical owned 23-field projection for `Str: IntoDiagnostic<Str>`.
pub fn from_str(message: impl Into<String>) -> Diagnostic {
    let mut diagnostic = DiagnosticBuilder::new(message).finish();
    diagnostic.domain = None;
    diagnostic.code = Some("errors.message".into());
    diagnostic.codes.clear();
    diagnostic
}

pub fn redact(mut diagnostic: Diagnostic, policy: RedactionPolicy) -> Diagnostic {
    match policy {
        RedactionPolicy::None => diagnostic,
        RedactionPolicy::Secrets => {
            diagnostic.source_dsl = None;
            diagnostic.location = None;
            diagnostic.audit_metadata.clear();
            diagnostic
                .extensions
                .insert("privacy.redacted".into(), Value::Bool(true));
            diagnostic
        }
        RedactionPolicy::Strict => {
            diagnostic.message = "[redacted]".into();
            diagnostic.source_dsl = None;
            diagnostic.location = None;
            diagnostic.notes.clear();
            diagnostic.hints.clear();
            diagnostic.structured_hints.clear();
            diagnostic.extensions.clear();
            diagnostic.audit_metadata.clear();
            diagnostic
                .extensions
                .insert("privacy.redacted".into(), Value::Bool(true));
            diagnostic
        }
    }
}

pub fn render(diagnostic: &Diagnostic, style: DiagnosticStyle) -> String {
    match style {
        DiagnosticStyle::Json => serde_json::to_string(diagnostic)
            .unwrap_or_else(|_| "{\"code\":\"diagnostic.render.failed\"}".into()),
        DiagnosticStyle::Compact => format!(
            "{}: {}",
            diagnostic.code.as_deref().unwrap_or("diagnostic"),
            diagnostic.message
        ),
        DiagnosticStyle::Human => {
            let severity = format!("{:?}", diagnostic.severity).to_lowercase();
            let domain = diagnostic
                .domain
                .map(DiagnosticDomain::as_str)
                .unwrap_or("general");
            format!("[{severity}/{domain}] {}", diagnostic.message)
        }
    }
}

pub fn with_cause(mut diagnostic: Diagnostic, cause: Diagnostic) -> Diagnostic {
    diagnostic.extensions.insert(
        "cause".into(),
        serde_json::to_value(cause).unwrap_or_else(
            |_| serde_json::json!({"code": "diagnostic.cause.serialization_failed"}),
        ),
    );
    diagnostic
}

/// Uniquely owned diagnostic builder that cannot be copied.
#[derive(Debug)]
pub struct DiagnosticBuilder {
    diagnostic: Diagnostic,
}

impl DiagnosticBuilder {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            diagnostic: Diagnostic {
                schema_version: "4.0.0".into(),
                id: None,
                message: message.into(),
                severity: Severity::Error,
                severity_hint: None,
                domain: Some(DiagnosticDomain::Runtime),
                source_dsl: None,
                code: None,
                codes: Vec::new(),
                primary: empty_span(),
                location: None,
                span_trace: Vec::new(),
                secondary: Vec::new(),
                notes: Vec::new(),
                hints: Vec::new(),
                structured_hints: Vec::new(),
                fixits: Vec::new(),
                expected: None,
                recoverability: Recoverability::Fatal,
                extensions: Map::new(),
                audit_metadata: Map::new(),
                audit: AuditEnvelope::new(),
                timestamp: Timestamp::unix_epoch(),
            },
        }
    }

    pub fn with_code(mut self, code: impl Into<String>) -> Self {
        let code = code.into();
        self.diagnostic.code = Some(code.clone());
        if !self.diagnostic.codes.contains(&code) {
            self.diagnostic.codes.push(code);
        }
        self
    }

    pub fn with_catalog_code(mut self, catalog_name: &str, code: &str) -> Self {
        self = self.with_code(code);
        if let Some(template) = resolve_catalog(catalog_name, code) {
            self.diagnostic = apply_catalog_template(self.diagnostic, &template);
        }
        self
    }

    pub fn with_domain(mut self, domain: DiagnosticDomain) -> Self {
        self.diagnostic.domain = Some(domain);
        self
    }

    pub fn with_severity(mut self, severity: Severity) -> Self {
        self.diagnostic.severity = severity;
        self
    }

    pub fn with_span(mut self, span: Span) -> Self {
        self.diagnostic.primary = span;
        self
    }

    pub fn add_hint(mut self, hint: impl Into<String>) -> Self {
        self.diagnostic.hints.push(hint.into());
        self
    }

    pub fn add_note(mut self, note: impl Into<String>) -> Self {
        self.diagnostic.notes.push(DiagnosticNote {
            label: "note".into(),
            message: note.into(),
            span: None,
        });
        self
    }

    pub fn with_extension(mut self, key: impl Into<String>, value: Value) -> Self {
        self.diagnostic.extensions.insert(key.into(), value);
        self
    }

    pub fn with_audit_metadata(mut self, key: impl Into<String>, value: Value) -> Self {
        self.diagnostic.audit_metadata.insert(key.into(), value);
        self
    }

    pub fn attach_audit(mut self, audit: AuditEnvelope) -> Self {
        self.diagnostic
            .audit_metadata
            .extend(audit.metadata.clone());
        self.diagnostic.audit = audit;
        self
    }

    pub fn finish(self) -> Diagnostic {
        self.diagnostic
    }
}

/// Projects a parse error to the canonical diagnostic without losing information.
pub fn from_parse_error(error: &ParseError) -> Diagnostic {
    let position = error.position;
    let primary = Span::new(position, position);
    let code = error.code.unwrap_or("parser.error").to_string();
    let expected_tokens = error
        .expected_tokens
        .iter()
        .map(|token| ExpectedToken {
            kind: "token".into(),
            label: token.clone(),
            token: token.clone(),
            hint: None,
        })
        .collect::<Vec<_>>();
    let fixits = error
        .fixits
        .iter()
        .map(|fixit| match fixit {
            ParseFixIt::InsertToken { token } => FixIt::Insert {
                span: primary.clone(),
                text: token.clone(),
            },
        })
        .collect();
    Diagnostic {
        schema_version: "4.0.0".into(),
        id: None,
        message: error.message.clone(),
        severity: Severity::Error,
        severity_hint: None,
        domain: Some(DiagnosticDomain::Parser),
        source_dsl: error.source_dsl.clone(),
        code: Some(code.clone()),
        codes: vec![code],
        primary,
        location: None,
        span_trace: Vec::new(),
        secondary: Vec::new(),
        notes: error
            .notes
            .iter()
            .map(|message| DiagnosticNote {
                label: "parse".into(),
                message: message.clone(),
                span: None,
            })
            .collect(),
        hints: Vec::new(),
        structured_hints: Vec::new(),
        fixits,
        expected: (!expected_tokens.is_empty()).then_some(ExpectationSummary {
            message: None,
            expected_tokens,
        }),
        recoverability: if error.recover.is_some() {
            Recoverability::Recoverable
        } else {
            Recoverability::Fatal
        },
        extensions: error.extensions.clone(),
        audit_metadata: Map::new(),
        audit: AuditEnvelope::new(),
        timestamp: Timestamp::unix_epoch(),
    }
}

pub fn from_parse_errors(errors: &[ParseError]) -> Vec<Diagnostic> {
    errors.iter().map(from_parse_error).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::ensure::DiagnosticNote as GuardNote;
    use serde_json::json;

    #[test]
    fn public_diagnostic_23_field_record_roundtrips_without_shape_loss() {
        let span = Span::new(
            InputPosition {
                byte: 2,
                line: 3,
                column: 4,
            },
            InputPosition {
                byte: 5,
                line: 3,
                column: 7,
            },
        );
        let mut diagnostic = diagnostic("roundtrip")
            .with_code("parser.syntax.roundtrip")
            .with_domain(DiagnosticDomain::Parser)
            .with_span(span.clone())
            .add_hint("expected identifier")
            .finish();
        diagnostic.id = Some("123e4567-e89b-12d3-a456-426614174000".into());
        diagnostic.severity_hint = Some(SeverityHint::Retry);
        diagnostic.source_dsl = Some("sql".into());
        diagnostic.location = Some(Location {
            file: PathBuf::from("input.reml"),
            line: 3,
            column: 4,
            end_line: 3,
            end_column: 7,
        });
        diagnostic.span_trace.push(TraceFrame {
            label: Some("embedded".into()),
            span: span.clone(),
        });
        diagnostic.secondary.push(SpanLabel {
            span: span.clone(),
            message: Some("related".into()),
        });
        diagnostic.notes.push(DiagnosticNote {
            label: "note".into(),
            message: "details".into(),
            span: Some(span.clone()),
        });
        diagnostic.fixits.push(FixIt::Replace {
            span: span.clone(),
            text: "name".into(),
        });
        diagnostic.structured_hints.push(StructuredHint {
            id: "rename".into(),
            title: "Rename".into(),
            kind: "quickfix".into(),
            span: diagnostic.location.clone(),
            payload: Some(json!({"replacement": "name"})),
            actions: diagnostic.fixits.clone(),
        });
        diagnostic.expected = Some(ExpectationSummary {
            message: Some("identifier required".into()),
            expected_tokens: vec![ExpectedToken {
                kind: "identifier".into(),
                label: "name".into(),
                token: "IDENT".into(),
                hint: Some("use snake_case".into()),
            }],
        });
        diagnostic.recoverability = Recoverability::Recoverable;
        diagnostic.extensions.insert("phase".into(), json!("parse"));
        diagnostic
            .audit_metadata
            .insert("trace_id".into(), json!("trace-1"));

        let encoded = serde_json::to_value(&diagnostic).expect("serialize Diagnostic");
        assert_eq!(encoded.as_object().map(Map::len), Some(23));
        assert_eq!(encoded["severity"], "error");
        assert_eq!(encoded["domain"], "parser");
        assert_eq!(encoded["severity_hint"], "retry");
        assert_eq!(encoded["recoverability"], "recoverable");
        assert_eq!(encoded["fixits"][0]["kind"], "replace");

        let decoded: Diagnostic = serde_json::from_value(encoded).expect("deserialize Diagnostic");
        assert_eq!(decoded.id, diagnostic.id);
        assert_eq!(decoded.primary, diagnostic.primary);
        assert_eq!(decoded.code, diagnostic.code);
        assert_eq!(decoded.codes, diagnostic.codes);
        assert_eq!(decoded.hints, diagnostic.hints);
        assert_eq!(decoded.fixits.len(), 1);
        assert_eq!(decoded.structured_hints.len(), 1);
        assert_eq!(
            decoded
                .expected
                .as_ref()
                .map(|summary| summary.expected_tokens.len()),
            Some(1)
        );
        assert_eq!(decoded.timestamp, diagnostic.timestamp);
    }

    #[test]
    fn compact_guard_projection_preserves_unknown_domain_as_extension() {
        let guard = GuardDiagnostic {
            code: "legacy.code",
            domain: "legacy-plugin",
            severity: Severity::Warning,
            message: "legacy".into(),
            notes: vec![GuardNote::plain("kept")],
            extensions: Map::new(),
            audit_metadata: Map::new(),
        };
        let public = Diagnostic::from(guard);
        assert_eq!(public.domain, None);
        assert_eq!(public.code.as_deref(), Some("legacy.code"));
        assert_eq!(public.notes[0].message, "kept");
        assert_eq!(public.extensions["legacy_domain"], "legacy-plugin");
    }

    #[test]
    fn p30_021_from_str_returns_an_owned_23_field_diagnostic() {
        let source = String::from("owned diagnostic message");
        let diagnostic = from_str(source.clone());
        drop(source);

        let encoded = serde_json::to_value(&diagnostic).expect("serialize Diagnostic");
        assert_eq!(encoded.as_object().map(Map::len), Some(23));
        assert_eq!(diagnostic.schema_version, "4.0.0");
        assert_eq!(diagnostic.message, "owned diagnostic message");
        assert_eq!(diagnostic.severity, Severity::Error);
        assert_eq!(diagnostic.domain, None);
        assert_eq!(diagnostic.code.as_deref(), Some("errors.message"));
        assert!(diagnostic.codes.is_empty());
        assert_eq!(diagnostic.recoverability, Recoverability::Fatal);
        assert_eq!(diagnostic.timestamp, Timestamp::unix_epoch());
    }

    #[test]
    fn p50_error_availability_distinguishes_three_states_using_only_the_registry() {
        let denied = denied("secret.read", DenialReason::PolicyDenied);
        assert_eq!(denied.code, "availability.denied");
        assert_eq!(denied.denial_reason, Some(DenialReason::PolicyDenied));
        let unavailable = require("definitely.missing.capability").unwrap_err();
        assert_eq!(unavailable.code, "availability.unavailable");
        assert_eq!(
            unavailable.unavailable_reason,
            Some(UnavailableReason::ProviderMissing)
        );
        let supported = require("io.fs.read").expect("builtin capability");
        assert_eq!(supported.id, "io.fs.read");
        assert_eq!(supported.profile, "native");
    }

    #[test]
    fn p50_diagnostic_conversion_preserves_structure_and_redaction_deterministically() {
        let cause = from_str("root cause");
        let diagnostic = with_cause(from_str("outer"), cause);
        assert_eq!(diagnostic.extensions["cause"]["message"], "root cause");
        assert_eq!(
            render(&diagnostic, DiagnosticStyle::Compact),
            "errors.message: outer"
        );
        let strict = redact(diagnostic, RedactionPolicy::Strict);
        assert_eq!(strict.message, "[redacted]");
        assert_eq!(strict.extensions["privacy.redacted"], true);
        assert_eq!(
            serde_json::from_str::<Value>(&render(&strict, DiagnosticStyle::Json))
                .expect("json diagnostic")["message"],
            "[redacted]"
        );
    }
}
