//! Formats frontend diagnostics as JSON.
//!
//! Converts diagnostic records to schema-compliant JSON for the UI and CLI.

use reml_text_core::span_highlight::{span_highlight, SpanHighlight};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::path::Path;

use super::{
    DiagnosticFixIt, DiagnosticHint, DiagnosticNote, DiagnosticSpanLabel, ExpectedToken,
    ExpectedTokensSummary, FrontendDiagnostic,
};
use crate::span::Span;
use crate::streaming::TraceFrame;

/// Lightweight index of source lines and columns.
///
/// # Examples
///
/// ```
/// # use reml_syntax::diagnostic::json::LineIndex;
/// let index = LineIndex::new("a\nbc");
/// assert_eq!(index.line_col(2), (2, 1));
/// ```
#[derive(Debug, Clone)]
pub struct LineIndex {
    /// Byte offsets of line starts.
    starts: Vec<usize>,
    /// The source length.
    len: usize,
}

impl LineIndex {
    /// Indexes the start of each line.
    pub fn new(source: &str) -> Self {
        let starts = std::iter::once(0)
            .chain(reml_text_core::line_breaks(source).map(|newline| newline.end))
            .collect();
        Self {
            starts,
            len: source.len(),
        }
    }

    /// 0始まりの行番号から行頭のバイト位置を求める。
    pub fn line_start(&self, line: usize) -> Option<usize> {
        self.starts.get(line).copied()
    }

    /// 改行直前のバイト位置を求める。
    pub fn line_end(&self, source: &str, line: usize) -> Option<usize> {
        let start = self.line_start(line)?;
        let end = self.line_start(line + 1).unwrap_or(self.len);
        let segment = source.get(start..end)?;
        let content = segment
            .strip_suffix("\r\n")
            .or_else(|| segment.strip_suffix(['\r', '\n']))
            .unwrap_or(segment);
        Some(start + content.len())
    }

    /// Returns the one-based line and column for a byte offset.
    pub fn line_col(&self, offset: usize) -> (u32, u32) {
        let clamped = offset.min(self.len);
        let idx = match self.starts.binary_search(&clamped) {
            Ok(pos) => pos,
            Err(pos) => pos.saturating_sub(1),
        };
        let line_start = self.starts[idx];
        (
            idx as u32 + 1,
            (clamped.saturating_sub(line_start)) as u32 + 1,
        )
    }

    pub fn utf16_column(&self, source: &str, line: usize, column: usize) -> Option<u32> {
        let start = self.line_start(line)?;
        let end = start
            .saturating_add(column)
            .min(self.line_end(source, line)?);
        u32::try_from(source.get(start..end)?.encode_utf16().count()).ok()
    }
}

/// UTF-16位置を元ソースのバイト位置に変換する。
pub fn source_utf8_offset(source: &str, line: u32, column: u32) -> Option<usize> {
    let range = reml_text_core::line_content_ranges(source).nth(line as usize)?;
    let mut remaining = column as usize;
    for (offset, ch) in source[range.clone()].char_indices() {
        if remaining == 0 {
            return Some(range.start + offset);
        }
        remaining = remaining.checked_sub(ch.len_utf16())?;
    }
    (remaining == 0).then_some(range.end)
}

/// Inputs for converting a frontend diagnostic to JSON.
///
/// Bundles the diagnostic and related information for `build_frontend_diagnostic`.
pub struct FrontendDiagnosticPayload<'a> {
    /// The diagnostic.
    pub diag: &'a FrontendDiagnostic,
    /// The timestamp to emit.
    pub timestamp: &'a str,
    /// The domain label.
    pub domain_label: &'a str,
    /// The line and column index.
    pub line_index: &'a LineIndex,
    /// The input path.
    pub input_path: &'a Path,
    /// The entire source text.
    pub source: &'a str,
    /// The LSP document version, absent for CLI input.
    pub source_version: Option<i64>,
    /// The extension fields.
    pub extensions: Map<String, Value>,
    /// The audit metadata.
    pub audit_metadata: Map<String, Value>,
    /// The audit envelope as JSON.
    pub audit: Value,
    /// The recoverability label.
    pub recoverability: &'a str,
    /// The expected field as JSON.
    pub expected: Value,
    /// The schema version.
    pub schema_version: &'a str,
}

