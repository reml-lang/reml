//! Core JSON-RPC 2.0 protocol types used by the language server.
//!
//! Covers the base message types used to establish and operate a session.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The JSON-RPC version string.
pub const JSONRPC_VERSION: &str = "2.0";

/// A JSON-RPC `id`.
///
/// An LSP message ID can be an integer or a string.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum JsonRpcId {
    /// An integer ID.
    Number(i64),
    /// A string ID.
    String(String),
}

/// A JSON-RPC request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    /// The JSON-RPC version, typically `"2.0"`.
    pub jsonrpc: String,
    /// The request ID.
    pub id: JsonRpcId,
    /// The method name.
    pub method: String,
    /// The method parameters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

impl JsonRpcRequest {
    /// Creates a JSON-RPC 2.0 request.
    pub fn new(id: JsonRpcId, method: impl Into<String>, params: Option<Value>) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_string(),
            id,
            method: method.into(),
            params,
        }
    }
}

/// A JSON-RPC notification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcNotification {
    /// The JSON-RPC version, typically `"2.0"`.
    pub jsonrpc: String,
    /// The method name.
    pub method: String,
    /// The method parameters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

impl JsonRpcNotification {
    /// Creates a JSON-RPC 2.0 notification.
    pub fn new(method: impl Into<String>, params: Option<Value>) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_string(),
            method: method.into(),
            params,
        }
    }
}

/// A JSON-RPC error object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcError {
    /// The JSON-RPC error code.
    pub code: i64,
    /// The error message.
    pub message: String,
    /// Additional error data.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl JsonRpcError {
    /// Creates an error object.
    pub fn new(code: i64, message: impl Into<String>, data: Option<Value>) -> Self {
        Self {
            code,
            message: message.into(),
            data,
        }
    }
}

/// A JSON-RPC response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    /// The JSON-RPC version, typically `"2.0"`.
    pub jsonrpc: String,
    /// The ID of the request being answered.
    pub id: JsonRpcId,
    /// The success payload.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    /// The error payload.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

impl JsonRpcResponse {
    /// Creates a success response.
    pub fn success(id: JsonRpcId, result: Value) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_string(),
            id,
            result: Some(result),
            error: None,
        }
    }

    /// Creates an error response.
    pub fn failure(id: JsonRpcId, error: JsonRpcError) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_string(),
            id,
            result: None,
            error: Some(error),
        }
    }
}

/// Kind of JSON-RPC message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum JsonRpcMessage {
    /// A request.
    Request(JsonRpcRequest),
    /// A notification.
    Notification(JsonRpcNotification),
    /// A response.
    Response(JsonRpcResponse),
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::{
        JsonRpcError, JsonRpcId, JsonRpcMessage, JsonRpcNotification, JsonRpcRequest,
        JsonRpcResponse, JSONRPC_VERSION,
    };

    #[test]
    fn request_is_deserialized_as_request_variant() {
        let raw = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"processId":123}}"#;
        let message: JsonRpcMessage =
            serde_json::from_str(raw).expect("request should deserialize");
        match message {
            JsonRpcMessage::Request(request) => {
                assert_eq!(request.jsonrpc, JSONRPC_VERSION);
                assert_eq!(request.id, JsonRpcId::Number(1));
                assert_eq!(request.method, "initialize");
            }
            _ => panic!("request must be classified as Request"),
        }
    }

    #[test]
    fn notification_without_id_is_deserialized_as_notification_variant() {
        let raw = r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#;
        let message: JsonRpcMessage =
            serde_json::from_str(raw).expect("notification should deserialize");
        match message {
            JsonRpcMessage::Notification(notification) => {
                assert_eq!(notification.method, "initialized");
            }
            _ => panic!("notification must be classified as Notification"),
        }
    }

    #[test]
    fn success_response_serialization_emits_result_only() {
        let response =
            JsonRpcResponse::success(JsonRpcId::String("req-1".to_string()), Value::Null);
        let encoded = serde_json::to_value(response).expect("response should serialize");
        assert_eq!(encoded.get("result"), Some(&Value::Null));
        assert_eq!(encoded.get("error"), None);
    }

    #[test]
    fn constructors_fill_jsonrpc_version() {
        let request = JsonRpcRequest::new(JsonRpcId::Number(10), "shutdown", None);
        let notification = JsonRpcNotification::new("initialized", Some(json!({})));
        let response = JsonRpcResponse::failure(
            JsonRpcId::Number(10),
            JsonRpcError::new(-32601, "Method not found", None),
        );
        assert_eq!(request.jsonrpc, JSONRPC_VERSION);
        assert_eq!(notification.jsonrpc, JSONRPC_VERSION);
        assert_eq!(response.jsonrpc, JSONRPC_VERSION);
    }
}
