//! Builds document symbols from AST nodes, with ranges and ordering.
use super::positions::span_to_lsp_range;
use super::{document_uri_from_params, lsp_symbol_kind};
use crate::lsp::{protocol::JsonRpcResponse, session::DocumentStore};
use crate::parser::ast::{
    ActivePatternDecl, ActorSpecDecl, Decl, DeclKind, EffectDecl, EnumDecl, Function,
    FunctionSignature, HandlerDecl, Ident, ImplDecl, ImplItem, MacroDecl, Module, ModuleHeader,
    PatternKind, StructDecl, TraitDecl, TraitItemKind, TypeDecl, TypeDeclBody, TypeRecordField,
};
use crate::Span;
use serde_json::{json, Value};

/// Builds the `textDocument/documentSymbol` response.
pub(super) fn build_document_symbol_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    documents: &DocumentStore,
) -> JsonRpcResponse {
    let Some(uri) = document_uri_from_params(params.as_ref()) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some(document) = documents.get(uri) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let parse_result = document.parse();
    let Some(module) = parse_result.value.as_ref() else {
        return JsonRpcResponse::success(id, json!([]));
    };
    JsonRpcResponse::success(id, json!(build_document_symbols(module, &document.text)))
}

/// Builds the document symbol list from an AST.
pub(super) fn build_document_symbols(module: &Module, source: &str) -> Vec<Value> {
    let mut symbols = Vec::new();

    if let Some(header) = &module.header {
        symbols.push(symbol_from_module_header(header, source));
    }
    for effect in &module.effects {
        symbols.push(symbol_from_effect_decl(effect, source));
    }
    for active_pattern in &module.active_patterns {
        symbols.push(symbol_from_active_pattern_decl(active_pattern, source));
    }
    for decl in &module.decls {
        if let Some(symbol) = symbol_from_decl(decl, source) {
            symbols.push(symbol);
        }
    }
    for function in &module.functions {
        symbols.push(symbol_from_function(function, source));
    }

    symbols.sort_by_key(document_symbol_sort_key);
    symbols
}

fn symbol_from_module_header(header: &ModuleHeader, source: &str) -> Value {
    let selection = module_header_selection_ident(header).map_or(header.span, |ident| ident.span);
    document_symbol(
        header.path.render(),
        lsp_symbol_kind::MODULE,
        header.span,
        selection,
        source,
        Vec::new(),
    )
}

fn symbol_from_decl(decl: &Decl, source: &str) -> Option<Value> {
    match &decl.kind {
        DeclKind::Let { pattern, .. } => symbol_from_variable_pattern(pattern, decl.span, source),
        DeclKind::Var { pattern, .. } => symbol_from_variable_pattern(pattern, decl.span, source),
        DeclKind::Const { name, .. } => Some(document_symbol(
            name.name.clone(),
            lsp_symbol_kind::CONSTANT,
            decl.span,
            name.span,
            source,
            Vec::new(),
        )),
        DeclKind::Fn { signature } => Some(symbol_from_function_signature(
            signature,
            decl.span,
            source,
            Vec::new(),
        )),
        DeclKind::Test(test) => symbol_from_test_decl(test, source),
        DeclKind::Type { decl: type_decl } => Some(symbol_from_type_decl(type_decl, source)),
        DeclKind::Struct(struct_decl) => Some(symbol_from_struct_decl(struct_decl, source)),
        DeclKind::Enum(enum_decl) => Some(symbol_from_enum_decl(enum_decl, source)),
        DeclKind::Trait(trait_decl) => Some(symbol_from_trait_decl(trait_decl, source)),
        DeclKind::Impl(impl_decl) => Some(symbol_from_impl_decl(impl_decl, source)),
        DeclKind::Extern {
            abi,
            functions,
            span,
        } => symbol_from_extern_decl(abi, functions, span, source),
        DeclKind::Effect(effect) => Some(symbol_from_effect_decl(effect, source)),
        DeclKind::Handler(handler) => Some(symbol_from_handler_decl(handler, source)),
        DeclKind::Module(module_decl) => Some(document_symbol(
            module_decl.path.render(),
            lsp_symbol_kind::MODULE,
            module_decl.span,
            module_decl.span,
            source,
            build_module_body_symbols(&module_decl.body, source),
        )),
        DeclKind::Macro(macro_decl) => Some(symbol_from_macro_decl(macro_decl, source)),
        DeclKind::ActorSpec(actor_spec) => Some(symbol_from_actor_spec_decl(actor_spec, source)),
    }
}