/// Builds a schema-compliant JSON object from a frontend diagnostic.
///
/// # Examples
///
/// ```
/// # use reml_syntax::diagnostic::json::{build_frontend_diagnostic, FrontendDiagnosticPayload, LineIndex};
/// # use reml_syntax::diagnostic::{DiagnosticDomain, DiagnosticSeverity, FrontendDiagnostic};
/// # use serde_json::{json, Map, Value};
/// # use std::path::Path;
/// let diag = FrontendDiagnostic::new("oops")
///     .with_severity(DiagnosticSeverity::Error)
///     .with_domain(DiagnosticDomain::Parser)
///     .with_code("parser.sample");
/// let source = "let x =";
/// let index = LineIndex::new(source);
/// let payload = FrontendDiagnosticPayload {
///     diag: &diag,
///     timestamp: "2024-01-01T00:00:00Z",
///     domain_label: "parser",
///     line_index: &index,
///     input_path: Path::new("<input>"),
///     source,
///     source_version: None,
///     extensions: Map::new(),
///     audit_metadata: Map::new(),
///     audit: Value::Null,
///     recoverability: "fatal",
///     expected: Value::Null,
///     schema_version: "1",
/// };
/// let value = build_frontend_diagnostic(payload);
/// assert!(value.get("message").is_some());
/// ```
pub fn build_frontend_diagnostic(payload: FrontendDiagnosticPayload<'_>) -> Value {
    let severity_hint = payload.diag.severity_hint.map(|hint| hint.as_str());
    let codes = effective_codes(payload.diag);
    let primary_span = payload.diag.primary_span();
    let location = span_to_location_opt(primary_span, payload.line_index, payload.input_path);
    let primary = span_to_primary_value(
        primary_span,
        payload.line_index,
        payload.input_path,
        payload.source,
    );
    let notes = payload
        .diag
        .notes
        .iter()
        .map(|note| note_to_json(note, payload.line_index, payload.input_path))
        .collect::<Vec<_>>();
    let secondary = payload
        .diag
        .secondary_spans
        .iter()
        .map(|label| secondary_span_to_json(label, payload.line_index, payload.input_path))
        .collect::<Vec<_>>();
    let hints = payload
        .diag
        .hints
        .iter()
        .map(|hint| diagnostic_hint_to_json(hint, payload.line_index, payload.input_path))
        .collect::<Vec<_>>();
    let structured_hints =
        structured_hints_to_json(payload.diag, payload.line_index, payload.input_path);
    let fixits = payload
        .diag
        .fixits
        .iter()
        .map(|fixit| diagnostic_fixit_to_json(fixit, payload.line_index, payload.input_path))
        .collect::<Vec<_>>();
    let span_trace_value = span_trace_to_json(
        &payload.diag.span_trace,
        payload.line_index,
        payload.input_path,
        payload.source,
    );
    let source_sha256 = format!("{:x}", Sha256::digest(payload.source.as_bytes()));
    let source_path = payload.input_path.to_string_lossy();

    json!({
    "schema_version": payload.schema_version,
    "position_encoding": "utf8-byte",
    "line_base": 1,
    "column_base": 1,
    "end_exclusive": true,
    "source": {
        "path": source_path,
        "sha256": source_sha256,
        "version": payload.source_version,
    },
    "timestamp": payload.timestamp,
    "id": payload.diag.id.map(|id| id.to_string()),
    "message": payload.diag.message,
    "severity": payload.diag.severity_or_default().as_str(),
    "severity_hint": severity_hint,
    "domain": payload.domain_label,
    "primary": primary,
    "location": location,
    "span_trace": span_trace_value,
    "extensions": Value::Object(payload.extensions),
    "audit_metadata": Value::Object(payload.audit_metadata),
    "audit": payload.audit,
    "notes": notes,
    "secondary": secondary,
    "hints": hints,
    "structured_hints": structured_hints,
    "fixits": fixits,
    "recoverability": payload.recoverability,
    "code": payload.diag.code.clone(),
    "codes": codes,
    "expected": payload.expected,
    })
}

