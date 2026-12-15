//! Decodes and dispatches dry-run commands and builds responses without side effects.
use super::code_action_edits::build_single_text_workspace_edit;
use super::execute_command::{execute_command_document_uri, execute_test_launch};
use super::formatting::{format_document_text, full_document_range};
use super::{
    COMMAND_DEBUG_TEST, COMMAND_DRY_RUN_PROTOCOL, COMMAND_FORMAT_DOCUMENT,
    COMMAND_REFRESH_DIAGNOSTICS, COMMAND_RUN_TEST, JSONRPC_INVALID_PARAMS,
};
use crate::lsp::{
    protocol::{JsonRpcError, JsonRpcResponse},
    session::{DocumentStore, ExecuteCommandParams},
};
use serde_json::{json, Value};

/// Builds the dry-run response for a command action.
pub(super) fn build_command_dry_run_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    documents: &DocumentStore,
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
            dry_run_format_document(id, params.arguments.as_deref(), documents)
        }
        COMMAND_REFRESH_DIAGNOSTICS => dry_run_refresh_diagnostics(id, params.arguments.as_deref()),
        COMMAND_RUN_TEST | COMMAND_DEBUG_TEST => execute_test_launch(id, &params),
        command => dry_run_unsupported_command(id, command),
    }
}

fn build_command_dry_run_payload(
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

fn dry_run_format_document(
    id: crate::lsp::protocol::JsonRpcId,
    arguments: Option<&[Value]>,
    documents: &DocumentStore,
) -> JsonRpcResponse {
    let Some(uri) = execute_command_document_uri(arguments) else {
        return JsonRpcResponse::failure(
            id,
            JsonRpcError::new(
                JSONRPC_INVALID_PARAMS,
                format!("{COMMAND_FORMAT_DOCUMENT} dry-run requires a document uri argument"),
                None,
            ),
        );
    };
    let Some(document) = documents.get(&uri) else {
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

fn dry_run_refresh_diagnostics(
    id: crate::lsp::protocol::JsonRpcId,
    arguments: Option<&[Value]>,
) -> JsonRpcResponse {
    let Some(uri) = execute_command_document_uri(arguments) else {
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
        build_command_dry_run_payload(COMMAND_REFRESH_DIAGNOSTICS, vec![uri], Vec::new(), "none"),
    )
}

fn dry_run_unsupported_command(
    id: crate::lsp::protocol::JsonRpcId,
    command: &str,
) -> JsonRpcResponse {
    JsonRpcResponse::failure(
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
    )
}
