//! Builds JSON-RPC responses independently of server state and frame I/O.
use crate::lsp::protocol::{JsonRpcError, JsonRpcResponse};
use serde_json::{json, Value};

/// JSON-RPC error for an unknown method.
const JSONRPC_METHOD_NOT_FOUND: i64 = -32601;

/// JSON-RPC error for an invalid message.
const JSONRPC_PARSE_ERROR: i64 = -32700;

/// Builds the response to a `shutdown` request.
pub(super) fn build_shutdown_response(id: crate::lsp::protocol::JsonRpcId) -> JsonRpcResponse {
    JsonRpcResponse::success(id, Value::Null)
}

/// Builds an error response for an unsupported method.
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

/// Converts a JSON-RPC response to a JSON value.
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
