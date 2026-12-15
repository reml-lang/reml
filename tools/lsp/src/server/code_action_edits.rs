//! Builds LSP ranges and edits from validated FixIts for code actions and commands.
use super::positions::byte_span_to_lsp_range;
use crate::{
    diagnostic::{DiagnosticFixIt, FixItTarget, ValidatedDiagnosticFixIt},
    lsp::session::{OpenDocument, Range},
};
use serde_json::{json, Map, Value};

pub(super) fn build_single_text_workspace_edit(
    uri: &str,
    range: Value,
    new_text: impl Into<String>,
) -> Value {
    let mut changes = Map::new();
    changes.insert(
        uri.to_string(),
        json!([{
            "range": range,
            "newText": new_text.into(),
        }]),
    );
    json!({ "changes": changes })
}

/// Converts validated FixIts to a versioned LSP WorkspaceEdit.
pub(super) fn validated_fixit_workspace_edit(
    document: &OpenDocument,
    producer_source_id: &str,
    producer_version: i64,
    fixit: &DiagnosticFixIt,
) -> Option<Value> {
    let validated = fixit
        .validate_for_target(
            producer_source_id,
            producer_version,
            FixItTarget {
                source_id: &document.uri,
                version: document.version,
                source: &document.text,
            },
        )
        .ok()?;
    let replacement = validated.fixit().text().unwrap_or_default();
    validated_edit_value(&document.text, &validated, replacement)
}

pub(super) fn diagnostic_intersects_lsp_range(diagnostic: &Value, range: Range) -> bool {
    let Some(diagnostic_range) = diagnostic_lsp_range(diagnostic) else {
        return false;
    };
    lsp_ranges_intersect(&diagnostic_range, range)
}

pub(super) fn lsp_ranges_intersect(diagnostic_range: &Value, range: Range) -> bool {
    let diagnostic_start = lsp_range_position_tuple(diagnostic_range, "start");
    let diagnostic_end = lsp_range_position_tuple(diagnostic_range, "end");
    let request_start = (
        u64::from(range.start.line),
        u64::from(range.start.character),
    );
    let request_end = (u64::from(range.end.line), u64::from(range.end.character));
    if request_start == request_end {
        return request_start >= diagnostic_start && request_start <= diagnostic_end;
    }
    diagnostic_start <= request_end && request_start <= diagnostic_end
}

pub(super) fn diagnostic_lsp_range(diagnostic: &Value) -> Option<Value> {
    let primary = diagnostic.get("primary")?.as_object()?;
    let start_line = primary
        .get("start_line")
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .saturating_sub(1);
    let start_col = primary
        .get("start_col")
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .saturating_sub(1);
    let end_line = primary
        .get("end_line")
        .and_then(Value::as_u64)
        .unwrap_or(start_line + 1)
        .saturating_sub(1);
    let end_col = primary
        .get("end_col")
        .and_then(Value::as_u64)
        .unwrap_or(start_col + 1)
        .saturating_sub(1);
    Some(json!({
        "start": { "line": start_line, "character": start_col },
        "end": { "line": end_line, "character": end_col },
    }))
}

pub(super) fn lsp_range_position_tuple(range: &Value, endpoint: &str) -> (u64, u64) {
    let position = range.get(endpoint);
    let line = position
        .and_then(|position| position.get("line"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let character = position
        .and_then(|position| position.get("character"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    (line, character)
}

pub(super) fn convert_to_lsp_diagnostic_for_action(diagnostic: &Value) -> Value {
    json!({
        "range": diagnostic_lsp_range(diagnostic).unwrap_or_else(|| json!({
            "start": {"line": 0, "character": 0},
            "end": {"line": 0, "character": 0}
        })),
        "severity": 2,
        "code": diagnostic.get("code").cloned().unwrap_or(Value::Null),
        "source": "reml",
        "message": diagnostic.get("message").cloned().unwrap_or_else(|| Value::String(
            "compatibility spelling".into()
        )),
    })
}

fn validated_edit_value(
    source: &str,
    validated: &ValidatedDiagnosticFixIt,
    replacement: &str,
) -> Option<Value> {
    Some(json!({
        "documentChanges": [{
            "textDocument": {
                "uri": validated.source_id(),
                "version": validated.version(),
            },
            "edits": [{
                "range": byte_span_to_lsp_range(source, validated.fixit().span())?,
                "newText": replacement,
            }]
        }]
    }))
}
