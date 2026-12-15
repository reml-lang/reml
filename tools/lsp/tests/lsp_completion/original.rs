//! Handles completion. The entry point owns the candidates and borrows documents from the document store.
use super::attributes::{attribute_completion_prefix, build_attribute_completion_items};
use super::diagnostics::collect_parser_diagnostics_json;
use super::positions::lsp_position_to_byte_offset;
use super::standard_api::{
    build_execution_graph_completion_items, build_std_math_completion_items,
    build_std_parse_completion_items, completion_path_prefix,
};
use crate::lsp::protocol::JsonRpcResponse;
use crate::lsp::session::CompletionParams;
use serde_json::{json, Value};

use super::LspServerState;
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct StaticItemCompletionContext {
    pub(super) owner: String,
    pub(super) prefix: String,
    pub(super) prior_bindings: std::collections::BTreeSet<String>,
}

/// Builds the `textDocument/completion` response.
pub(super) fn build_completion_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    state: &LspServerState,
) -> JsonRpcResponse {
    let Some(params) = params else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Ok(params) = serde_json::from_value::<CompletionParams>(params) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some(document) = state.documents.get(&params.text_document.uri) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let diagnostics = collect_parser_diagnostics_json(document);
    let mut items = build_completion_items_from_diagnostics(&diagnostics);
    if let Some(context) = static_item_completion_context(
        &document.text,
        params.position.line,
        params.position.character,
    ) {
        items.extend(build_static_item_completion_items(&context));
    }
    if let Some(prefix) = attribute_completion_prefix(
        &document.text,
        params.position.line,
        params.position.character,
    ) {
        items.extend(build_attribute_completion_items(&prefix));
    }
    if let Some(prefix) = completion_path_prefix(
        &document.text,
        params.position.line,
        params.position.character,
    ) {
        items.extend(build_std_math_completion_items(&prefix));
        items.extend(build_std_parse_completion_items(&prefix));
        items.extend(build_execution_graph_completion_items(&prefix));
    }
    if let Some(prefix) = identifier_completion_prefix(
        &document.text,
        params.position.line,
        params.position.character,
    ) {
        items.extend(build_canonical_type_completion_items(&prefix));
    }
    JsonRpcResponse::success(id, json!(items))
}

/// Offers static item completion only when the cursor follows a prefix in an import like `use module::{prefix`.
pub(super) fn static_item_completion_context(
    text: &str,
    line_zero_based: u32,
    character_zero_based: u32,
) -> Option<StaticItemCompletionContext> {
    let offset = lsp_position_to_byte_offset(text, line_zero_based, character_zero_based)?;
    let before = text.get(..offset.min(text.len()))?;
    let line = before.rsplit('\n').next()?.trim_start();
    let rest = line.strip_prefix("use ")?;
    let (owner, leaves) = rest.split_once("::{")?;
    if leaves.contains('}') {
        return None;
    }
    let mut parts = leaves.split(',').map(str::trim).collect::<Vec<_>>();
    let current = parts.pop().unwrap_or_default();
    if !current.chars().all(|ch| ch.is_alphanumeric() || ch == '_') {
        return None;
    }
    let prior_bindings = parts
        .into_iter()
        .filter_map(|leaf| {
            let leaf = leaf.trim();
            leaf.split_once(" as ")
                .map(|(_, alias)| alias.trim().to_string())
                .or_else(|| (!leaf.is_empty()).then(|| leaf.to_string()))
        })
        .collect();
    let owner = owner
        .trim()
        .strip_prefix("builtin.")
        .unwrap_or(owner.trim())
        .to_string();
    Some(StaticItemCompletionContext {
        owner,
        prefix: current.to_string(),
        prior_bindings,
    })
}

/// Offers only static callable names from the canonical standard library manifest.
pub(super) fn build_static_item_completion_items(
    context: &StaticItemCompletionContext,
) -> Vec<Value> {
    use reml_contracts::stdlib_api::StdApiCategory;

    let owner_prefix = format!("{}.", context.owner);
    reml_contracts::stdlib_api::manifest()
        .entries
        .into_iter()
        .filter(|entry| entry.category == StdApiCategory::Value)
        .filter_map(|entry| {
            let leaf = entry.source_path.strip_prefix(&owner_prefix)?;
            if leaf.contains('.') || !leaf.starts_with(&context.prefix) {
                return None;
            }
            let insert_text = if context.prior_bindings.contains(leaf) {
                format!("{leaf} as {leaf}_item")
            } else {
                leaf.to_string()
            };
            let id = entry.id().expect("value entries have StdApiId");
            Some(json!({
                "label": leaf,
                "kind": 3,
                "detail": format!("static callable {}", entry.source_path),
                "insertText": insert_text,
                "data": {
                    "canonicalPath": entry.source_path,
                    "stdApiId": id,
                    "importKind": "static_item"
                }
            }))
        })
        .collect()
}

pub(super) fn identifier_completion_prefix(
    text: &str,
    line: u32,
    character: u32,
) -> Option<String> {
    let offset = lsp_position_to_byte_offset(text, line, character)?;
    let bytes = text.as_bytes();
    let mut start = offset.min(bytes.len());
    while start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
        start -= 1;
    }
    text.get(start..offset).map(str::to_string)
}

pub(super) fn build_canonical_type_completion_items(prefix: &str) -> Vec<Value> {
    let profile = crate::lsp::canonical_profile().profile();
    profile
        .entries
        .iter()
        .filter(|entry| {
            entry.role
                == reml_contracts::canonical_language_profile::SemanticRole::BuiltinTypeName
                && entry.canonical_spelling.starts_with(prefix)
        })
        .map(|entry| {
            json!({
                "label": entry.canonical_spelling,
                "kind": 7,
                "insertText": entry.canonical_spelling,
                "detail": format!("Reml canonical type; profile={}/{}", profile.profile_id, profile.version),
                "data": {
                    "canonicalEntryId": entry.id,
                    "profileId": profile.profile_id,
                    "profileVersion": profile.version,
                }
            })
        })
        .collect()
}

/// Builds completion candidates from a diagnostic's expected alternatives.
pub(super) fn build_completion_items_from_diagnostics(diagnostics: &[Value]) -> Vec<Value> {
    let mut seen = std::collections::BTreeSet::<String>::new();
    let mut items = Vec::new();
    for diagnostic in diagnostics {
        let alternatives = diagnostic
            .get("expected")
            .and_then(|value| value.get("alternatives"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for token in alternatives {
            let Some(label) = token.get("label").and_then(Value::as_str) else {
                continue;
            };
            if !seen.insert(label.to_string()) {
                continue;
            }
            let kind = token.get("kind").and_then(Value::as_str).unwrap_or("token");
            let lsp_kind = match kind {
                "keyword" => 14,
                "class" => 7,
                _ => 1,
            };
            items.push(json!({
                "label": label,
                "kind": lsp_kind,
                "detail": format!("reml_frontend expected {kind}"),
            }));
        }
    }
    items
}
