//! Finds the call site and renders signature help from borrowed documents.
use super::code_actions::resolved_primitive_replacements;
use super::positions::call_prefix_at_position;
use super::project::ProjectContext;
use crate::lsp::{
    protocol::JsonRpcResponse,
    session::{DefinitionParams, DocumentStore, OpenDocument},
};
use crate::parser::ast::{
    Decl, DeclKind, ExternItem, Function, FunctionSignature, Ident, ImplItem, Module, TraitDecl,
    TraitItemKind,
};
use crate::parser::ParseResult;
use serde_json::{json, Value};

/// Builds the `textDocument/signatureHelp` response.
pub(super) fn build_signature_help_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    documents: &DocumentStore,
    project: &ProjectContext,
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
    let Some(call) = call_prefix_at_position(
        &document.text,
        params.position.line,
        params.position.character,
    ) else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    let parse_result = document.parse();
    let Some(module) = parse_result.value.as_ref() else {
        return JsonRpcResponse::success(id, Value::Null);
    };
    let canonical = signature_display_module(document, documents, project, &parse_result);
    let signatures = build_signature_help_items(canonical.as_ref().unwrap_or(module), call.callee);
    if signatures.is_empty() {
        return JsonRpcResponse::success(id, Value::Null);
    }
    JsonRpcResponse::success(
        id,
        json!({
            "signatures": signatures,
            "activeSignature": 0,
            "activeParameter": active_parameter_index(call.arguments),
        }),
    )
}

fn signature_display_module(
    document: &OpenDocument,
    documents: &DocumentStore,
    project: &ProjectContext,
    parsed: &ParseResult<Module>,
) -> Option<Module> {
    if !parsed.syntax_accepted() {
        return None;
    }
    let mut edits = resolved_primitive_replacements(
        document,
        documents,
        project,
        parsed,
        parsed.compatibility_syntax.iter(),
    );
    if edits.is_empty() {
        return None;
    }
    edits.sort_by_key(|(occurrence, _)| std::cmp::Reverse(occurrence.span.start));
    let mut display = document.clone();
    for (occurrence, canonical) in edits {
        let span = occurrence.span.start as usize..occurrence.span.end as usize;
        if display.text.get(span.clone())? != occurrence.spelling {
            return None;
        }
        display.text.replace_range(span, canonical);
    }
    let displayed = display.parse();
    displayed
        .syntax_accepted()
        .then_some(displayed.value)
        .flatten()
}

fn active_parameter_index(argument_text: &str) -> usize {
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

fn build_signature_help_items(module: &Module, callee: &str) -> Vec<Value> {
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

fn collect_signature_help_items_from_decl(decl: &Decl, callee: &str, output: &mut Vec<Value>) {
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

fn signature_help_item_from_function(function: &Function) -> Value {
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

fn signature_help_item_from_signature(signature: &FunctionSignature) -> Value {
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

fn function_signature_label(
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

fn param_label(param: &crate::parser::ast::Param) -> String {
    param.render()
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
