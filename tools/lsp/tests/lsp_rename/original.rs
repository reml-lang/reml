//! Seven reference rename helpers and two definitions from before the split, using production shared helpers.
use super::positions::{lsp_position_to_byte_offset, span_to_lsp_range};
use super::symbol_lookup::extract_identifier_at_position;
use super::*;
use crate::lsp::session::RenameParams;
use crate::lsp_regression_tests::shared::is_ident_byte;
use crate::parser::ast::UseTree;
use serde_json::Map;
fn build_identifier_reference_locations(
    documents: &DocumentStore,
    symbol: &str,
    excluded: Option<&(String, Value)>,
) -> Vec<Value> {
    references::build_identifier_reference_locations(documents, symbol, excluded)
}
use super::references::collect_identifier_locations_in_document;

pub(super) struct ImportedStaticBinding {
    definition_name: String,
    binding_span: Span,
    has_alias: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum RenameNamespace {
    Plain,
    Static,
    Value,
}

/// Builds the `textDocument/rename` response.
pub(super) fn build_rename_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    state: &LspServerState,
) -> JsonRpcResponse {
    let Some(params) = params else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    let Ok(params) = serde_json::from_value::<RenameParams>(params) else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    let new_name = params.new_name.trim();
    if !is_rename_identifier(new_name) {
        return JsonRpcResponse::success(id, Value::Null);
    }
    let Some(document) = state.documents.get(&params.text_document.uri) else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    let Some(symbol) = extract_identifier_at_position(
        &document.text,
        params.position.line,
        params.position.character,
    ) else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    if !is_rename_identifier(&symbol) || symbol == new_name {
        return JsonRpcResponse::success(id, Value::Null);
    }

    if let Some(edit) = build_imported_static_rename_edit(
        &params.text_document.uri,
        &document.text,
        &symbol,
        new_name,
    ) {
        return JsonRpcResponse::success(id, edit);
    }

    let rename_namespace = lsp_position_to_byte_offset(
        &document.text,
        params.position.line,
        params.position.character,
    )
    .map(|offset| rename_namespace_at_offset(&document.text, offset))
    .unwrap_or(RenameNamespace::Plain);
    let locations = build_identifier_reference_locations(&state.documents, &symbol, None)
        .into_iter()
        .filter(|location| rename_location_namespace(state, location) == rename_namespace)
        .collect::<Vec<_>>();
    if locations.is_empty() {
        return JsonRpcResponse::success(id, Value::Null);
    }
    JsonRpcResponse::success(id, build_workspace_edit_from_locations(locations, new_name))
}

pub(super) fn build_imported_static_rename_edit(
    uri: &str,
    source: &str,
    symbol: &str,
    new_name: &str,
) -> Option<Value> {
    let binding = imported_static_binding(source, symbol)?;
    let mut locations = Vec::new();
    collect_identifier_locations_in_document(uri, source, symbol, None, &mut locations);
    let binding_range = span_to_lsp_range(binding.binding_span, source);
    let edits = locations
        .into_iter()
        .filter_map(|location| {
            let range = location.get("range")?.clone();
            let replacement = if range == binding_range && !binding.has_alias {
                format!("{} as {new_name}", binding.definition_name)
            } else {
                new_name.to_string()
            };
            Some(json!({ "range": range, "newText": replacement }))
        })
        .collect::<Vec<_>>();
    (!edits.is_empty()).then(|| json!({ "changes": { uri: edits } }))
}

pub(super) fn imported_static_binding(
    source: &str,
    local_name: &str,
) -> Option<ImportedStaticBinding> {
    let module = ParserDriver::parse(source).value?;
    module
        .uses
        .iter()
        .find_map(|declaration| match &declaration.tree {
            UseTree::Item { item, alias, .. }
                if alias.as_ref().unwrap_or(item).name == local_name =>
            {
                let binding = alias.as_ref().unwrap_or(item);
                Some(ImportedStaticBinding {
                    definition_name: item.name.clone(),
                    binding_span: binding.span,
                    has_alias: alias.is_some(),
                })
            }
            UseTree::StaticItems { items, .. } => items.iter().find_map(|item| {
                let definition = item.name.as_ref()?;
                let binding = item.alias.as_ref().unwrap_or(definition);
                (binding.name == local_name).then(|| ImportedStaticBinding {
                    definition_name: definition.name.clone(),
                    binding_span: binding.span,
                    has_alias: item.alias.is_some(),
                })
            }),
            _ => None,
        })
}

pub(super) fn rename_namespace_at_offset(source: &str, offset: usize) -> RenameNamespace {
    use crate::parser::path_syntax::PathSyntaxNode;

    let Ok(offset) = u32::try_from(offset) else {
        return RenameNamespace::Plain;
    };
    let parsed = ParserDriver::parse(source);
    parsed
        .path_syntax
        .iter()
        .find_map(|node| match node {
            PathSyntaxNode::StaticSelect(selection)
            | PathSyntaxNode::TypeOwner(selection)
            | PathSyntaxNode::WitnessOwner(selection)
                if selection.item.span.start <= offset && offset <= selection.item.span.end =>
            {
                Some(RenameNamespace::Static)
            }
            PathSyntaxNode::ValueMember(selection)
                if selection.item.span.start <= offset && offset <= selection.item.span.end =>
            {
                Some(RenameNamespace::Value)
            }
            _ => None,
        })
        .unwrap_or(RenameNamespace::Plain)
}

pub(super) fn rename_location_namespace(
    state: &LspServerState,
    location: &Value,
) -> RenameNamespace {
    let Some(uri) = location.get("uri").and_then(Value::as_str) else {
        return RenameNamespace::Plain;
    };
    let Some(document) = state.documents.get(uri) else {
        return RenameNamespace::Plain;
    };
    let Some(start) = location.pointer("/range/start") else {
        return RenameNamespace::Plain;
    };
    let Some(line) = start
        .get("line")
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
    else {
        return RenameNamespace::Plain;
    };
    let Some(character) = start
        .get("character")
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
    else {
        return RenameNamespace::Plain;
    };
    lsp_position_to_byte_offset(&document.text, line, character)
        .map(|offset| rename_namespace_at_offset(&document.text, offset))
        .unwrap_or(RenameNamespace::Plain)
}

pub(super) fn build_workspace_edit_from_locations(locations: Vec<Value>, new_name: &str) -> Value {
    let mut changes: Map<String, Value> = Map::new();
    for location in locations {
        let Some(uri) = location.get("uri").and_then(Value::as_str) else {
            continue;
        };
        let Some(range) = location.get("range").cloned() else {
            continue;
        };
        let edit = json!({
            "range": range,
            "newText": new_name,
        });
        changes
            .entry(uri.to_string())
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .expect("inserted workspace edit changes value must be array")
            .push(edit);
    }
    if changes.is_empty() {
        Value::Null
    } else {
        json!({ "changes": changes })
    }
}

pub(super) fn is_rename_identifier(value: &str) -> bool {
    let mut bytes = value.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    (first == b'_' || first.is_ascii_alphabetic())
        && bytes.all(is_ident_byte)
        && !is_reml_keyword(value)
}
