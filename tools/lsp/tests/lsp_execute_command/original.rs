use super::super::code_action_edits::build_single_text_workspace_edit;
use super::super::diagnostics::collect_parser_diagnostics_json;
use super::super::formatting::{format_document_text, full_document_range};
use super::*;
use reml_lsp::{
    protocol::{JsonRpcError, JsonRpcResponse},
    session::ExecuteCommandParams,
};
pub(super) fn build_execute_command_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    state: &LspServerState,
) -> JsonRpcResponse {
    let Some(params) = params else {
        return JsonRpcResponse::failure(
            id,
            JsonRpcError::new(
                JSONRPC_INVALID_PARAMS,
                "workspace/executeCommand params are required",
                None,
            ),
        );
    };
    let Ok(params) = serde_json::from_value::<ExecuteCommandParams>(params) else {
        return JsonRpcResponse::failure(
            id,
            JsonRpcError::new(
                JSONRPC_INVALID_PARAMS,
                "workspace/executeCommand params are invalid",
                None,
            ),
        );
    };

    match params.command.as_str() {
        COMMAND_FORMAT_DOCUMENT => {
            let Some(uri) = execute_command_document_uri(params.arguments.as_deref()) else {
                return JsonRpcResponse::failure(
                    id,
                    JsonRpcError::new(
                        JSONRPC_INVALID_PARAMS,
                        format!("{COMMAND_FORMAT_DOCUMENT} requires a document uri argument"),
                        None,
                    ),
                );
            };
            let Some(document) = state.documents.get(&uri) else {
                return JsonRpcResponse::success(id, Value::Null);
            };
            let formatted = format_document_text(&document.text);
            if formatted == document.text {
                return JsonRpcResponse::success(id, json!({ "changes": {} }));
            }
            JsonRpcResponse::success(
                id,
                build_single_text_workspace_edit(
                    &uri,
                    full_document_range(&document.text),
                    formatted,
                ),
            )
        }
        COMMAND_REFRESH_DIAGNOSTICS => {
            let Some(uri) = execute_command_document_uri(params.arguments.as_deref()) else {
                return JsonRpcResponse::failure(
                    id,
                    JsonRpcError::new(
                        JSONRPC_INVALID_PARAMS,
                        format!("{COMMAND_REFRESH_DIAGNOSTICS} requires a document uri argument"),
                        None,
                    ),
                );
            };
            let Some(document) = state.documents.get(&uri) else {
                return JsonRpcResponse::success(id, Value::Null);
            };
            let diagnostics = collect_parser_diagnostics_json(document);
            JsonRpcResponse::success(
                id,
                json!({
                    "uri": uri,
                    "diagnostics": diagnostics,
                    "version": document.version,
                }),
            )
        }
        COMMAND_RUN_TEST | COMMAND_DEBUG_TEST => {
            let Some((uri, test_id)) = execute_test_command_arguments(params.arguments.as_deref())
            else {
                return JsonRpcResponse::failure(
                    id,
                    JsonRpcError::new(
                        JSONRPC_INVALID_PARAMS,
                        format!(
                            "{} requires an argument containing uri and testId",
                            params.command
                        ),
                        None,
                    ),
                );
            };
            let mut arguments = vec![
                "test".to_string(),
                "--id".to_string(),
                test_id.clone(),
                "--report".to_string(),
                "json".to_string(),
            ];
            if params.command == COMMAND_DEBUG_TEST {
                arguments.extend(["--profile".to_string(), "debug".to_string()]);
            }
            arguments.push(uri.clone());
            JsonRpcResponse::success(
                id,
                json!({
                    "schema": "reml.test-launch/1",
                    "mode": if params.command == COMMAND_DEBUG_TEST { "debug" } else { "run" },
                    "uri": uri,
                    "testId": test_id,
                    "executable": "reml",
                    "arguments": arguments,
                }),
            )
        }
        command => JsonRpcResponse::failure(
            id,
            JsonRpcError::new(
                JSONRPC_INVALID_PARAMS,
                format!("unsupported workspace/executeCommand: {command}"),
                Some(json!({
                    "supportedCommands": [
                        COMMAND_FORMAT_DOCUMENT,
                        COMMAND_REFRESH_DIAGNOSTICS,
                        COMMAND_RUN_TEST,
                        COMMAND_DEBUG_TEST
                    ]
                })),
            ),
        ),
    }
}

pub(super) fn execute_command_document_uri(arguments: Option<&[Value]>) -> Option<String> {
    let first = arguments?.first()?;
    if let Some(uri) = first.as_str() {
        return Some(uri.to_string());
    }
    first
        .get("textDocument")
        .and_then(|text_document| text_document.get("uri"))
        .and_then(Value::as_str)
        .or_else(|| first.get("uri").and_then(Value::as_str))
        .map(ToString::to_string)
}

pub(super) fn execute_test_command_arguments(
    arguments: Option<&[Value]>,
) -> Option<(String, String)> {
    let first = arguments?.first()?;
    let uri = first.get("uri").and_then(Value::as_str)?.to_string();
    let test_id = first.get("testId").and_then(Value::as_str)?.to_string();
    if uri.is_empty() || test_id.is_empty() {
        return None;
    }
    Some((uri, test_id))
}
