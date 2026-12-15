//! Finds implementations using borrowed documents and the verified dependency catalog.
use super::positions::{lsp_position_to_byte_offset, span_to_lsp_range};
use super::symbol_lookup::{extract_identifier_at_position, trait_item_name_span};
use super::{parse_lsp_module, JSONRPC_DEPENDENCY_SOURCE_UNAVAILABLE};
use crate::lsp::protocol::{JsonRpcError, JsonRpcResponse};
use crate::lsp::session::DefinitionParams;
use crate::parser::ast::{DeclKind, ImplItem, Module};
use crate::Span;
use serde_json::{json, Value};

use super::LspServerState;
/// Builds the `textDocument/implementation` response.
pub(super) fn build_implementation_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    state: &LspServerState,
) -> JsonRpcResponse {
    let Some(params) = params else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Ok(params) = serde_json::from_value::<DefinitionParams>(params) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some(document) = state.documents.get(&params.text_document.uri) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some(symbol) = extract_identifier_at_position(
        &document.text,
        params.position.line,
        params.position.character,
    ) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some(origin_module) = parse_lsp_module(&document.text) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let (targets, item_query) = resolve_trait_implementation_query(&origin_module, &symbol);
    if targets.is_empty() {
        if let Some(unavailable) = dependency_implementation_source_unavailable(
            state,
            &document.text,
            params.position.line,
            params.position.character,
        ) {
            return JsonRpcResponse::failure(
                id,
                JsonRpcError::new(
                    JSONRPC_DEPENDENCY_SOURCE_UNAVAILABLE,
                    "Dependency implementation source is unavailable",
                    Some(unavailable),
                ),
            );
        }
        return JsonRpcResponse::success(id, json!([]));
    }

    let mut locations = Vec::new();
    for (uri, open_document) in state.documents.iter() {
        let Some(module) = parse_lsp_module(&open_document.text) else {
            continue;
        };
        for span in find_trait_implementation_spans_for(
            &module,
            &targets,
            item_query.then_some(symbol.as_str()),
        ) {
            locations.push(json!({
                "uri": uri,
                "range": span_to_lsp_range(span, &open_document.text),
            }));
        }
    }
    locations.sort_by_key(|location| location.to_string());
    JsonRpcResponse::success(id, json!(locations))
}

/// Looks up `Alias::Trait` or `Alias::Trait::item` at the cursor in the dependency catalog.
/// Returns a structured reason when an artifact has no source map for a location.
pub(super) fn dependency_implementation_source_unavailable(
    state: &LspServerState,
    source: &str,
    line: u32,
    character: u32,
) -> Option<Value> {
    let segments = qualified_path_at_position(source, line, character)?;
    if segments.len() < 2 {
        return None;
    }
    let alias = &segments[0];
    let trait_name = &segments[1];
    let entry = state
        .dependency_traits
        .iter()
        .find(|entry| &entry.alias == alias)?;
    let exported_trait = entry
        .artifact
        .traits
        .iter()
        .find(|exported| &exported.identity.declaration_name == trait_name)?;
    let mut impl_identities = entry
        .artifact
        .impls
        .iter()
        .filter(|implementation| implementation.trait_identity == exported_trait.identity)
        .map(|implementation| implementation.impl_identity.clone())
        .collect::<Vec<_>>();
    if impl_identities.is_empty() {
        return None;
    }
    impl_identities.sort();
    Some(json!({
        "code": "typeclass.lsp.source_unavailable",
        "reason": "dependency_source_not_attached",
        "alias": entry.alias,
        "packageIdentity": entry.artifact.package.canonical_id(),
        "traitIdentity": exported_trait.identity.canonical_id(),
        "implIdentities": impl_identities,
    }))
}

/// Returns the `::`-separated identifier path containing the cursor.
pub(super) fn qualified_path_at_position(
    source: &str,
    line: u32,
    character: u32,
) -> Option<Vec<String>> {
    let offset = lsp_position_to_byte_offset(source, line, character)?;
    let bytes = source.as_bytes();
    let mut start = offset.min(bytes.len());
    while start > 0 && is_qualified_path_byte(bytes[start - 1]) {
        start -= 1;
    }
    let mut end = offset.min(bytes.len());
    while end < bytes.len() && is_qualified_path_byte(bytes[end]) {
        end += 1;
    }
    let segments = source[start..end]
        .split("::")
        .filter(|segment| !segment.is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>();
    (!segments.is_empty()).then_some(segments)
}

pub(super) fn is_qualified_path_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b':'
}

pub(super) fn resolve_trait_implementation_query(
    module: &Module,
    symbol: &str,
) -> (std::collections::BTreeSet<String>, bool) {
    let mut targets = std::collections::BTreeSet::new();
    let mut item_query = false;
    for decl in &module.decls {
        let DeclKind::Trait(trait_decl) = &decl.kind else {
            continue;
        };
        if trait_decl.name.name == symbol {
            targets.insert(trait_decl.name.name.clone());
        }
        if trait_decl
            .items
            .iter()
            .any(|item| trait_item_name_span(item).0 == symbol)
        {
            targets.insert(trait_decl.name.name.clone());
            item_query = true;
        }
    }
    (targets, item_query)
}

pub(super) fn find_trait_implementation_spans_for(
    module: &Module,
    targets: &std::collections::BTreeSet<String>,
    item_query: Option<&str>,
) -> Vec<Span> {
    let mut spans = Vec::new();
    for decl in &module.decls {
        let DeclKind::Impl(impl_decl) = &decl.kind else {
            continue;
        };
        let Some(trait_ref) = &impl_decl.trait_ref else {
            continue;
        };
        if !targets.contains(&trait_ref.name.name) {
            continue;
        }
        if let Some(item_name) = item_query {
            spans.extend(
                impl_decl
                    .items
                    .iter()
                    .filter_map(impl_item_name_span)
                    .filter_map(|(name, span)| (name == item_name).then_some(span)),
            );
        } else {
            spans.push(trait_ref.name.span);
        }
    }
    spans.sort_by_key(|span| (span.start, span.end));
    spans.dedup();
    spans
}

pub(super) fn impl_item_name_span(item: &ImplItem) -> Option<(&str, Span)> {
    match item {
        ImplItem::Function(function) => Some((&function.name.name, function.name.span)),
        ImplItem::Decl(decl) => match &decl.kind {
            DeclKind::Fn { signature } => Some((&signature.name.name, signature.name.span)),
            DeclKind::Const { name, .. } => Some((&name.name, name.span)),
            DeclKind::Type { decl } => Some((&decl.name.name, decl.name.span)),
            _ => None,
        },
    }
}
