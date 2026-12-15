//! Searches open documents recursively and renders matching workspace symbols.
use super::document_symbols::build_document_symbols;
use super::lsp_symbol_kind;
use crate::lsp::{protocol::JsonRpcResponse, session::DocumentStore};
use serde_json::{json, Value};

/// Builds the `workspace/symbol` response.
pub(super) fn build_workspace_symbol_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    documents: &DocumentStore,
) -> JsonRpcResponse {
    let query = params
        .as_ref()
        .and_then(|params| params.get("query"))
        .and_then(Value::as_str)
        .unwrap_or("");
    JsonRpcResponse::success(id, json!(build_workspace_symbols(documents, query)))
}

/// Builds workspace symbols from open documents.
pub(super) fn build_workspace_symbols(documents: &DocumentStore, query: &str) -> Vec<Value> {
    let mut symbols = Vec::new();
    for (uri, document) in documents.iter() {
        let parse_result = document.parse();
        let Some(module) = parse_result.value.as_ref() else {
            continue;
        };
        let document_symbols = build_document_symbols(module, &document.text);
        collect_workspace_symbols_from_document_symbols(
            uri,
            "",
            &document_symbols,
            query,
            &mut symbols,
        );
    }
    symbols.sort_by_key(workspace_symbol_sort_key);
    symbols.truncate(200);
    symbols
}

pub(super) fn collect_workspace_symbols_from_document_symbols(
    uri: &str,
    container_name: &str,
    document_symbols: &[Value],
    query: &str,
    output: &mut Vec<Value>,
) {
    for symbol in document_symbols {
        let Some(name) = symbol.get("name").and_then(Value::as_str) else {
            continue;
        };
        let kind = symbol
            .get("kind")
            .and_then(Value::as_u64)
            .unwrap_or(u64::from(lsp_symbol_kind::VARIABLE));
        let Some(range) = symbol.get("selectionRange").or_else(|| symbol.get("range")) else {
            continue;
        };
        if symbol_matches_query(name, query) {
            append_workspace_symbol(uri, container_name, name, kind, range, output);
        }
        let next_container = workspace_container_name(container_name, name);
        if let Some(children) = symbol.get("children").and_then(Value::as_array) {
            collect_workspace_symbols_from_document_symbols(
                uri,
                &next_container,
                children,
                query,
                output,
            );
        }
    }
}

fn symbol_matches_query(name: &str, query: &str) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return true;
    }
    let name = name.to_lowercase();
    let query = query.to_lowercase();
    name.contains(&query) || fuzzy_match(&name, &query)
}

fn fuzzy_match(candidate: &str, query: &str) -> bool {
    let mut chars = candidate.chars();
    query.chars().all(|needle| chars.any(|ch| ch == needle))
}

fn workspace_symbol_sort_key(value: &Value) -> (String, u64, u64, String) {
    let location = value.get("location").and_then(Value::as_object);
    let uri = location
        .and_then(|location| location.get("uri"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let start = location
        .and_then(|location| location.get("range"))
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
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    (uri, line, character, name)
}

fn append_workspace_symbol(
    uri: &str,
    container_name: &str,
    name: &str,
    kind: u64,
    range: &Value,
    output: &mut Vec<Value>,
) {
    output.push(json!({
        "name": name,
        "kind": kind,
        "containerName": container_name,
        "location": {
            "uri": uri,
            "range": range,
        }
    }));
}

fn workspace_container_name(container_name: &str, name: &str) -> String {
    if container_name.is_empty() {
        name.to_string()
    } else {
        format!("{container_name}.{name}")
    }
}