/// Converts the span trace to a JSON array.
fn span_trace_to_json(
    frames: &[TraceFrame],
    line_index: &LineIndex,
    input_path: &Path,
    source: &str,
) -> Value {
    let entries = frames
        .iter()
        .map(|frame| {
            json!({
                "label": frame.label.as_ref().map(|label| label.to_string()),
                "span": span_to_primary_value(Some(frame.span), line_index, input_path, source),
            })
        })
        .collect::<Vec<_>>();
    Value::Array(entries)
}

/// Builds the recovery extensions as JSON.
///
/// # Examples
///
/// ```
/// # use reml_syntax::diagnostic::json::build_recover_extension;
/// # use reml_syntax::diagnostic::FrontendDiagnostic;
/// let diag = FrontendDiagnostic::new("oops");
/// assert!(build_recover_extension(&diag).is_none());
/// ```
pub fn build_recover_extension(diag: &FrontendDiagnostic) -> Option<Value> {
    if let Some(summary) = diag.expected_summary.as_ref() {
        if summary_has_recover_payload(summary) {
            return Some(recover_extension_payload_from_summary(summary));
        }
    }
    if diag.has_expected_tokens() {
        let message = diag
            .expected_humanized
            .clone()
            .unwrap_or_else(|| default_expected_message(&diag.expected_tokens));
        let tokens: Vec<Value> = if !diag.expected_alternatives().is_empty() {
            diag.expected_alternatives()
                .iter()
                .map(expected_token_object_from_expected)
                .collect()
        } else {
            diag.expected_tokens
                .iter()
                .map(|token| expected_token_object_from_label(token))
                .collect()
        };
        Some(json!({
            "message": message,
            "expected_tokens": tokens,
        }))
    } else {
        diag.notes.iter().find_map(|note| {
            if note.label == "recover.expected_tokens" {
                Some(json!({
                    "message": note.message,
                    "expected_tokens": [],
                }))
            } else {
                None
            }
        })
    }
}

/// Builds the expected field as JSON.
///
/// # Examples
///
/// ```
/// # use reml_syntax::diagnostic::json::build_expected_field;
/// # use reml_syntax::diagnostic::FrontendDiagnostic;
/// let diag = FrontendDiagnostic::new("oops");
/// assert!(build_expected_field(&diag).is_null());
/// ```
pub fn build_expected_field(diag: &FrontendDiagnostic) -> Value {
    if !diag.has_expected_tokens() {
        return Value::Null;
    }
    let message_key = diag
        .expected_message_key
        .clone()
        .unwrap_or_else(|| "parse.expected".to_string());
    let alternatives: Vec<Value> = if !diag.expected_alternatives().is_empty() {
        diag.expected_alternatives()
            .iter()
            .map(expected_token_object_from_expected)
            .collect()
    } else {
        diag.expected_tokens
            .iter()
            .map(|token| expected_token_object_from_label(token))
            .collect()
    };
    let humanized = diag
        .expected_humanized
        .clone()
        .unwrap_or_else(|| default_expected_message(&diag.expected_tokens));
    let locale_args = if diag.expected_locale_args.is_empty() {
        diag.expected_tokens.clone()
    } else {
        diag.expected_locale_args.clone()
    };
    let mut map = Map::new();
    map.insert("message_key".to_string(), json!(message_key));
    map.insert("humanized".to_string(), json!(humanized));
    map.insert("locale_args".to_string(), json!(locale_args));
    map.insert("alternatives".to_string(), json!(alternatives));
    if let Some(summary) = diag.expected_summary.as_ref() {
        if let Some(context) = summary.context_note.as_ref() {
            if !context.trim().is_empty() {
                map.insert("context_note".to_string(), json!(context));
            }
        }
    }
    Value::Object(map)
}

/// Converts an expected-token summary to the expected payload.
///
/// # Examples
///
/// ```
/// # use reml_syntax::diagnostic::json::expected_payload_from_summary;
/// # use reml_syntax::diagnostic::{ExpectedToken, ExpectedTokensSummary};
/// let summary = ExpectedTokensSummary {
///     message_key: None,
///     locale_args: vec!["fn".to_string()],
///     humanized: Some("Expected `fn` here".to_string()),
///     context_note: None,
///     alternatives: vec![ExpectedToken::keyword("fn")],
/// };
/// let value = expected_payload_from_summary(&summary);
/// assert!(value.get("expected_tokens").is_some());
/// ```
pub fn expected_payload_from_summary(summary: &ExpectedTokensSummary) -> Value {
    let expected_tokens = expected_tokens_array_from_summary(summary);
    let message = summary
        .humanized
        .clone()
        .unwrap_or_else(|| summary.tokens().join(", "));
    json!({
        "message": message,
        "expected_tokens": expected_tokens,
    })
}

