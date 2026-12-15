//! Builds definition responses and locations from a borrowed document store and caller-owned parse results.
use super::positions::{lsp_position_to_byte_offset, span_to_lsp_range};
use super::symbol_lookup::{
    find_definition_span, find_local_definition_span, selected_identifier_range,
};
use crate::lsp::protocol::JsonRpcResponse;
use crate::lsp::session::{DefinitionParams, DocumentStore};
use crate::Span;
use serde_json::{json, Value};

/// Builds the `textDocument/definition` response.
pub(super) fn build_definition_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    documents: &DocumentStore,
) -> JsonRpcResponse {
    let Some(params) = params else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Ok(params) = serde_json::from_value::<DefinitionParams>(params) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some(document) = documents.get(&params.text_document.uri) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some((start, end)) = lsp_position_to_byte_offset(
        &document.text,
        params.position.line,
        params.position.character,
    )
    .and_then(|offset| selected_identifier_range(&document.text, offset)) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let symbol = &document.text[start..end];
    let selected = Span::new(start as u32, end as u32);
    let parse_result = document.parse();
    let Some(module) = parse_result.value.as_ref() else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some(def_span) = find_local_definition_span(module, symbol, selected)
        .or_else(|| find_definition_span(module, symbol))
    else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let range = span_to_lsp_range(def_span, &document.text);
    JsonRpcResponse::success(
        id,
        json!([{
            "uri": params.text_document.uri,
            "range": range,
        }]),
    )
}

pub(super) fn find_definition_location(
    documents: &DocumentStore,
    request_uri: &str,
    symbol: &str,
) -> Option<(String, Value)> {
    let document = documents.get(request_uri)?;
    let parse_result = document.parse();
    let module = parse_result.value.as_ref()?;
    let span = find_definition_span(module, symbol)?;
    Some((
        request_uri.to_string(),
        span_to_lsp_range(span, &document.text),
    ))
}
