//! Seven reference functions for definition lookup using the production parser, AST, and document store boundary.
use super::positions::{lsp_position_to_byte_offset, span_to_lsp_range};
use super::LspServerState;
use crate::lsp::protocol::JsonRpcResponse;
use crate::lsp::session::DefinitionParams;
use crate::parser::ast::{DeclKind, Module, PatternKind, TraitItemKind, TypeDeclBody};
use crate::parser::{ParserDriver, ParserOptions, RunConfig};
use crate::Span;
use serde_json::{json, Value};

pub(super) fn identifier_byte_range_at(source: &str, offset: usize) -> Option<(usize, usize)> {
    let bytes = source.as_bytes();
    let mut start = offset.min(bytes.len());
    if start == bytes.len() || !is_ident_byte(bytes[start]) {
        start = start.checked_sub(1)?;
    }
    if !is_ident_byte(*bytes.get(start)?) {
        return None;
    }
    let mut end = start + 1;
    while start > 0 && is_ident_byte(bytes[start - 1]) {
        start -= 1;
    }
    while end < bytes.len() && is_ident_byte(bytes[end]) {
        end += 1;
    }
    Some((start, end))
}

/// Extracts the identifier at the given position.
pub(super) fn extract_identifier_at_position(
    text: &str,
    line_zero_based: u32,
    character_zero_based: u32,
) -> Option<String> {
    let offset = lsp_position_to_byte_offset(text, line_zero_based, character_zero_based)?;
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let mut start = offset.min(bytes.len().saturating_sub(1));
    if !is_ident_byte(bytes[start]) {
        if start > 0 && is_ident_byte(bytes[start - 1]) {
            start -= 1;
        } else {
            return None;
        }
    }
    while start > 0 && is_ident_byte(bytes[start - 1]) {
        start -= 1;
    }
    let mut end = start;
    while end < bytes.len() && is_ident_byte(bytes[end]) {
        end += 1;
    }
    if start >= end {
        None
    } else {
        Some(text[start..end].to_string())
    }
}

/// Finds the definition span for an identifier in the AST.
pub(super) fn find_definition_span(module: &Module, symbol: &str) -> Option<Span> {
    for function in &module.functions {
        if function.binding_key() == symbol || function.name.name == symbol {
            return Some(function.name.span);
        }
    }
    for decl in &module.decls {
        match &decl.kind {
            DeclKind::Let { pattern, .. } | DeclKind::Var { pattern, .. } => {
                if let PatternKind::Var(ident) = &pattern.kind {
                    if ident.name == symbol {
                        return Some(ident.span);
                    }
                }
            }
            DeclKind::Const { name, .. } => {
                if name.name == symbol {
                    return Some(name.span);
                }
            }
            DeclKind::Fn { signature } => {
                if signature.binding_key() == symbol || signature.name.name == symbol {
                    return Some(signature.name.span);
                }
            }
            DeclKind::Type { decl } => {
                if decl.name.name == symbol {
                    return Some(decl.name.span);
                }
                if let Some(TypeDeclBody::Sum { variants }) = &decl.body {
                    for variant in variants {
                        if variant.name.name == symbol {
                            return Some(variant.name.span);
                        }
                    }
                }
            }
            DeclKind::Struct(decl) => {
                if decl.name.name == symbol {
                    return Some(decl.name.span);
                }
            }
            DeclKind::Enum(decl) => {
                if decl.name.name == symbol {
                    return Some(decl.name.span);
                }
                for variant in &decl.variants {
                    if variant.name.name == symbol {
                        return Some(variant.name.span);
                    }
                }
            }
            DeclKind::Trait(decl) => {
                if decl.name.name == symbol {
                    return Some(decl.name.span);
                }
                for item in &decl.items {
                    let (name, span) = trait_item_name_span(item);
                    if name == symbol {
                        return Some(span);
                    }
                }
            }
            _ => {}
        }
    }
    None
}

pub(super) fn trait_item_name_span(item: &crate::parser::ast::TraitItem) -> (&str, Span) {
    match &item.kind {
        TraitItemKind::Function { signature, .. } => (&signature.name.name, signature.name.span),
        TraitItemKind::AssociatedConst { name, .. }
        | TraitItemKind::AssociatedType { name, .. } => (&name.name, name.span),
    }
}

/// Checks whether a byte can occur in an ASCII identifier.
pub(super) fn is_ident_byte(byte: u8) -> bool {
    byte == b'_' || byte.is_ascii_alphanumeric()
}

/// Builds the `textDocument/definition` response.
pub(super) fn build_definition_response(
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
    let run_config = RunConfig::default();
    let options = ParserOptions::from_run_config(&run_config);
    let parse_result =
        ParserDriver::parse_with_options_and_run_config(&document.text, options, run_config);
    let Some(module) = parse_result.value.as_ref() else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some(def_span) = find_definition_span(module, &symbol) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let range = span_to_lsp_range(def_span, &document.text);
    JsonRpcResponse::success(
        id,
        json!([{
            "uri": params.text_document.uri,
            "range": range,
        }]),
    )
}

pub(super) fn find_definition_location(
    state: &LspServerState,
    request_uri: &str,
    symbol: &str,
) -> Option<(String, Value)> {
    let document = state.documents.get(request_uri)?;
    let run_config = RunConfig::default();
    let options = ParserOptions::from_run_config(&run_config);
    let parse_result =
        ParserDriver::parse_with_options_and_run_config(&document.text, options, run_config);
    let module = parse_result.value.as_ref()?;
    let span = find_definition_span(module, symbol)?;
    Some((
        request_uri.to_string(),
        span_to_lsp_range(span, &document.text),
    ))
}