/// Converts an expected-token summary to the recovery extension payload.
///
/// # Examples
///
/// ```
/// # use reml_syntax::diagnostic::json::recover_extension_payload_from_summary;
/// # use reml_syntax::diagnostic::{ExpectedToken, ExpectedTokensSummary};
/// let summary = ExpectedTokensSummary {
///     message_key: None,
///     locale_args: Vec::new(),
///     humanized: None,
///     context_note: Some("context".to_string()),
///     alternatives: vec![ExpectedToken::keyword("fn")],
/// };
/// let value = recover_extension_payload_from_summary(&summary);
/// assert!(value.get("expected_tokens").is_some());
/// ```
pub fn recover_extension_payload_from_summary(summary: &ExpectedTokensSummary) -> Value {
    let expected_tokens = expected_tokens_array_from_summary(summary);
    let mut map = Map::new();
    map.insert("expected_tokens".to_string(), Value::Array(expected_tokens));
    if let Some(message) = non_blank_string(summary.humanized.as_ref()) {
        map.insert("message".to_string(), json!(message));
    }
    if let Some(context) = non_blank_string(summary.context_note.as_ref()) {
        map.insert("context".to_string(), json!(context));
    }
    Value::Object(map)
}

/// Builds the expected_tokens array from an expected-token summary.
fn expected_tokens_array_from_summary(summary: &ExpectedTokensSummary) -> Vec<Value> {
    if summary.alternatives.is_empty() {
        summary
            .tokens()
            .iter()
            .map(|token| expected_token_object_from_label(token))
            .collect()
    } else {
        summary
            .alternatives
            .iter()
            .map(expected_token_object_from_expected)
            .collect()
    }
}

/// Checks whether there is information to include in the recovery extension.
fn summary_has_recover_payload(summary: &ExpectedTokensSummary) -> bool {
    summary.has_alternatives()
        || non_blank_string(summary.humanized.as_ref()).is_some()
        || non_blank_string(summary.context_note.as_ref()).is_some()
}

/// Converts span information to the JSON primary field.
///
/// # Examples
///
/// ```
/// # use reml_syntax::diagnostic::json::{LineIndex, span_to_primary_value};
/// # use reml_syntax::span::Span;
/// # use std::path::Path;
/// let index = LineIndex::new("abc");
/// let value = span_to_primary_value(Some(Span::new(0, 1)), &index, Path::new("<input>"), "abc");
/// assert!(value.is_object());
/// ```
pub fn span_to_primary_value(
    span: Option<Span>,
    index: &LineIndex,
    input_path: &Path,
    source: &str,
) -> Value {
    let map = match span {
        Some(span) => primary_map_from_span(span, index, input_path, source),
        None => default_primary(input_path),
    };
    Value::Object(map)
}

/// Builds a JSON location with or without a span.
///
/// # Examples
///
/// ```
/// # use reml_syntax::diagnostic::json::{LineIndex, span_to_location_opt};
/// # use reml_syntax::span::Span;
/// # use std::path::Path;
/// let index = LineIndex::new("abc");
/// let value = span_to_location_opt(Some(Span::new(0, 1)), &index, Path::new("<input>"));
/// assert!(value.is_object());
/// ```
pub fn span_to_location_opt(span: Option<Span>, index: &LineIndex, input_path: &Path) -> Value {
    span.map(|span| span_to_location(span, index, input_path))
        .unwrap_or(Value::Null)
}

