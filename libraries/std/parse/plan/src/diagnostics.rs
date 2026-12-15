//! Diagnostic serialization, lexer projection, and human-readable output, independent of evaluation state and host execution.

use crate::{lexer_engine, PlanValue};
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use smallvec::SmallVec;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ByteSpan {
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticSeverity {
    #[default]
    Error,
    Warning,
    Info,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticCause {
    Lexical,
    #[default]
    Syntactic,
    Resource,
    Contract,
    Callback,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SecondarySpan {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    pub span: ByteSpan,
    pub label: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MachineFix {
    pub span: ByteSpan,
    pub replacement: String,
    pub applicable: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RecoveryAction {
    Default { value: PlanValue },
    Insert { token: String },
    Delete { span: ByteSpan },
    Skip { span: ByteSpan, until: Arc<str> },
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct PlanDiagnostic {
    pub code: Cow<'static, str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default)]
    pub severity: DiagnosticSeverity,
    #[serde(default)]
    pub cause: DiagnosticCause,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unexpected: Option<String>,
    #[serde(default, skip_serializing_if = "SmallVec::is_empty")]
    pub expected: SmallVec<[Cow<'static, str>; 1]>,
    #[serde(default, skip_serializing_if = "SmallVec::is_empty")]
    pub context: SmallVec<[Arc<str>; 1]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secondary_spans: Vec<SecondarySpan>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub primary_span: Option<ByteSpan>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<RecoveryAction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: BTreeMap<String, JsonValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<MachineFix>,
}

impl PlanDiagnostic {
    pub(super) fn expected(expected: impl Into<Cow<'static, str>>, offset: usize) -> Self {
        Self::expected_set(SmallVec::from_buf([expected.into()]), offset)
    }

    /// テキストの失敗位置から次のUnicodeスカラ値までを診断範囲とする。
    pub fn expected_text(
        remaining: &str,
        offset: usize,
        expected: impl IntoIterator<Item = impl Into<Cow<'static, str>>>,
    ) -> Self {
        let mut diagnostic =
            Self::expected_set(expected.into_iter().map(Into::into).collect(), offset);
        let unexpected = remaining.chars().next();
        diagnostic.primary_span = Some(ByteSpan {
            start: offset,
            end: offset + unexpected.map_or(0, char::len_utf8),
        });
        diagnostic.unexpected =
            Some(unexpected.map_or_else(|| "<eof>".into(), |ch| ch.to_string()));
        diagnostic
    }

    fn expected_set(expected: SmallVec<[Cow<'static, str>; 1]>, offset: usize) -> Self {
        Self {
            code: "parse.expected".into(),
            message: None,
            severity: DiagnosticSeverity::Error,
            cause: DiagnosticCause::Syntactic,
            unexpected: None,
            expected,
            context: SmallVec::new(),
            secondary_spans: Vec::new(),
            primary_span: Some(ByteSpan {
                start: offset,
                end: offset,
            }),
            action: None,
            stage: None,
            notes: Vec::new(),
            extensions: BTreeMap::new(),
            fix: None,
        }
    }

    pub(super) fn verification(code: impl Into<String>) -> Self {
        Self {
            code: Cow::Owned(code.into()),
            message: None,
            severity: DiagnosticSeverity::Error,
            cause: DiagnosticCause::Contract,
            unexpected: None,
            expected: SmallVec::new(),
            context: SmallVec::new(),
            secondary_spans: Vec::new(),
            primary_span: None,
            action: None,
            stage: Some("verification".into()),
            notes: Vec::new(),
            extensions: BTreeMap::new(),
            fix: None,
        }
    }

    pub(super) fn resource(code: impl Into<String>, offset: usize) -> Self {
        Self {
            code: Cow::Owned(code.into()),
            message: None,
            severity: DiagnosticSeverity::Error,
            cause: DiagnosticCause::Resource,
            unexpected: None,
            expected: SmallVec::new(),
            context: SmallVec::new(),
            secondary_spans: Vec::new(),
            primary_span: Some(ByteSpan {
                start: offset,
                end: offset,
            }),
            action: None,
            stage: Some("execution".into()),
            notes: Vec::new(),
            extensions: BTreeMap::new(),
            fix: None,
        }
    }
}

pub fn lexical_diagnostics(output: &lexer_engine::LexerOutput) -> Vec<PlanDiagnostic> {
    output
        .diagnostics
        .iter()
        .map(|diagnostic| lexical_diagnostic(output.source(), diagnostic))
        .collect()
}

/// Stable human-readable renderer based on the same structured data as the JSON envelope.
pub fn render_diagnostics_human(diagnostics: &[PlanDiagnostic]) -> String {
    diagnostics
        .iter()
        .map(diagnostic_line)
        .collect::<Vec<_>>()
        .join("\n")
}

fn lexical_diagnostic(source: &str, diagnostic: &crate::lexer::LexerDiagnostic) -> PlanDiagnostic {
    let primary_span = diagnostic.span.as_ref().map(|span| ByteSpan {
        start: span.start.byte,
        end: span.end.byte,
    });
    let unexpected = primary_span.as_ref().and_then(|span| {
        source
            .get(span.start..span.end)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    });
    let mut context = SmallVec::new();
    if let Some(mode) = &diagnostic.mode {
        context.push(format!("mode:{mode}").into());
    }
    if let Some(rule) = &diagnostic.rule {
        context.push(format!("rule:{rule}").into());
    }
    let notes = diagnostic
        .related_rule
        .iter()
        .map(|rule| format!("related rule: {rule}"))
        .collect();
    PlanDiagnostic {
        code: Cow::Owned(diagnostic.code.clone()),
        message: None,
        severity: DiagnosticSeverity::Error,
        cause: DiagnosticCause::Lexical,
        unexpected,
        expected: SmallVec::new(),
        context,
        secondary_spans: Vec::new(),
        primary_span,
        action: None,
        stage: Some("lexer".into()),
        notes,
        extensions: BTreeMap::new(),
        fix: None,
    }
}

fn diagnostic_header(
    severity: DiagnosticSeverity,
    code: &str,
    primary_span: Option<&ByteSpan>,
) -> String {
    let severity = match severity {
        DiagnosticSeverity::Error => "error",
        DiagnosticSeverity::Warning => "warning",
        DiagnosticSeverity::Info => "info",
    };
    let span = primary_span
        .map(|span| format!("{}..{}", span.start, span.end))
        .unwrap_or_else(|| "-".into());
    format!("{severity}[{}] at {span}", code)
}

fn append_detail(line: &mut String, message: Option<&str>, unexpected: Option<&str>) {
    if let Some(message) = message {
        line.push_str(": ");
        line.push_str(message);
    } else if let Some(unexpected) = unexpected {
        line.push_str(&format!(": unexpected {unexpected:?}"));
    }
}

fn append_expected(line: &mut String, expected: &SmallVec<[Cow<'static, str>; 1]>) {
    if !expected.is_empty() {
        line.push_str("; expected ");
        line.push_str(&expected.iter().cloned().collect::<Vec<_>>().join(", "));
    }
}

fn append_context(line: &mut String, context: &[Arc<str>]) {
    if !context.is_empty() {
        line.push_str("; in ");
        line.push_str(&context.join(" > "));
    }
}

fn diagnostic_line(diagnostic: &PlanDiagnostic) -> String {
    let mut line = diagnostic_header(
        diagnostic.severity,
        &diagnostic.code,
        diagnostic.primary_span.as_ref(),
    );
    append_detail(
        &mut line,
        diagnostic.message.as_deref(),
        diagnostic.unexpected.as_deref(),
    );
    append_expected(&mut line, &diagnostic.expected);
    append_context(&mut line, &diagnostic.context);
    line
}

#[cfg(test)]
#[path = "diagnostics_tests.rs"]
mod tests;
