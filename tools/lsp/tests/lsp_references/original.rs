//! Eight reference routines for references and identifier collection using production types and the document store boundary.
use super::definition::find_definition_location;
use super::symbol_lookup::extract_identifier_at_position;
use super::LspServerState;
use crate::lsp::protocol::JsonRpcResponse;
use crate::lsp::session::DefinitionParams;
use crate::lsp_regression_tests::shared::is_ident_byte;
use serde_json::{json, Value};

/// Builds the `textDocument/references` response.
pub(super) fn build_references_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    state: &LspServerState,
) -> JsonRpcResponse {
    let Some(params_value) = params else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let include_declaration = references_include_declaration(&params_value);
    let Ok(params) = serde_json::from_value::<DefinitionParams>(params_value) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some(document) = state.documents.get(&params.text_document.uri) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some(symbol) = extract_identifier_at_position(
        &document.text,
        params.position.line,
        params.position.character,
    ) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let declaration = if include_declaration {
        None
    } else {
        find_definition_location(&state.documents, &params.text_document.uri, &symbol)
    };
    JsonRpcResponse::success(
        id,
        json!(build_identifier_reference_locations(
            state,
            &symbol,
            declaration.as_ref()
        )),
    )
}

pub(super) fn references_include_declaration(params: &Value) -> bool {
    params
        .get("context")
        .and_then(|context| context.get("includeDeclaration"))
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

pub(super) fn build_identifier_reference_locations(
    state: &LspServerState,
    symbol: &str,
    excluded_location: Option<&(String, Value)>,
) -> Vec<Value> {
    let mut locations = Vec::new();
    for (uri, document) in state.documents.iter() {
        collect_identifier_locations_in_document(
            uri,
            &document.text,
            symbol,
            excluded_location,
            &mut locations,
        );
    }
    locations.sort_by_key(location_sort_key);
    locations
}

pub(super) fn collect_identifier_locations_in_document(
    uri: &str,
    text: &str,
    symbol: &str,
    excluded_location: Option<&(String, Value)>,
    output: &mut Vec<Value>,
) {
    for (line_index, line) in text.lines().enumerate() {
        for (start_byte, word) in scan_identifier_words(line) {
            if word != symbol {
                continue;
            }
            let start = byte_column_to_utf16_column(line, start_byte);
            let end = byte_column_to_utf16_column(line, start_byte + word.len());
            let range = json!({
                "start": {
                    "line": line_index,
                    "character": start,
                },
                "end": {
                    "line": line_index,
                    "character": end,
                },
            });
            if is_excluded_location(uri, &range, excluded_location) {
                continue;
            }
            output.push(json!({
                "uri": uri,
                "range": range,
            }));
        }
    }
}

pub(super) fn is_excluded_location(
    uri: &str,
    range: &Value,
    excluded: Option<&(String, Value)>,
) -> bool {
    let Some((excluded_uri, excluded_range)) = excluded else {
        return false;
    };
    uri == excluded_uri && range == excluded_range
}

pub(super) fn location_sort_key(value: &Value) -> (String, u64, u64) {
    let uri = value
        .get("uri")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let start = value
        .get("range")
        .and_then(|range| range.get("start"))
        .and_then(Value::as_object);
    let line = start
        .and_then(|start| start.get("line"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let character = start
        .and_then(|start| start.get("character"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    (uri, line, character)
}

/// Extracts ASCII identifiers and their starting byte offsets from a line.
pub(super) fn scan_identifier_words(line: &str) -> Vec<(usize, &str)> {
    let bytes = line.as_bytes();
    let mut words = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if is_ident_byte(bytes[index]) {
            let start = index;
            while index < bytes.len() && is_ident_byte(bytes[index]) {
                index += 1;
            }
            words.push((start, &line[start..index]));
        } else {
            index += 1;
        }
    }
    words
}

/// Converts a byte column to a UTF-16 column.
pub(super) fn byte_column_to_utf16_column(line: &str, byte_column: usize) -> usize {
    line[..byte_column.min(line.len())]
        .chars()
        .map(char::len_utf16)
        .sum()
}