/// Converts a span to a JSON location.
///
/// # Examples
///
/// ```
/// # use reml_syntax::diagnostic::json::{LineIndex, span_to_location};
/// # use reml_syntax::span::Span;
/// # use std::path::Path;
/// let index = LineIndex::new("abc");
/// let value = span_to_location(Span::new(0, 1), &index, Path::new("<input>"));
/// assert!(value.is_object());
/// ```
pub fn span_to_location(span: Span, index: &LineIndex, input_path: &Path) -> Value {
    let (line, column) = index.line_col(span.start as usize);
    let (end_line, end_column) = index.line_col(span.end as usize);
    json!({
        "file": input_path,
        "line": line,
        "column": column,
        "end_line": end_line,
        "end_column": end_column,
    })
}

/// Builds the primary field object from the span.
pub fn primary_map_from_span(
    span: Span,
    index: &LineIndex,
    input_path: &Path,
    source: &str,
) -> Map<String, Value> {
    let (start_line, start_col) = index.line_col(span.start as usize);
    let (end_line, end_col) = index.line_col(span.end as usize);
    let mut map = Map::new();
    map.insert("file".to_string(), json!(input_path));
    map.insert("start_line".to_string(), json!(start_line));
    map.insert("start_col".to_string(), json!(start_col));
    map.insert("end_line".to_string(), json!(end_line));
    map.insert("end_col".to_string(), json!(end_col));
    if let Some(highlight) = span_highlight(source, span.start as usize, span.end as usize) {
        map.insert("highlight".to_string(), highlight_to_value(&highlight));
    }
    map
}

/// Builds the primary field when no span is available.
fn default_primary(input_path: &Path) -> Map<String, Value> {
    let mut map = Map::new();
    map.insert("file".to_string(), json!(input_path));
    map.insert("start_line".to_string(), json!(0));
    map.insert("start_col".to_string(), json!(0));
    map.insert("end_line".to_string(), json!(0));
    map.insert("end_col".to_string(), json!(0));
    map
}

/// Converts span highlighting to JSON.
fn highlight_to_value(highlight: &SpanHighlight) -> Value {
    json!({
        "line": highlight.line,
        "column_start": highlight.column_start,
        "column_end": highlight.column_end,
        "line_text": highlight.line_text,
        "highlight_text": highlight.highlight_text,
        "indicator": highlight.indicator,
    })
}

/// Converts a diagnostic note to JSON.
fn note_to_json(note: &DiagnosticNote, index: &LineIndex, input_path: &Path) -> Value {
    let span_value = note
        .span
        .map(|span| span_to_location(span, index, input_path))
        .unwrap_or(Value::Null);
    json!({
        "label": note.label,
        "message": note.message,
        "span": span_value,
    })
}

/// Converts a secondary span to JSON.
fn secondary_span_to_json(
    label: &DiagnosticSpanLabel,
    index: &LineIndex,
    input_path: &Path,
) -> Value {
    let span_value = label
        .span
        .map(|span| span_to_location(span, index, input_path))
        .unwrap_or(Value::Null);
    json!({
        "span": span_value,
        "message": label.message.clone(),
    })
}

/// Converts a hint to JSON.
fn diagnostic_hint_to_json(hint: &DiagnosticHint, index: &LineIndex, input_path: &Path) -> Value {
    let actions = hint
        .actions
        .iter()
        .map(|action| diagnostic_fixit_to_json(action, index, input_path))
        .collect::<Vec<_>>();
    json!({
        "message": hint.message.clone(),
        "actions": actions,
    })
}

/// Converts the list of structured hints to JSON.
fn structured_hints_to_json(
    diag: &FrontendDiagnostic,
    index: &LineIndex,
    input_path: &Path,
) -> Value {
    let entries = diag
        .hints
        .iter()
        .enumerate()
        .map(|(idx, hint)| structured_hint_to_json(idx, hint, index, input_path))
        .collect::<Vec<_>>();
    Value::Array(entries)
}

