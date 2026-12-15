use super::super::code_action_edits::build_single_text_workspace_edit;
use super::super::formatting::{format_document_text, full_document_range};
use super::execute_command::{execute_command_document_uri, execute_test_command_arguments};
use super::*;
use reml_lsp::{
    protocol::{JsonRpcError, JsonRpcResponse},
    session::ExecuteCommandParams,
};
pub(super) fn build_command_dry_run_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    state: &LspServerState,
) -> JsonRpcResponse {
    let Some(params) = params else {
        return JsonRpcResponse::failure(
            id,
            JsonRpcError::new(
                JSONRPC_INVALID_PARAMS,
                "reml/commandDryRun params are required",
                None,
            ),
        );
    };
    let Ok(params) = serde_json::from_value::<ExecuteCommandParams>(params) else {
        return JsonRpcResponse::failure(
            id,
            JsonRpcError::new(
                JSONRPC_INVALID_PARAMS,
                "reml/commandDryRun params are invalid",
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
                        format!(
                            "{COMMAND_FORMAT_DOCUMENT} dry-run requires a document uri argument"
                        ),
                        None,
                    ),
                );
            };
            let Some(document) = state.documents.get(&uri) else {
                return JsonRpcResponse::success(
                    id,
                    build_command_dry_run_payload(
                        COMMAND_FORMAT_DOCUMENT,
                        vec![uri],
                        Vec::new(),
                        "workspace-edit",
                    ),
                );
            };
            let formatted = format_document_text(&document.text);
            let preview_edits = if formatted == document.text {
                Vec::new()
            } else {
                vec![build_single_text_workspace_edit(
                    &uri,
                    full_document_range(&document.text),
                    formatted,
                )]
            };
            JsonRpcResponse::success(
                id,
                build_command_dry_run_payload(
                    COMMAND_FORMAT_DOCUMENT,
                    vec![uri],
                    preview_edits,
                    "workspace-edit",
                ),
            )
        }
        COMMAND_REFRESH_DIAGNOSTICS => {
            let Some(uri) = execute_command_document_uri(params.arguments.as_deref()) else {
                return JsonRpcResponse::failure(
                    id,
                    JsonRpcError::new(
                        JSONRPC_INVALID_PARAMS,
                        format!("{COMMAND_REFRESH_DIAGNOSTICS} dry-run requires a document uri argument"),
                        None,
                    ),
                );
            };
            JsonRpcResponse::success(
                id,
                build_command_dry_run_payload(
                    COMMAND_REFRESH_DIAGNOSTICS,
                    vec![uri],
                    Vec::new(),
                    "none",
                ),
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
                format!("unsupported reml/commandDryRun command: {command}"),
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

pub(super) fn build_command_dry_run_payload(
    command: &str,
    affected_files: Vec<String>,
    preview_edits: Vec<Value>,
    side_effect_class: &str,
) -> Value {
    json!({
        "protocol": COMMAND_DRY_RUN_PROTOCOL,
        "command": command,
        "affectedFiles": affected_files,
        "previewEdits": preview_edits,
        "sideEffectClass": side_effect_class,
        "rollbackable": true,
        "applyRequiresConfirmation": false
    })
}
