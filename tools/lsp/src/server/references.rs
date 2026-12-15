//! Finds identifier references. The request handler owns the locations and borrows the document store.
use super::definition::find_definition_location;
use super::symbol_lookup::{
    byte_column_to_utf16_column, extract_identifier_at_position, scan_identifier_words,
};
use crate::lsp::protocol::JsonRpcResponse;
use crate::lsp::session::{DefinitionParams, DocumentStore};
use serde_json::{json, Value};

/// Builds the `textDocument/references` response.
pub(super) fn build_references_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    documents: &DocumentStore,
) -> JsonRpcResponse {
    let Some(params_value) = params else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let include_declaration = references_include_declaration(&params_value);
    let Ok(params) = serde_json::from_value::<DefinitionParams>(params_value) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some(document) = documents.get(&params.text_document.uri) else {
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
        find_definition_location(documents, &params.text_document.uri, &symbol)
    };
    JsonRpcResponse::success(
        id,
        json!(build_identifier_reference_locations(
            documents,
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
    documents: &DocumentStore,
    symbol: &str,
    excluded_location: Option<&(String, Value)>,
) -> Vec<Value> {
    let mut locations = Vec::new();
    for (uri, document) in documents.iter() {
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
        collect_line_identifier_locations(uri, line_index, line, symbol, excluded_location, output);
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

fn collect_line_identifier_locations(
    uri: &str,
    line_index: usize,
    line: &str,
    symbol: &str,
    excluded_location: Option<&(String, Value)>,
    output: &mut Vec<Value>,
) {
    for (start_byte, word) in scan_identifier_words(line) {
        if word != symbol {
            continue;
        }
        let range = identifier_reference_range(line_index, line, start_byte, word);
        if is_excluded_location(uri, &range, excluded_location) {
            continue;
        }
        output.push(json!({
            "uri": uri,
            "range": range,
        }));
    }
}

fn identifier_reference_range(
    line_index: usize,
    line: &str,
    start_byte: usize,
    word: &str,
) -> Value {
    let start = byte_column_to_utf16_column(line, start_byte);
    let end = byte_column_to_utf16_column(line, start_byte + word.len());
    json!({
        "start": {
            "line": line_index,
            "character": start,
        },
        "end": {
            "line": line_index,
            "character": end,
        },
    })
}