/// Converts one structured hint to JSON.
fn structured_hint_to_json(
    index: usize,
    hint: &DiagnosticHint,
    line_index: &LineIndex,
    input_path: &Path,
) -> Value {
    let id = hint.id.clone().unwrap_or_else(|| format!("hint-{index}"));
    let title = hint
        .title
        .clone()
        .or_else(|| hint.message.clone())
        .unwrap_or_else(|| format!("Hint {}", index + 1));
    let kind = hint
        .kind
        .clone()
        .unwrap_or_else(|| default_structured_hint_kind(hint).to_string());
    let span_value = hint
        .span
        .or_else(|| hint.actions.first().map(|action| action.span()))
        .map(|span| span_to_location(span, line_index, input_path))
        .unwrap_or(Value::Null);
    let payload = hint.payload.clone().unwrap_or(Value::Null);
    let actions = hint
        .actions
        .iter()
        .map(|action| diagnostic_fixit_to_json(action, line_index, input_path))
        .collect::<Vec<_>>();
    json!({
        "id": id,
        "title": title,
        "kind": kind,
        "span": span_value,
        "payload": payload,
        "actions": actions,
    })
}

/// Returns the default kind of a structured hint.
fn default_structured_hint_kind(hint: &DiagnosticHint) -> &'static str {
    if hint.actions.is_empty() {
        "information"
    } else {
        "quick_fix"
    }
}

/// Converts a FixIt to JSON.
fn diagnostic_fixit_to_json(
    fixit: &DiagnosticFixIt,
    index: &LineIndex,
    input_path: &Path,
) -> Value {
    let mut map = Map::new();
    map.insert(
        "span".to_string(),
        span_to_location(fixit.span(), index, input_path),
    );
    map.insert("kind".to_string(), json!(fixit.kind()));
    if let Some(text) = fixit.text() {
        map.insert("text".to_string(), json!(text));
    }
    Value::Object(map)
}

/// Converts an expected token to JSON.
fn expected_token_object_from_expected(token: &ExpectedToken) -> Value {
    let label = token.raw_label();
    let hint = token.kind_label();
    json!({
        "token": label,
        "label": label,
        "hint": hint,
        "kind": hint,
    })
}

/// Converts an expected-token string to JSON.
fn expected_token_object_from_label(token: &str) -> Value {
    let hint = classify_expected_token(token);
    json!({
        "token": token,
        "label": token,
        "hint": hint,
        "kind": hint,
    })
}

/// Classifies an expected-token string.
fn classify_expected_token(token: &str) -> &'static str {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        "token"
    } else if trimmed.contains("identifier")
        || trimmed.ends_with("literal")
        || trimmed.ends_with("-literal")
    {
        "class"
    } else if trimmed
        .chars()
        .all(|ch| ch.is_ascii_alphabetic() && ch.is_lowercase())
    {
        "keyword"
    } else if trimmed.chars().all(|ch| ch.is_ascii_uppercase()) {
        "class"
    } else {
        "token"
    }
}

/// Builds a default message from the expected tokens.
fn default_expected_message(tokens: &[String]) -> String {
    if tokens.is_empty() {
        return "ここで解釈可能な構文が見つかりません".to_string();
    }
    let formatted = tokens
        .iter()
        .map(|token| format!("`{}`", token))
        .collect::<Vec<_>>()
        .join("、");
    format!("ここで{}のいずれかが必要です", formatted)
}

/// Returns a value if it contains non-whitespace text.
fn non_blank_string(value: Option<&String>) -> Option<String> {
    value.and_then(|text| {
        if text.trim().is_empty() {
            None
        } else {
            Some(text.clone())
        }
    })
}

