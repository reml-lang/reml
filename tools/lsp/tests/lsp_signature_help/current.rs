//! Finds the call site and renders signature help from borrowed documents.
use super::positions::lsp_position_to_byte_offset;
use crate::lsp::{
    protocol::JsonRpcResponse,
    session::{DefinitionParams, DocumentStore},
};
use crate::lsp_regression_tests::shared::is_ident_byte;
use crate::parser::{
    ast::{
        Decl, DeclKind, ExternItem, Function, FunctionSignature, Ident, ImplItem, Module,
        TraitDecl, TraitItemKind,
    },
    ParserDriver, ParserOptions, RunConfig,
};
use serde_json::{json, Value};

pub(super) struct CallContext {
    pub(super) callee: String,
    pub(super) active_parameter: usize,
}

/// Builds the `textDocument/signatureHelp` response.
pub(super) fn build_signature_help_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    documents: &DocumentStore,
) -> JsonRpcResponse {
    let Some(params) = params else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    let Ok(params) = serde_json::from_value::<DefinitionParams>(params) else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    let Some(document) = documents.get(&params.text_document.uri) else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    let Some(call) = find_call_context_at_position(
        &document.text,
        params.position.line,
        params.position.character,
    ) else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    let run_config = RunConfig::default();
    let options = ParserOptions::from_run_config(&run_config);
    let parse_result =
        ParserDriver::parse_with_options_and_run_config(&document.text, options, run_config);
    let Some(module) = parse_result.value.as_ref() else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    let signatures = build_signature_help_items(module, &call.callee);
    if signatures.is_empty() {
        return JsonRpcResponse::success(id, Value::Null);
    }
    JsonRpcResponse::success(
        id,
        json!({
            "signatures": signatures,
            "activeSignature": 0,
            "activeParameter": call.active_parameter,
        }),
    )
}

pub(super) fn find_call_context_at_position(
    text: &str,
    line_zero_based: u32,
    character_zero_based: u32,
) -> Option<CallContext> {
    let offset = lsp_position_to_byte_offset(text, line_zero_based, character_zero_based)?;
    let before_cursor = &text[..offset.min(text.len())];
    let mut paren_stack = Vec::new();
    scan_open_parens(before_cursor, &mut paren_stack);
    let open_paren = *paren_stack.last()?;
    let callee = extract_callee_before_open_paren(before_cursor, open_paren)?;
    let active_parameter = active_parameter_index(&before_cursor[open_paren + 1..]);
    Some(CallContext {
        callee,
        active_parameter,
    })
}

pub(super) fn extract_callee_before_open_paren(text: &str, open_paren: usize) -> Option<String> {
    let prefix = &text[..open_paren];
    let trimmed_end = prefix.trim_end_matches(char::is_whitespace);
    if trimmed_end.is_empty() {
        return None;
    }
    let bytes = trimmed_end.as_bytes();
    let mut end = bytes.len();
    while end > 0 && is_ident_byte(bytes[end - 1]) {
        end -= 1;
    }
    if end == bytes.len() {
        return None;
    }
    let name = &trimmed_end[end..];
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

pub(super) fn active_parameter_index(argument_text: &str) -> usize {
    let mut depth = 0_i32;
    let mut index = 0_usize;
    for ch in argument_text.chars() {
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => index += 1,
            _ => {}
        }
    }
    index
}

pub(super) fn build_signature_help_items(module: &Module, callee: &str) -> Vec<Value> {
    let mut signatures = Vec::new();
    for function in &module.functions {
        if function.binding_key() == callee || function.name.name == callee {
            signatures.push(signature_help_item_from_function(function));
        }
    }
    for decl in &module.decls {
        collect_signature_help_items_from_decl(decl, callee, &mut signatures);
    }
    signatures
}

