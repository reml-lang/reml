//! Handles rename requests by selecting the namespace, editing static imports, and collecting a WorkspaceEdit.
use super::imports::{
    identifier_at, import_lsp_range, import_references, is_identifier, qualified_import_root,
    reference_tokens, source_imports, standard_references, standard_target,
};
use super::is_reml_keyword;
use super::positions::lsp_position_to_byte_offset;
use super::project::ProjectContext;
use super::reexport_rename::build_public_reexport_edit;
use super::references::build_identifier_reference_locations;
use crate::lsp::protocol::JsonRpcResponse;
use crate::lsp::session::{DocumentStore, RenameParams};
use crate::parser::{ast::Module, ParseResult};
use crate::token::Token;
use crate::Span;
use serde_json::{json, Map, Value};
use std::collections::HashSet;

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
    documents: &DocumentStore,
    project: &ProjectContext,
) -> JsonRpcResponse {
    let Some(params) = params else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    let Ok(params) = serde_json::from_value::<RenameParams>(params) else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    let new_name = params.new_name.trim();
    let Some(document) = documents.get(&params.text_document.uri) else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    let parsed = document.parse();
    let tokens = reference_tokens(&parsed);
    let Some((module, token)) = parsed.value.as_ref().zip(
        lsp_position_to_byte_offset(
            &document.text,
            params.position.line,
            params.position.character,
        )
        .and_then(|offset| identifier_at(&tokens, offset)),
    ) else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    let Some(symbol) = token.lexeme.as_deref() else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    let can_be_call_label = tokens
        .windows(2)
        .any(|pair| pair[0].span == token.span && pair[1].kind == crate::token::TokenKind::Colon);
    let explicit_parameter = super::local_rename::has_explicit_parameter_name(module, symbol);
    if explicit_parameter || can_be_call_label {
        if let Some(edit) = super::local_rename::build_workspace_argument_edit(
            project,
            documents,
            &params.text_document.uri,
            token,
            new_name,
        ) {
            return JsonRpcResponse::success(id, edit);
        }
    }
    if explicit_parameter {
        let edit = super::local_rename::build_edit(
            project,
            documents,
            &params.text_document.uri,
            &parsed,
            token,
            super::local_rename::type_declaration(module, symbol),
            new_name,
        );
        return JsonRpcResponse::success(id, edit.unwrap_or(Value::Null));
    }
    let imports = source_imports(module);
    let is_imported_name = imports.iter().any(|binding| binding.local.name == symbol);
    let in_use = module
        .uses
        .iter()
        .any(|usage| usage.span.start <= token.span.start && token.span.end <= usage.span.end);
    if is_imported_name || in_use {
        let edit = build_import_rename_edit(
            &params.text_document.uri,
            &document.text,
            &parsed,
            token,
            new_name,
            Some((project, documents)),
        );
        return JsonRpcResponse::success(id, edit.unwrap_or(Value::Null));
    }
    if let Some(declaration) = super::local_rename::type_declaration(module, symbol) {
        let edit = super::local_rename::build_edit(
            project,
            documents,
            &params.text_document.uri,
            &parsed,
            token,
            Some(declaration),
            new_name,
        );
        return JsonRpcResponse::success(id, edit.unwrap_or(Value::Null));
    }
    // 省略形の値だけを改名するときは、同じ綴りのキーを保持する。
    // 候補を絞った後、実際の束縛と省略の有無は型検査の結果で判定する。
    if tokens.windows(3).any(|t| {
        use crate::token::TokenKind::*;
        t[1].lexeme.as_deref() == Some(symbol)
            && matches!(t[0].kind, LBrace | Comma)
            && matches!(t[2].kind, RBrace | Comma)
    }) {
        let uri = &params.text_document.uri;
        if let Some(edit) = super::local_rename::build_shorthand_edit(
            project, documents, uri, &parsed, token, new_name,
        ) {
            return JsonRpcResponse::success(id, edit);
        }
    }
    if !is_rename_identifier(symbol)
        || !is_rename_identifier(new_name)
        || symbol == new_name
        || qualified_import_member(&tokens, token, &imports)
        || !parsed
            .tokens
            .iter()
            .any(|outside| outside.span == token.span)
    {
        return JsonRpcResponse::success(id, Value::Null);
    }

    let locations = rename_reference_locations(documents, &document.text, &params.position, symbol);
    if locations.is_empty() {
        return JsonRpcResponse::success(id, Value::Null);
    }
    JsonRpcResponse::success(id, build_workspace_edit_from_locations(locations, new_name))
}

