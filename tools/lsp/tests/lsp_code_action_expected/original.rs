//! Reference implementation for expected-token code actions.
use super::super::positions::lsp_position_to_byte_offset;
use super::*;
use reml_syntax::diagnostic::DiagnosticFixIt;
pub(super) fn build_expected_token_code_actions(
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
    let start = range.get("start");
    let line = start
        .and_then(|position| position.get("line"))
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok());
    let character = start
        .and_then(|position| position.get("character"))
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok());
    let Some(offset) = line
        .zip(character)
        .and_then(|(line, character)| lsp_position_to_byte_offset(&document.text, line, character))
        .and_then(|offset| u32::try_from(offset).ok())
    else {
        return Vec::new();
    };
    alternatives
        .iter()
        .filter_map(|alternative| {
            alternative
                .get("label")
                .and_then(Value::as_str)
                .and_then(code_action_insert_text_for_expected_label)
        })
        .take(5)
        .filter_map(|insert_text| {
            let fixit = DiagnosticFixIt::insert(Span::new(offset, offset), insert_text.clone());
            let edit =
                validated_fixit_workspace_edit(document, &document.uri, document.version, &fixit)?;
            Some(json!({
                "title": format!("Insert `{insert_text}`"),
                "kind": "quickfix",
                "edit": edit,
            }))
        })
        .collect()
}

pub(super) fn code_action_insert_text_for_expected_label(label: &str) -> Option<String> {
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
