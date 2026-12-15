//! Converts expected parser labels to quick fixes while keeping the candidate limit and FixIt validation order.
use super::super::code_action_edits::{
    diagnostic_lsp_range, lsp_ranges_intersect, validated_fixit_workspace_edit,
};
use super::super::positions::{byte_span_to_lsp_range, lsp_position_to_byte_offset};
use crate::{
    diagnostic::DiagnosticFixIt,
    lsp::session::{OpenDocument, Range},
    Span,
};
use serde_json::{json, Value};

pub(super) fn build_delimiter_code_action(
    document: &OpenDocument,
    requested_range: Range,
    offset: u32,
    text: String,
) -> Option<Value> {
    let span = Span::new(offset, offset);
    if !lsp_ranges_intersect(
        &byte_span_to_lsp_range(&document.text, span)?,
        requested_range,
    ) {
        return None;
    }
    expected_token_action(document, offset, text)
}

pub(in super::super) fn build_expected_token_code_actions(
    document: &OpenDocument,
    diagnostic: &Value,
) -> Vec<Value> {
    let Some(range) = diagnostic_lsp_range(diagnostic) else {
        return Vec::new();
    };
    let Some(alternatives) = diagnostic
        .get("expected")
        .and_then(|expected| expected.get("alternatives"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let Some(offset) = expected_insertion_offset(document, &range) else {
        return Vec::new();
    };
    alternatives
        .iter()
        .filter_map(expected_token_insert_text)
        .take(5)
        .filter_map(|insert_text| expected_token_action(document, offset, insert_text))
        .collect()
}

fn code_action_insert_text_for_expected_label(label: &str) -> Option<String> {
    let trimmed = label.trim().trim_matches('`').trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("identifier")
        || trimmed.eq_ignore_ascii_case("expression")
        || trimmed.len() > 24
        || trimmed.chars().any(char::is_whitespace)
    {
        return None;
    }
    Some(trimmed.to_string())
}

fn expected_insertion_offset(document: &OpenDocument, range: &Value) -> Option<u32> {
    let start = range.get("start");
    let line = start
        .and_then(|position| position.get("line"))
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok());
    let character = start
        .and_then(|position| position.get("character"))
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok());
    line.zip(character)
        .and_then(|(line, character)| lsp_position_to_byte_offset(&document.text, line, character))
        .and_then(|offset| u32::try_from(offset).ok())
}

fn expected_token_insert_text(alternative: &Value) -> Option<String> {
    alternative
        .get("label")
        .and_then(Value::as_str)
        .and_then(code_action_insert_text_for_expected_label)
}

fn expected_token_action(
    document: &OpenDocument,
    offset: u32,
    insert_text: String,
) -> Option<Value> {
    let fixit = DiagnosticFixIt::insert(Span::new(offset, offset), insert_text.clone());
    let edit = validated_fixit_workspace_edit(document, &document.uri, document.version, &fixit)?;
    Some(json!({
        "title": format!("Insert `{insert_text}`"),
        "kind": "quickfix",
        "edit": edit,
    }))
}