pub(super) fn collect_signature_help_items_from_decl(
    decl: &Decl,
    callee: &str,
    output: &mut Vec<Value>,
) {
    match &decl.kind {
        DeclKind::Fn { signature } => {
            if signature.binding_key() == callee || signature.name.name == callee {
                output.push(signature_help_item_from_signature(signature));
            }
        }
        DeclKind::Extern { functions, .. } => {
            append_extern_signature_items(functions, callee, output)
        }
        DeclKind::Trait(trait_decl) => append_trait_signature_items(trait_decl, callee, output),
        DeclKind::Impl(impl_decl) => {
            for item in &impl_decl.items {
                match item {
                    ImplItem::Function(function)
                        if function.binding_key() == callee || function.name.name == callee =>
                    {
                        output.push(signature_help_item_from_function(function));
                    }
                    ImplItem::Decl(decl) => {
                        collect_signature_help_items_from_decl(decl, callee, output);
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

pub(super) fn signature_help_item_from_function(function: &Function) -> Value {
    let label = function_signature_label(
        &function.name.name,
        &function.generics,
        &function.params,
        function.ret_type.as_ref(),
        function.is_async,
        function.is_unsafe,
    );
    let parameters = function
        .params
        .iter()
        .map(|param| json!({ "label": param_label(param) }))
        .collect::<Vec<_>>();
    json!({
        "label": label,
        "parameters": parameters,
    })
}

pub(super) fn signature_help_item_from_signature(signature: &FunctionSignature) -> Value {
    let parameters = signature
        .params
        .iter()
        .map(|param| json!({ "label": param_label(param) }))
        .collect::<Vec<_>>();
    json!({
        "label": signature.render(),
        "parameters": parameters,
    })
}

pub(super) fn function_signature_label(
    name: &str,
    generics: &[Ident],
    params: &[crate::parser::ast::Param],
    ret_type: Option<&crate::parser::ast::TypeAnnot>,
    is_async: bool,
    is_unsafe: bool,
) -> String {
    let generic_label = signature_generics_label(generics);
    let ret = signature_return_label(ret_type);
    let async_prefix = if is_async { "async " } else { "" };
    let unsafe_prefix = if is_unsafe { "unsafe " } else { "" };
    format!(
        "{async_prefix}{unsafe_prefix}fn {name}{generic_label}({}){ret}",
        params
            .iter()
            .map(param_label)
            .collect::<Vec<_>>()
            .join(", ")
    )
}

pub(super) fn param_label(param: &crate::parser::ast::Param) -> String {
    let mut label = param.pattern.render();
    if let Some(ty) = &param.type_annotation {
        label.push_str(&format!(": {}", ty.render()));
    }
    if let Some(default) = &param.default {
        label.push_str(&format!(" = {}", default.render()));
    }
    label
}

fn scan_open_parens(before_cursor: &str, paren_stack: &mut Vec<usize>) {
    for (byte_index, ch) in before_cursor.char_indices() {
        match ch {
            '(' => paren_stack.push(byte_index),
            ')' => {
                paren_stack.pop();
            }
            _ => {}
        }
    }
}

fn append_extern_signature_items(functions: &[ExternItem], callee: &str, output: &mut Vec<Value>) {
    for function in functions {
        let signature = &function.signature;
        if signature.binding_key() == callee || signature.name.name == callee {
            output.push(signature_help_item_from_signature(signature));
        }
    }
}

fn append_trait_signature_items(trait_decl: &TraitDecl, callee: &str, output: &mut Vec<Value>) {
    for item in &trait_decl.items {
        if let TraitItemKind::Function { signature, .. } = &item.kind {
            if signature.binding_key() == callee || signature.name.name == callee {
                output.push(signature_help_item_from_signature(signature));
            }
        }
    }
}

fn signature_generics_label(generics: &[Ident]) -> String {
    if generics.is_empty() {
        String::new()
    } else {
        format!(
            "<{}>",
            generics
                .iter()
                .map(|ident| ident.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}

fn signature_return_label(ret_type: Option<&crate::parser::ast::TypeAnnot>) -> String {
    ret_type
        .map(|ty| format!(" -> {}", ty.render()))
        .unwrap_or_default()
}
