//! Formats documents and ranges. Borrows documents for reading and updates the incremental cache.
use super::positions::lsp_position_to_byte_offset;
use crate::lsp::incremental_probe::IncrementalLspStore;
use crate::lsp::protocol::JsonRpcResponse;
use crate::lsp::session::{DocumentStore, FormattingParams, Range, RangeFormattingParams};
use serde_json::{json, Value};

/// Builds the `textDocument/formatting` response.
pub(super) fn build_formatting_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    documents: &DocumentStore,
    incremental: &mut IncrementalLspStore,
) -> JsonRpcResponse {
    let Some(params) = params else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Ok(params) = serde_json::from_value::<FormattingParams>(params) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let uri = params.text_document.uri;
    if let Some(cached) = incremental.formatter_result(&uri) {
        return JsonRpcResponse::success(id, cached);
    }
    let Some(document) = documents.get(&uri) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let source = document.text.clone();
    let formatted = format_document_text(&source);
    let result = document_formatting_edits(&source, &formatted);
    incremental.store_formatter_result(&uri, result.clone());
    JsonRpcResponse::success(id, result)
}

/// Builds the `textDocument/rangeFormatting` response.
pub(super) fn build_range_formatting_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    documents: &DocumentStore,
) -> JsonRpcResponse {
    let Some(params) = params else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Ok(params) = serde_json::from_value::<RangeFormattingParams>(params) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some(document) = documents.get(&params.text_document.uri) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let formatted = format_document_range(&document.text, params.range);
    let Some(formatted) = formatted else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let original = text_for_range(&document.text, params.range).unwrap_or_default();
    if formatted == original {
        return JsonRpcResponse::success(id, json!([]));
    }
    JsonRpcResponse::success(
        id,
        json!([{
            "range": lsp_range_to_value(params.range),
            "newText": formatted,
        }]),
    )
}

pub(super) fn format_document_text(text: &str) -> String {
    crate::source_format::format_document_text(text)
}

pub(super) fn format_document_range(text: &str, range: Range) -> Option<String> {
    let selected = text_for_range(text, range)?;
    Some(crate::source_format::format_range_text(&selected))
}

pub(super) fn text_for_range(text: &str, range: Range) -> Option<String> {
    let start = lsp_position_to_byte_offset(text, range.start.line, range.start.character)?;
    let end = lsp_position_to_byte_offset(text, range.end.line, range.end.character)?;
    if start > end || end > text.len() {
        return None;
    }
    Some(text[start..end].to_string())
}

pub(super) fn lsp_range_to_value(range: Range) -> Value {
    json!({
        "start": {
            "line": range.start.line,
            "character": range.start.character
        },
        "end": {
            "line": range.end.line,
            "character": range.end.character
        }
    })
}

pub(super) fn full_document_range(text: &str) -> Value {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = normalized.split('\n').collect::<Vec<_>>();
    if lines.is_empty() {
        lines.push("");
    }
    normalized_document_range(&lines)
}

fn document_formatting_edits(source: &str, formatted: &str) -> Value {
    if formatted == source {
        json!([])
    } else {
        json!([{
            "range": full_document_range(source),
            "newText": formatted,
        }])
    }
}

fn normalized_document_range(lines: &[&str]) -> Value {
    let end_line = lines.len().saturating_sub(1);
    let end_character = lines
        .last()
        .map(|line| line.chars().map(char::len_utf16).sum::<usize>())
        .unwrap_or(0);
    json!({
        "start": {
            "line": 0,
            "character": 0
        },
        "end": {
            "line": end_line,
            "character": end_character
        }
    })
}
