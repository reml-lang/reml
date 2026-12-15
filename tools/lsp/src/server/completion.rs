//! Handles completion. The entry point owns the candidates and borrows documents from the document store.
use super::attributes::{attribute_completion_prefix, build_attribute_completion_items};
use super::positions::{call_prefix_at_position, lsp_position_to_byte_offset};
use super::standard_api::{
    build_execution_graph_completion_items, build_std_math_completion_items,
    build_std_parse_completion_items, build_storage_completion_items, completion_path_prefix,
};
use super::{api_discovery, diagnostics::parser_diagnostics_json, project::ProjectContext};
use crate::lsp::protocol::JsonRpcResponse;
use crate::lsp::session::{CompletionParams, DocumentStore};
use serde_json::{json, Value};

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
    documents: &DocumentStore,
    project: &ProjectContext,
) -> JsonRpcResponse {
    let Some(params) = params else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Ok(params) = serde_json::from_value::<CompletionParams>(params) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some(document) = documents.get(&params.text_document.uri) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let mut parsed = document.parse();
    let discovery = api_discovery::complete(
        &document.text,
        &parsed,
        params.position.line,
        params.position.character,
        project,
    );
    let mut api_items = match discovery {
        Some(completion) if completion.qualified => {
            let specialized = completion_path_prefix(
                &document.text,
                params.position.line,
                params.position.character,
            )
            .map_or_else(Vec::new, |prefix| specialized_completion_items(&prefix));
            if specialized.is_empty() {
                return JsonRpcResponse::success(id, json!(completion.items));
            }
            Vec::new()
        }
        Some(completion) => completion.items,
        None => Vec::new(),
    };
    if let Some(items) = c_struct_field_completions(&params, documents, project) {
        return JsonRpcResponse::success(id, json!(items));
    }
    let diagnostics = parser_diagnostics_json(document, std::mem::take(&mut parsed.diagnostics));
    let mut items = build_completion_items_from_diagnostics(&diagnostics);
    if let Some(labels) = call_label_completions(&params, documents, project, &parsed) {
        items.extend(labels);
    }
    append_source_completion_items(
        &document.text,
        params.position.line,
        params.position.character,
        &mut items,
    );
    items.extend(super::propagation::completions(
        &document.text,
        params.position.line,
        params.position.character,
    ));
    api_items.extend(items);
    JsonRpcResponse::success(id, json!(api_items))
}

fn c_struct_field_completions(
    params: &CompletionParams,
    documents: &DocumentStore,
    project: &ProjectContext,
) -> Option<Vec<Value>> {
    let uri = &params.text_document.uri;
    let source = &documents.get(uri)?.text;
    let caret =
        lsp_position_to_byte_offset(source, params.position.line, params.position.character)?;
    let start = source[..caret]
        .char_indices()
        .rev()
        .take_while(|(_, ch)| *ch == '_' || unicode_ident::is_xid_continue(*ch))
        .last()
        .map_or(caret, |(index, _)| index);
    if !source[..start].ends_with('.') {
        return None;
    }
    let suffix = source[caret..]
        .char_indices()
        .take_while(|(_, ch)| *ch == '_' || unicode_ident::is_xid_continue(*ch))
        .last()
        .map_or(0, |(index, ch)| index + ch.len_utf8());
    let probe = "__reml_completion_field";
    let mut completed = source.to_owned();
    completed.replace_range(start..caret + suffix, probe);
    let parsed = crate::analysis::analyze_source(&completed);
    let span = crate::Span::new(
        u32::try_from(start).ok()?,
        u32::try_from(start + probe.len()).ok()?,
    );
    let fields =
        project.inspect_c_struct_fields(documents, uri, &parsed, &completed, probe, span)?;
    let prefix = &source[start..caret];
    Some(
        fields
            .into_iter()
            .filter(|field| field.starts_with(prefix))
            .map(|field| json!({ "label": field, "kind": 5 }))
            .collect(),
    )
}

fn call_label_completions(
    params: &CompletionParams,
    documents: &DocumentStore,
    project: &ProjectContext,
    parsed: &crate::parser::ParseResult<crate::parser::ast::Module>,
) -> Option<Vec<Value>> {
    let uri = &params.text_document.uri;
    let source = &documents.get(uri)?.text;
    let line = params.position.line;
    let character = params.position.character;
    let call = call_prefix_at_position(source, line, character)?;
    let arguments = call.arguments;
    let prefix = arguments.rsplit(',').next()?.trim_start();
    if !prefix
        .chars()
        .all(|ch| ch == '_' || unicode_ident::is_xid_continue(ch))
    {
        return None;
    }
    let labels = project.inspect_call_labels(documents, uri, parsed, source, call.callee)?;
    let span = crate::Span::new(
        u32::try_from(call.callee_end - call.callee.len()).ok()?,
        u32::try_from(call.callee_end).ok()?,
    );
    Some(
        labels
            .get(&span)?
            .iter()
            .filter(|label| label.starts_with(prefix) && !arguments.contains(&format!("{label}:")))
            .map(|label| json!({"label": label, "kind": 5, "insertText": format!("{label}: ")}))
            .collect(),
    )
}

