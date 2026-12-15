//! Routes messages by kind and method, delegating semantic work and document updates to their handlers.
use super::code_actions::build_code_action_response;
use super::completion::build_completion_response;
use super::definition::build_definition_response;
use super::document_updates;
use super::formatting::{build_formatting_response, build_range_formatting_response};
use super::hover::build_hover_response;
use super::implementation::build_implementation_response;
use super::initialization::build_initialize_response;
use super::references::build_references_response;
use super::rename::build_rename_response;
use super::{
    build_code_lens_response, build_command_dry_run_response, build_document_symbol_response,
    build_execute_command_response, build_inlay_hint_response, build_method_not_found_response,
    build_parse_analyze_response, build_semantic_tokens_response, build_shutdown_response,
    build_signature_help_response, build_workspace_symbol_response, response_to_value,
    DispatchOutcome, LspServerState, LspSessionState, METHOD_COMMAND_DRY_RUN, METHOD_PARSE_ANALYZE,
};
use crate::lsp::protocol::{JsonRpcMessage, JsonRpcNotification, JsonRpcRequest};

/// Dispatches a JSON-RPC message and returns any response.
pub(super) fn dispatch_message(
    message: JsonRpcMessage,
    state: &mut LspServerState,
) -> DispatchOutcome {
    match message {
        JsonRpcMessage::Request(request) => dispatch_request(request, state),
        JsonRpcMessage::Notification(notification) => dispatch_notification(notification, state),
        _ => DispatchOutcome::Continue,
    }
}

fn dispatch_request(request: JsonRpcRequest, state: &mut LspServerState) -> DispatchOutcome {
    match request.method.as_str() {
        "initialize" => {
            DispatchOutcome::Outbound(vec![response_to_value(build_initialize_response(
                request.id,
                request.params,
                &mut state.incremental,
                &mut state.dependency_traits,
                &mut state.project,
                &mut state.documents,
            ))])
        }
        "shutdown" => {
            state.session = LspSessionState::ShutdownRequested;
            DispatchOutcome::Outbound(vec![response_to_value(build_shutdown_response(request.id))])
        }
        "textDocument/hover" => DispatchOutcome::Outbound(vec![response_to_value(
            build_hover_response(request.id, request.params, &state.documents, &state.project),
        )]),
        "textDocument/completion" => DispatchOutcome::Outbound(vec![response_to_value(
            build_completion_response(request.id, request.params, &state.documents, &state.project),
        )]),
        "textDocument/definition" => DispatchOutcome::Outbound(vec![response_to_value(
            build_definition_response(request.id, request.params, &state.documents),
        )]),
        "textDocument/implementation" => {
            DispatchOutcome::Outbound(vec![response_to_value(build_implementation_response(
                request.id,
                request.params,
                &state.documents,
                &state.dependency_traits,
            ))])
        }
        "textDocument/references" => DispatchOutcome::Outbound(vec![response_to_value(
            build_references_response(request.id, request.params, &state.documents),
        )]),
        "textDocument/rename" => DispatchOutcome::Outbound(vec![response_to_value(
            build_rename_response(request.id, request.params, &state.documents, &state.project),
        )]),
        "textDocument/formatting" => {
            DispatchOutcome::Outbound(vec![response_to_value(build_formatting_response(
                request.id,
                request.params,
                &state.documents,
                &mut state.incremental,
            ))])
        }
        "textDocument/rangeFormatting" => DispatchOutcome::Outbound(vec![response_to_value(
            build_range_formatting_response(request.id, request.params, &state.documents),
        )]),
        "textDocument/codeAction" => {
            DispatchOutcome::Outbound(vec![response_to_value(build_code_action_response(
                request.id,
                request.params,
                &state.documents,
                &state.project,
            ))])
        }
        "textDocument/signatureHelp" => {
            DispatchOutcome::Outbound(vec![response_to_value(build_signature_help_response(
                request.id,
                request.params,
                &state.documents,
                &state.project,
            ))])
        }
        "workspace/executeCommand" => DispatchOutcome::Outbound(vec![response_to_value(
            build_execute_command_response(request.id, request.params, &state.documents),
        )]),
        METHOD_COMMAND_DRY_RUN => DispatchOutcome::Outbound(vec![response_to_value(
            build_command_dry_run_response(request.id, request.params, &state.documents),
        )]),
        METHOD_PARSE_ANALYZE => DispatchOutcome::Outbound(vec![response_to_value(
            build_parse_analyze_response(request.id, request.params),
        )]),
        "textDocument/documentSymbol" => DispatchOutcome::Outbound(vec![response_to_value(
            build_document_symbol_response(request.id, request.params, &state.documents),
        )]),
        "textDocument/codeLens" => DispatchOutcome::Outbound(vec![response_to_value(
            build_code_lens_response(request.id, request.params, &state.documents),
        )]),
        "textDocument/semanticTokens/full" => {
            DispatchOutcome::Outbound(vec![response_to_value(build_semantic_tokens_response(
                request.id,
                request.params,
                &state.documents,
                &mut state.incremental,
            ))])
        }
        "textDocument/inlayHint" => DispatchOutcome::Outbound(vec![response_to_value(
            build_inlay_hint_response(request.id, request.params, &state.documents),
        )]),
        "workspace/symbol" => DispatchOutcome::Outbound(vec![response_to_value(
            build_workspace_symbol_response(request.id, request.params, &state.documents),
        )]),
        _ => DispatchOutcome::Outbound(vec![response_to_value(build_method_not_found_response(
            request.id,
            &request.method,
        ))]),
    }
}

fn dispatch_notification(
    notification: JsonRpcNotification,
    state: &mut LspServerState,
) -> DispatchOutcome {
    match notification.method.as_str() {
        "initialized" => {
            state.session = LspSessionState::Initialized;
            DispatchOutcome::Continue
        }
        "textDocument/didOpen" => document_updates::did_open(
            notification.params,
            &mut state.documents,
            &mut state.incremental,
            &state.project,
        ),
        "textDocument/didChange" => document_updates::did_change(
            notification.params,
            &mut state.documents,
            &mut state.incremental,
            &state.project,
        ),
        "textDocument/didSave" => document_updates::did_save(
            notification.params,
            &mut state.documents,
            &mut state.incremental,
            &state.project,
        ),
        "textDocument/didClose" => document_updates::did_close(
            notification.params,
            &mut state.documents,
            &mut state.incremental,
            &state.project,
        ),
        "exit" => {
            state.session = LspSessionState::Exited;
            DispatchOutcome::Exit
        }
        _ => DispatchOutcome::Continue,
    }
}