/// Returns the effective list of diagnostic codes.
fn effective_codes(diag: &FrontendDiagnostic) -> Vec<String> {
    if !diag.codes.is_empty() {
        diag.codes.clone()
    } else if let Some(code) = diag.code.as_ref() {
        vec![code.clone()]
    } else {
        vec!["unknown".to_string()]
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::{Map, Value};

    use super::{
        build_frontend_diagnostic, build_recover_extension, source_utf8_offset, ExpectedToken,
        ExpectedTokensSummary, FrontendDiagnostic, FrontendDiagnosticPayload, LineIndex,
    };
    use crate::diagnostic::{DiagnosticFixIt, DiagnosticSeverity};
    use crate::Span;

    #[test]
    fn positions_share_byte_ranges_across_crlf_and_unicode() {
        let source = "é\r\ne\u{301}😀x\ry\n";
        let index = LineIndex::new(source);
        let x = source.find('x').unwrap();
        assert_eq!(index.line_col(x), (2, 8));
        assert_eq!(index.utf16_column(source, 1, 7), Some(4));
        assert_eq!(source_utf8_offset(source, 1, 4), Some(x));
        assert_eq!(source_utf8_offset(source, 1, 3), None);
        assert_eq!(index.utf16_column(source, 0, 3), Some(1));
        assert_eq!(index.line_end(source, 1), Some(x + 1));
        assert_eq!(index.line_col(source.len()), (4, 1));
        assert_eq!(LineIndex::new("").utf16_column("", 0, 0), Some(0));
    }

    #[test]
    fn stable_wire_declares_position_source_revision_and_fixit_span() {
        let source = "éx\n";
        let index = LineIndex::new(source);
        let mut diagnostic = FrontendDiagnostic::new("replace x")
            .with_code("parser.replace")
            .with_severity(DiagnosticSeverity::Warning)
            .with_span(Span::new(2, 3));
        diagnostic.add_fixit(DiagnosticFixIt::replace(Span::new(2, 3), "y"));
        let wire = build_frontend_diagnostic(FrontendDiagnosticPayload {
            diag: &diagnostic,
            timestamp: "2026-08-24T16:00:00Z",
            domain_label: "parser",
            line_index: &index,
            input_path: Path::new("unicode.reml"),
            source,
            source_version: Some(7),
            extensions: Map::new(),
            audit_metadata: Map::new(),
            audit: Value::Null,
            recoverability: "recoverable",
            expected: Value::Array(Vec::new()),
            schema_version: "4.0.0",
        });
        assert_eq!(wire["position_encoding"], "utf8-byte");
        assert_eq!(wire["line_base"], 1);
        assert_eq!(wire["column_base"], 1);
        assert_eq!(wire["end_exclusive"], true);
        assert_eq!(wire["source"]["path"], "unicode.reml");
        assert_eq!(wire["source"]["version"], 7);
        assert_eq!(wire["source"]["sha256"].as_str().map(str::len), Some(64));
        assert_eq!(wire["location"]["column"], 3);
        assert_eq!(wire["fixits"][0]["span"]["column"], 3);
        assert_eq!(wire["fixits"][0]["text"], "y");
    }

    #[test]
    fn recover_extension_from_summary_includes_context() {
        let summary = ExpectedTokensSummary {
            message_key: Some("parse.expected".to_string()),
            locale_args: vec!["fn".to_string()],
            humanized: Some("ここで `fn` が必要です".to_string()),
            context_note: Some("式の中でここに来ました".to_string()),
            alternatives: vec![ExpectedToken::keyword("fn")],
        };
        let diag = FrontendDiagnostic::new("oops").apply_expected_summary(&summary);
        let payload = build_recover_extension(&diag).expect("recover extension must exist");
        assert_eq!(
            payload.get("context").and_then(|value| value.as_str()),
            Some("式の中でここに来ました")
        );
        assert_eq!(
            payload.get("message").and_then(|value| value.as_str()),
            Some("ここで `fn` が必要です")
        );
        assert_eq!(
            payload
                .get("expected_tokens")
                .and_then(|value| value.as_array())
                .map(|arr| arr.len()),
            Some(1)
        );
    }

    #[test]
    fn recover_extension_obtains_kind_from_summary_alternatives() {
        let summary = ExpectedTokensSummary {
            message_key: Some("parse.expected".to_string()),
            locale_args: Vec::new(),
            humanized: None,
            context_note: None,
            alternatives: vec![
                ExpectedToken::keyword("fn"),
                ExpectedToken::not("identifier"),
                ExpectedToken::class("identifier"),
            ],
        };
        let diag = FrontendDiagnostic::new("oops").apply_expected_summary(&summary);
        let payload = build_recover_extension(&diag).expect("recover extension must exist");
        let expected_tokens = payload
            .get("expected_tokens")
            .and_then(|value| value.as_array())
            .expect("expected tokens array present");
        assert_eq!(
            expected_tokens[0]
                .get("kind")
                .and_then(|value| value.as_str()),
            Some("keyword")
        );
        assert_eq!(
            expected_tokens[1]
                .get("kind")
                .and_then(|value| value.as_str()),
            Some("not")
        );
        assert_eq!(
            expected_tokens[2]
                .get("kind")
                .and_then(|value| value.as_str()),
            Some("class")
        );
    }
}