fn specialized_completion_items(prefix: &str) -> Vec<Value> {
    let mut items = build_std_math_completion_items(prefix);
    items.extend(build_std_parse_completion_items(prefix));
    items.extend(build_execution_graph_completion_items(prefix));
    items.extend(build_storage_completion_items(prefix));
    items
}

/// Offers static item completion after a prefix in a grouped import such as `use std.module.{prefix`.
pub(super) fn static_item_completion_context(
    text: &str,
    line_zero_based: u32,
    character_zero_based: u32,
) -> Option<StaticItemCompletionContext> {
    let (owner, leaves) = static_import_leaves(text, line_zero_based, character_zero_based)?;
    let mut parts = leaves.split(',').map(str::trim).collect::<Vec<_>>();
    let current = parts.pop().unwrap_or_default();
    if !current.chars().all(|ch| ch.is_alphanumeric() || ch == '_') {
        return None;
    }
    let prior_bindings = parts.into_iter().filter_map(static_prior_binding).collect();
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
            static_item_completion_item(
                entry,
                &owner_prefix,
                &context.prefix,
                &context.prior_bindings,
            )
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
            entry.role == reml_contracts::canonical_language_profile::SemanticRole::BuiltinTypeName
                && entry.canonical_spelling.starts_with(prefix)
        })
        .map(|entry| canonical_type_completion_item(entry, profile))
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
            append_diagnostic_completion_item(&token, &mut seen, &mut items);
        }
    }
    items
}

fn append_source_completion_items(source: &str, line: u32, character: u32, items: &mut Vec<Value>) {
    if let Some(context) = static_item_completion_context(source, line, character) {
        items.extend(build_static_item_completion_items(&context));
    }
    append_attribute_completions(source, line, character, items);
    if let Some(prefix) = completion_path_prefix(source, line, character) {
        items.extend(specialized_completion_items(&prefix));
    }
    if let Some(prefix) = identifier_completion_prefix(source, line, character) {
        items.extend(build_canonical_type_completion_items(&prefix));
    }
}

fn append_attribute_completions(source: &str, line: u32, character: u32, items: &mut Vec<Value>) {
    // 単独形しかない文書では候補位置以外で字句解析を行わない。
    if !source.contains('[') && attribute_completion_prefix(source, line, character).is_none() {
        return;
    }
    if let Some(name) = lsp_position_to_byte_offset(source, line, character)
        .and_then(|offset| crate::attribute_syntax::attribute_name(source, offset))
    {
        let range = super::positions::span_to_lsp_range(name.range, source);
        for mut item in build_attribute_completion_items(name.prefix) {
            if name.grouped {
                item["label"] = item["data"]["canonicalAttribute"].clone();
                item["insertText"] = item["label"].clone();
            }
            item["textEdit"] = json!({"range": range, "newText": item["insertText"]});
            items.push(item);
        }
    }
}

fn static_import_leaves(
    text: &str,
    line_zero_based: u32,
    character_zero_based: u32,
) -> Option<(&str, &str)> {
    let offset = lsp_position_to_byte_offset(text, line_zero_based, character_zero_based)?;
    let before = text.get(..offset.min(text.len()))?;
    let line = before.rsplit('\n').next()?.trim_start();
    let rest = line
        .strip_prefix("pub ")
        .unwrap_or(line)
        .strip_prefix("use ")?;
    let (owner, leaves) = rest.split_once('{')?;
    let owner = owner.trim_end();
    let owner = owner
        .strip_suffix('.')
        .or_else(|| owner.strip_suffix("::"))?;
    if leaves.contains('}') {
        return None;
    }
    Some((owner, leaves))
}

fn static_prior_binding(leaf: &str) -> Option<String> {
    let leaf = leaf.trim();
    leaf.split_once(" as ")
        .map(|(_, alias)| alias.trim().to_string())
        .or_else(|| (!leaf.is_empty()).then(|| leaf.to_string()))
}

fn static_item_completion_item(
    entry: reml_contracts::stdlib_api::StdApiEntry,
    owner_prefix: &str,
    prefix: &str,
    prior_bindings: &std::collections::BTreeSet<String>,
) -> Option<Value> {
    let leaf = entry.source_path.strip_prefix(owner_prefix)?;
    if leaf.contains('.') || !leaf.starts_with(prefix) {
        return None;
    }
    let insert_text = if prior_bindings.contains(leaf) {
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
}

fn canonical_type_completion_item(
    entry: &reml_contracts::canonical_language_profile::CanonicalEntry,
    profile: &reml_contracts::canonical_language_profile::CanonicalLanguageProfile,
) -> Value {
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
}

fn append_diagnostic_completion_item(
    token: &Value,
    seen: &mut std::collections::BTreeSet<String>,
    items: &mut Vec<Value>,
) {
    let Some(label) = token.get("label").and_then(Value::as_str) else {
        return;
    };
    if !seen.insert(label.to_string()) {
        return;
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