fn symbol_from_function(function: &Function, source: &str) -> Value {
    document_symbol(
        function.binding_key(),
        lsp_symbol_kind::FUNCTION,
        function.span,
        function.name.span,
        source,
        Vec::new(),
    )
}

fn symbol_from_function_signature(
    signature: &FunctionSignature,
    range_span: Span,
    source: &str,
    children: Vec<Value>,
) -> Value {
    document_symbol(
        signature.binding_key(),
        lsp_symbol_kind::FUNCTION,
        range_span,
        signature.name.span,
        source,
        children,
    )
}

fn symbol_from_type_decl(decl: &TypeDecl, source: &str) -> Value {
    let children = match &decl.body {
        Some(TypeDeclBody::Sum { variants }) => variants
            .iter()
            .map(|variant| {
                document_symbol(
                    variant.name.name.clone(),
                    lsp_symbol_kind::ENUM_MEMBER,
                    variant.span,
                    variant.name.span,
                    source,
                    Vec::new(),
                )
            })
            .collect(),
        _ => Vec::new(),
    };
    document_symbol(
        decl.name.name.clone(),
        if matches!(&decl.body, Some(TypeDeclBody::Sum { .. })) {
            lsp_symbol_kind::ENUM
        } else {
            lsp_symbol_kind::CLASS
        },
        decl.span,
        decl.name.span,
        source,
        children,
    )
}

fn symbol_from_struct_decl(decl: &StructDecl, source: &str) -> Value {
    document_symbol(
        decl.name.name.clone(),
        lsp_symbol_kind::STRUCT,
        decl.span,
        decl.name.span,
        source,
        decl.fields
            .iter()
            .map(|field| symbol_from_type_record_field(field, source))
            .collect(),
    )
}

fn symbol_from_enum_decl(decl: &EnumDecl, source: &str) -> Value {
    document_symbol(
        decl.name.name.clone(),
        lsp_symbol_kind::ENUM,
        decl.span,
        decl.name.span,
        source,
        decl.variants
            .iter()
            .map(|variant| {
                document_symbol(
                    variant.name.name.clone(),
                    lsp_symbol_kind::ENUM_MEMBER,
                    variant.span,
                    variant.name.span,
                    source,
                    Vec::new(),
                )
            })
            .collect(),
    )
}

fn symbol_from_trait_decl(decl: &TraitDecl, source: &str) -> Value {
    document_symbol(
        decl.name.name.clone(),
        lsp_symbol_kind::INTERFACE,
        decl.span,
        decl.name.span,
        source,
        decl.items
            .iter()
            .map(|item| match &item.kind {
                TraitItemKind::Function { signature, .. } => {
                    symbol_from_function_signature(signature, item.span, source, Vec::new())
                }
                TraitItemKind::AssociatedConst { name, .. } => document_symbol(
                    name.name.clone(),
                    lsp_symbol_kind::CONSTANT,
                    item.span,
                    name.span,
                    source,
                    Vec::new(),
                ),
                TraitItemKind::AssociatedType { name, .. } => document_symbol(
                    name.name.clone(),
                    lsp_symbol_kind::TYPE_PARAMETER,
                    item.span,
                    name.span,
                    source,
                    Vec::new(),
                ),
            })
            .collect(),
    )
}

fn symbol_from_impl_decl(decl: &ImplDecl, source: &str) -> Value {
    let name = decl
        .trait_ref
        .as_ref()
        .map(|trait_ref| format!("impl {} for {}", trait_ref.render(), decl.target.render()))
        .unwrap_or_else(|| format!("impl {}", decl.target.render()));
    document_symbol(
        name,
        lsp_symbol_kind::NAMESPACE,
        decl.span,
        decl.span,
        source,
        decl.items
            .iter()
            .filter_map(|item| match item {
                ImplItem::Function(function) => Some(symbol_from_function(function, source)),
                ImplItem::Decl(decl) => symbol_from_decl(decl, source),
            })
            .collect(),
    )
}

fn symbol_from_effect_decl(decl: &EffectDecl, source: &str) -> Value {
    document_symbol(
        decl.name.name.clone(),
        lsp_symbol_kind::EVENT,
        decl.span,
        decl.name.span,
        source,
        decl.operations
            .iter()
            .map(|operation| {
                document_symbol(
                    operation.name.name.clone(),
                    lsp_symbol_kind::METHOD,
                    operation.span,
                    operation.name.span,
                    source,
                    Vec::new(),
                )
            })
            .collect(),
    )
}

