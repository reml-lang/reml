use super::*;
/// JSON-RPC Method not found.
const JSONRPC_METHOD_NOT_FOUND: i64 = -32601;

/// JSON-RPC Parse error.
const JSONRPC_PARSE_ERROR: i64 = -32700;

pub(super) fn build_shutdown_response(id: crate::lsp::protocol::JsonRpcId) -> JsonRpcResponse {
    JsonRpcResponse::success(id, Value::Null)
}

pub(super) fn build_method_not_found_response(
    id: crate::lsp::protocol::JsonRpcId,
    method: &str,
) -> JsonRpcResponse {
    JsonRpcResponse::failure(
        id,
        JsonRpcError::new(
            JSONRPC_METHOD_NOT_FOUND,
            "Method not found",
            Some(json!({ "method": method })),
        ),
    )
}

pub(super) fn response_to_value(response: JsonRpcResponse) -> Value {
    serde_json::to_value(response).expect("JsonRpcResponse should serialize")
}

pub(super) fn build_parse_error_value(error: &serde_json::Error) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": Value::Null,
        "error": {
            "code": JSONRPC_PARSE_ERROR,
            "message": "Parse error",
            "data": { "detail": error.to_string() }
        }
    })
}
