//! Reference implementation for the code action entry point.
use super::diagnostics::collect_parser_diagnostics_json;
use super::formatting::{format_document_text, full_document_range};
use super::*;
use crate::lsp::protocol::JsonRpcResponse;
use crate::lsp::session::CodeActionParams;

pub(super) fn build_code_action_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    state: &LspServerState,
) -> JsonRpcResponse {
    let Some(params) = params else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Ok(params) = serde_json::from_value::<CodeActionParams>(params) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some(document) = state.documents.get(&params.text_document.uri) else {
        return JsonRpcResponse::success(id, json!([]));
    };

    let mut actions = Vec::new();
    let formatted = format_document_text(&document.text);
    if formatted != document.text {
        let command_arguments = json!([{
            "textDocument": { "uri": params.text_document.uri.clone() }
        }]);
        actions.push(json!({
            "title": "Format document",
            "kind": "source.fixAll.reml.formatting",
            "edit": build_single_text_workspace_edit(
                &params.text_document.uri,
                full_document_range(&document.text),
                formatted,
            )
        }));
        actions.push(json!({
            "title": "Format document via command",
            "kind": "source.fixAll.reml.formatting.command",
            "command": {
                "title": "Format document",
                "command": COMMAND_FORMAT_DOCUMENT,
                "arguments": command_arguments
            }
        }));
    }

    let diagnostics = collect_parser_diagnostics_json(document);
    for diagnostic in diagnostics {
        if !diagnostic_intersects_lsp_range(&diagnostic, params.range) {
            continue;
        }
        actions.extend(build_canonical_compatibility_code_actions(
            document,
            &diagnostic,
        ));
        actions.extend(build_use_conflict_alias_code_actions(document, &diagnostic));
        actions.extend(build_expected_token_code_actions(document, &diagnostic));
    }
    if let Some(module) = parse_lsp_module(&document.text) {
        let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
        actions.extend(build_missing_trait_item_code_actions(
            document,
            &module,
            &report,
            params.range,
        ));
    }
    actions.truncate(20);
    JsonRpcResponse::success(id, json!(actions))
}