fn symbol_from_handler_decl(decl: &HandlerDecl, source: &str) -> Value {
    document_symbol(
        decl.name.name.clone(),
        lsp_symbol_kind::FUNCTION,
        decl.span,
        decl.name.span,
        source,
        Vec::new(),
    )
}

fn symbol_from_active_pattern_decl(decl: &ActivePatternDecl, source: &str) -> Value {
    document_symbol(
        decl.name.name.clone(),
        lsp_symbol_kind::FUNCTION,
        decl.span,
        decl.name.span,
        source,
        Vec::new(),
    )
}

fn symbol_from_macro_decl(decl: &MacroDecl, source: &str) -> Value {
    document_symbol(
        decl.name.name.clone(),
        lsp_symbol_kind::FUNCTION,
        decl.span,
        decl.name.span,
        source,
        Vec::new(),
    )
}

fn symbol_from_actor_spec_decl(decl: &ActorSpecDecl, source: &str) -> Value {
    document_symbol(
        decl.name.name.clone(),
        lsp_symbol_kind::INTERFACE,
        decl.span,
        decl.name.span,
        source,
        Vec::new(),
    )
}

fn symbol_from_type_record_field(field: &TypeRecordField, source: &str) -> Value {
    document_symbol(
        field.label.name.clone(),
        lsp_symbol_kind::FIELD,
        field.label.span,
        field.label.span,
        source,
        Vec::new(),
    )
}

fn build_module_body_symbols(body: &crate::parser::ast::ModuleBody, source: &str) -> Vec<Value> {
    let mut symbols = Vec::new();
    for effect in &body.effects {
        symbols.push(symbol_from_effect_decl(effect, source));
    }
    for function in &body.functions {
        symbols.push(symbol_from_function(function, source));
    }
    for active_pattern in &body.active_patterns {
        symbols.push(symbol_from_active_pattern_decl(active_pattern, source));
    }
    for decl in &body.decls {
        if let Some(symbol) = symbol_from_decl(decl, source) {
            symbols.push(symbol);
        }
    }
    symbols.sort_by_key(document_symbol_sort_key);
    symbols
}

fn module_header_selection_ident(header: &ModuleHeader) -> Option<&Ident> {
    match &header.path {
        crate::parser::ast::ModulePath::Root { segments }
        | crate::parser::ast::ModulePath::Relative { segments, .. } => segments.last(),
    }
}

fn document_symbol(
    name: String,
    kind: u32,
    range_span: Span,
    selection_span: Span,
    source: &str,
    children: Vec<Value>,
) -> Value {
    json!({
        "name": name,
        "kind": kind,
        "range": span_to_lsp_range(range_span, source),
        "selectionRange": span_to_lsp_range(selection_span, source),
        "children": children,
    })
}

fn document_symbol_sort_key(value: &Value) -> (u64, u64, String) {
    let start = value
        .get("range")
        .and_then(|range| range.get("start"))
        .and_then(Value::as_object);
    let line = start
        .and_then(|start| start.get("line"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let character = start
        .and_then(|start| start.get("character"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    (line, character, name)
}

fn symbol_from_variable_pattern(
    pattern: &crate::parser::ast::Pattern,
    span: Span,
    source: &str,
) -> Option<Value> {
    let PatternKind::Var(ident) = &pattern.kind else {
        return None;
    };
    Some(document_symbol(
        ident.name.clone(),
        lsp_symbol_kind::VARIABLE,
        span,
        ident.span,
        source,
        Vec::new(),
    ))
}

fn symbol_from_test_decl(test: &crate::parser::ast::TestDecl, source: &str) -> Option<Value> {
    Some(document_symbol(
        test.display_name
            .clone()
            .unwrap_or_else(|| test.identifier.name.clone()),
        lsp_symbol_kind::FUNCTION,
        test.span,
        test.identifier.span,
        source,
        Vec::new(),
    ))
}

fn symbol_from_extern_decl(
    abi: &str,
    functions: &[crate::parser::ast::ExternItem],
    span: &Span,
    source: &str,
) -> Option<Value> {
    Some(document_symbol(
        format!("extern \"{abi}\""),
        lsp_symbol_kind::NAMESPACE,
        *span,
        *span,
        source,
        functions
            .iter()
            .map(|item| {
                symbol_from_function_signature(&item.signature, item.span, source, Vec::new())
            })
            .collect(),
    ))
}