fn qualified_import_member(
    tokens: &[Token],
    selected: &Token,
    imports: &[super::imports::SourceImport<'_>],
) -> bool {
    qualified_import_root(tokens, selected)
        .and_then(|root| root.lexeme.as_deref())
        .is_some_and(|owner| {
            reml_api_ids::is_library_layer(owner)
                || imports.iter().any(|binding| binding.local.name == owner)
        })
}

#[cfg(test)]
pub(super) fn build_standard_import_rename_edit(
    uri: &str,
    source: &str,
    parsed: &ParseResult<Module>,
    token: &Token,
    new_name: &str,
) -> Option<Value> {
    build_import_rename_edit(uri, source, parsed, token, new_name, None)
}

fn build_import_rename_edit(
    uri: &str,
    source: &str,
    parsed: &ParseResult<Module>,
    token: &Token,
    new_name: &str,
    project: Option<(&ProjectContext, &DocumentStore)>,
) -> Option<Value> {
    let spelling = token.lexeme.as_deref()?;
    if spelling == new_name || !parsed.diagnostics.is_empty() {
        return None;
    }
    let lexed = crate::lexer::lex_source(new_name);
    let tokens = reference_tokens(parsed);
    let [new_token, _] = lexed.tokens.as_slice() else {
        return None;
    };
    if !lexed.errors.is_empty()
        || !is_identifier(new_token)
        || is_reml_keyword(new_name)
        || new_name == "_"
        || new_token.lexeme.as_deref() != Some(new_name)
        || tokens
            .iter()
            .any(|old| old.lexeme.as_deref() == Some(new_name))
    {
        return None;
    }
    let imports = source_imports(parsed.value.as_ref()?);
    let mut candidates = imports
        .iter()
        .filter(|binding| binding.local.name == spelling);
    let binding = candidates.next()?;
    if candidates.next().is_some() {
        return None;
    }
    if binding.declaration.is_pub {
        let (project, documents) = project?;
        return build_public_reexport_edit(project, documents, uri, token.span, spelling, new_name);
    }
    let inspect = || {
        let (project, documents) = project?;
        let target = project.inspect_import(documents, uri, parsed, &binding.local.name)?;
        if !target.can_rename {
            return None;
        }
        Some((target.namespace, import_references(parsed, binding, target)))
    };
    let (namespace, resolved) = if let Some(target) = standard_target(parsed, binding) {
        standard_references(parsed, binding, &target)
            .map(|references| (target.namespace, references))
            .or_else(inspect)?
    } else {
        inspect()?
    };
    if !resolved.precise {
        return None;
    }
    let mut references = resolved.spans;
    let binding_location = (binding.local.span.start, binding.local.span.end);
    references.insert(binding_location);
    if !references.contains(&(token.span.start, token.span.end)) {
        return None;
    }
    if namespace
        && tokens.iter().any(|token| {
            is_identifier(token)
                && token.lexeme.as_deref() == Some(spelling)
                && !references.contains(&(token.span.start, token.span.end))
        })
    {
        return None;
    }
    let edits = references
        .into_iter()
        .map(|(start, end)| {
            let replacement = if (start, end) == binding_location && !binding.has_alias {
                format!("{} as {new_name}", binding.definition.name)
            } else {
                new_name.to_owned()
            };
            ((start, end), replacement)
        })
        .collect::<Vec<_>>();
    if let Some(origin) = resolved.type_origin {
        let mut updated = source.to_owned();
        for ((start, end), replacement) in edits.iter().rev() {
            updated.replace_range(*start as usize..*end as usize, replacement);
        }
        let parsed = crate::analysis::analyze_source(&updated);
        let projected = parsed
            .value
            .as_ref()
            .filter(|_| parsed.diagnostics.is_empty())
            .and_then(|module| {
                let imports = source_imports(module);
                let imported = imports
                    .iter()
                    .find(|binding| binding.local.name == new_name)?;
                let standard = standard_target(&parsed, imported)
                    .and_then(|target| standard_references(&parsed, imported, &target));
                standard.or_else(|| {
                    let (project, documents) = project?;
                    let target = project
                        .inspect_updated_import(documents, uri, &parsed, &updated, new_name)?;
                    target
                        .can_rename
                        .then(|| import_references(&parsed, imported, target))
                })
            });
        if !projected.is_some_and(|references| {
            references.precise
                && references.type_origin.as_ref() == Some(&origin)
                && references.spans.len() + 1 == edits.len()
        }) {
            return None;
        }
    }
    let edits = edits
        .into_iter()
        .map(|((start, end), replacement)| {
            Some(json!({
                "range": import_lsp_range(source, Span::new(start, end))?,
                "newText": replacement
            }))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(json!({ "changes": { uri: edits } }))
}

pub(super) fn rename_namespace_at_offset(source: &str, offset: usize) -> RenameNamespace {
    let Ok(offset) = u32::try_from(offset) else {
        return RenameNamespace::Plain;
    };
    let parsed = crate::analysis::analyze_source(source);
    parsed
        .path_syntax
        .iter()
        .find_map(|node| path_node_rename_namespace(node, offset))
        .unwrap_or(RenameNamespace::Plain)
}

pub(super) fn rename_location_namespace(
    documents: &DocumentStore,
    location: &Value,
) -> RenameNamespace {
    let Some(uri) = location.get("uri").and_then(Value::as_str) else {
        return RenameNamespace::Plain;
    };
    let Some(document) = documents.get(uri) else {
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
        append_workspace_location_edit(location, new_name, &mut changes);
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
        && bytes.all(|byte| byte == b'_' || byte.is_ascii_alphanumeric())
        && !is_reml_keyword(value)
}

fn rename_reference_locations(
    documents: &DocumentStore,
    source: &str,
    position: &crate::lsp::session::Position,
    symbol: &str,
) -> Vec<Value> {
    let rename_namespace = lsp_position_to_byte_offset(source, position.line, position.character)
        .map(|offset| rename_namespace_at_offset(source, offset))
        .unwrap_or(RenameNamespace::Plain);
    let documents_with_import = documents
        .iter()
        .filter_map(|(uri, document)| {
            let parsed = document.parse();
            let module = parsed.value.as_ref()?;
            source_imports(module)
                .iter()
                .any(|binding| binding.local.name == symbol || binding.definition.name == symbol)
                .then_some(uri.as_str())
        })
        .collect::<HashSet<_>>();
    build_identifier_reference_locations(documents, symbol, None)
        .into_iter()
        .filter(|location| {
            location["uri"]
                .as_str()
                .is_some_and(|uri| !documents_with_import.contains(uri))
        })
        .filter(|location| rename_location_namespace(documents, location) == rename_namespace)
        .collect::<Vec<_>>()
}

fn path_node_rename_namespace(
    node: &crate::parser::path_syntax::PathSyntaxNode,
    offset: u32,
) -> Option<RenameNamespace> {
    use crate::parser::path_syntax::PathSyntaxNode;
    match node {
        PathSyntaxNode::StaticSelect(selection)
        | PathSyntaxNode::TypeOwner(selection)
        | PathSyntaxNode::EffectOperation(selection)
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
    }
}

fn append_workspace_location_edit(
    location: Value,
    new_name: &str,
    changes: &mut Map<String, Value>,
) {
    let Some(uri) = location.get("uri").and_then(Value::as_str) else {
        return;
    };
    let Some(range) = location.get("range").cloned() else {
        return;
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
