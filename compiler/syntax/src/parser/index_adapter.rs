//! Adapts the parser AST to the lightweight input for `reml_syntax::index`.
//!
//! The frontend owns this conversion so `reml_syntax` can work without the frontend AST types.
//! Symbol and dependency extraction and line/column conversion happen in
//! `reml_syntax::index::extract_project_items_from_ast`.

use crate::index::{SyntaxAstImport, SyntaxAstIndexInput, SyntaxAstSymbol, SyntaxSpan};

use crate::parser::ast::{
    Decl, DeclKind, Ident, Module, ModulePath, Pattern, PatternKind, SlicePatternItem, TypeDecl,
    TypeDeclBody, UseItem, UseTree,
};
use crate::span::Span;

/// Builds the lightweight Project Index input from the parser AST.
pub fn syntax_index_input_from_module(path: &str, module: &Module) -> SyntaxAstIndexInput {
    let module_name = module
        .header
        .as_ref()
        .map(|header| module_path_to_string(&header.path))
        .unwrap_or_else(|| module_name_from_path(path));
    let mut input = SyntaxAstIndexInput {
        path: path.to_string(),
        module_name: module_name.clone(),
        module_span: module
            .header
            .as_ref()
            .map(|header| syntax_span_from_frontend(header.span)),
        imports: Vec::new(),
        symbols: Vec::new(),
    };

    for use_decl in &module.uses {
        collect_use_imports(&use_decl.tree, &mut input.imports);
    }
    for function in &module.functions {
        input.symbols.push(ast_symbol(
            &function.name.name,
            "fn",
            "value",
            &module_name,
            function.name.span,
        ));
    }
    for decl in &module.decls {
        collect_decl_symbols(decl, &module_name, &mut input.symbols);
    }

    input
}

fn collect_decl_symbols(decl: &Decl, module_name: &str, symbols: &mut Vec<SyntaxAstSymbol>) {
    match &decl.kind {
        DeclKind::Const { name, .. } => symbols.push(ast_symbol(
            &name.name,
            "const",
            "value",
            module_name,
            name.span,
        )),
        DeclKind::Type { decl } => collect_type_symbols(decl, module_name, symbols),
        DeclKind::Trait(trait_decl) => symbols.push(ast_symbol(
            &trait_decl.name.name,
            "trait",
            "type",
            module_name,
            trait_decl.name.span,
        )),
        DeclKind::Let { pattern, .. } | DeclKind::Var { pattern, .. } => {
            for ident in pattern_bindings(pattern) {
                symbols.push(ast_symbol(
                    &ident.name,
                    "let",
                    "value",
                    module_name,
                    ident.span,
                ));
            }
        }
        _ => {}
    }
}

fn collect_type_symbols(decl: &TypeDecl, module_name: &str, symbols: &mut Vec<SyntaxAstSymbol>) {
    symbols.push(ast_symbol(
        &decl.name.name,
        "type",
        "type",
        module_name,
        decl.span,
    ));
    if let Some(TypeDeclBody::Sum { variants }) = &decl.body {
        for variant in variants {
            let namespace = if variant.payload.is_some() {
                "constructor"
            } else {
                "variant"
            };
            symbols.push(SyntaxAstSymbol {
                name: variant.name.name.clone(),
                kind: namespace.to_string(),
                namespace: namespace.to_string(),
                qualified_name: Some(format!(
                    "{module_name}.{}.{}",
                    decl.name.name, variant.name.name
                )),
                span: syntax_span_from_frontend(variant.span),
                container_name: Some(decl.name.name.clone()),
            });
        }
    }
}

fn collect_use_imports(tree: &UseTree, imports: &mut Vec<SyntaxAstImport>) {
    match tree {
        UseTree::Path {
            path: use_path,
            alias,
        } => {
            let qualified = module_path_to_string(use_path);
            let name = alias
                .as_ref()
                .map(|ident| ident.name.clone())
                .or_else(|| {
                    module_path_segments(use_path)
                        .last()
                        .map(|ident| ident.name.clone())
                })
                .unwrap_or_else(|| qualified.clone());
            let ident = alias
                .as_ref()
                .or_else(|| module_path_segments(use_path).last());
            imports.push(SyntaxAstImport {
                target: qualified,
                binding: Some(name),
                alias: alias.as_ref().map(|alias| alias.name.clone()),
                kind: "use".to_string(),
                span: syntax_span_from_frontend(decl_span_from_ident(ident)),
            });
        }
        UseTree::Item { path, item, alias } => {
            let base = module_path_to_string(path);
            let binding = alias.as_ref().unwrap_or(item);
            imports.push(SyntaxAstImport {
                target: format!("{base}::{}", item.name),
                binding: Some(binding.name.clone()),
                alias: alias.as_ref().map(|alias| alias.name.clone()),
                kind: "item".to_string(),
                span: syntax_span_from_frontend(binding.span),
            });
        }
        UseTree::Brace {
            path: base_path,
            items,
        } => {
            let base = module_path_to_string(base_path);
            for item in items {
                collect_use_item_imports(&base, item, imports);
            }
        }
        UseTree::StaticItems {
            path: base_path,
            items,
        } => {
            let base = module_path_to_string(base_path);
            for item in items {
                collect_static_use_item_imports(&base, item, imports);
            }
        }
    }
}

fn collect_static_use_item_imports(base: &str, item: &UseItem, imports: &mut Vec<SyntaxAstImport>) {
    if let Some(name) = &item.name {
        let binding = item.alias.as_ref().unwrap_or(name);
        imports.push(SyntaxAstImport {
            target: format!("{base}::{}", name.name),
            binding: Some(binding.name.clone()),
            alias: item.alias.as_ref().map(|alias| alias.name.clone()),
            kind: "static_item".to_string(),
            span: syntax_span_from_frontend(binding.span),
        });
    }
}

fn collect_use_item_imports(base: &str, item: &UseItem, imports: &mut Vec<SyntaxAstImport>) {
    if item.glob {
        imports.push(SyntaxAstImport {
            target: base.to_string(),
            binding: None,
            alias: None,
            kind: "glob".to_string(),
            span: syntax_span_from_frontend(item.span),
        });
    }
    if let Some(name) = &item.name {
        let target = format!("{base}.{}", name.name);
        let binding = item.alias.as_ref().unwrap_or(name);
        imports.push(SyntaxAstImport {
            target: target.clone(),
            binding: Some(binding.name.clone()),
            alias: item.alias.as_ref().map(|alias| alias.name.clone()),
            kind: "use".to_string(),
            span: syntax_span_from_frontend(binding.span),
        });
        for nested in &item.nested {
            collect_use_item_imports(&target, nested, imports);
        }
    }
}

fn ast_symbol(
    name: &str,
    kind: &str,
    namespace: &str,
    module_name: &str,
    span: Span,
) -> SyntaxAstSymbol {
    SyntaxAstSymbol {
        name: name.to_string(),
        kind: kind.to_string(),
        namespace: namespace.to_string(),
        qualified_name: Some(format!("{module_name}.{name}")),
        span: syntax_span_from_frontend(span),
        container_name: None,
    }
}

fn syntax_span_from_frontend(span: Span) -> SyntaxSpan {
    SyntaxSpan {
        start: span.start,
        end: span.end,
    }
}

fn module_path_to_string(path: &ModulePath) -> String {
    path.render().trim_start_matches("::").to_string()
}

fn module_path_segments(path: &ModulePath) -> &[Ident] {
    match path {
        ModulePath::Root { segments } | ModulePath::Relative { segments, .. } => segments,
    }
}

fn module_name_from_path(path: &str) -> String {
    path.trim_end_matches(".reml").replace('/', ".")
}

fn decl_span_from_ident(ident: Option<&Ident>) -> Span {
    ident.map(|ident| ident.span).unwrap_or_default()
}

fn pattern_bindings(pattern: &Pattern) -> Vec<&Ident> {
    let mut bindings = Vec::new();
    collect_pattern_bindings(pattern, &mut bindings);
    bindings
}

fn collect_pattern_bindings<'a>(pattern: &'a Pattern, bindings: &mut Vec<&'a Ident>) {
    match &pattern.kind {
        PatternKind::Var(ident) => bindings.push(ident),
        PatternKind::Tuple { elements } | PatternKind::Or { variants: elements } => {
            for element in elements {
                collect_pattern_bindings(element, bindings);
            }
        }
        PatternKind::Record { fields, .. } => {
            for field in fields {
                if let Some(value) = &field.value {
                    collect_pattern_bindings(value, bindings);
                } else {
                    bindings.push(&field.key);
                }
            }
        }
        PatternKind::Constructor { args, .. } => {
            for arg in args {
                collect_pattern_bindings(arg, bindings);
            }
        }
        PatternKind::Guard { pattern, .. } => collect_pattern_bindings(pattern, bindings),
        PatternKind::Binding { name, pattern, .. } => {
            bindings.push(name);
            collect_pattern_bindings(pattern, bindings);
        }
        PatternKind::Slice { elements } => {
            for element in elements {
                match element {
                    SlicePatternItem::Element(pattern) => {
                        collect_pattern_bindings(pattern, bindings)
                    }
                    SlicePatternItem::Rest { ident: Some(ident) } => bindings.push(ident),
                    SlicePatternItem::Rest { ident: None } => {}
                }
            }
        }
        PatternKind::Range { start, end, .. } => {
            if let Some(start) = start {
                collect_pattern_bindings(start, bindings);
            }
            if let Some(end) = end {
                collect_pattern_bindings(end, bindings);
            }
        }
        PatternKind::ActivePattern { argument, .. } => {
            if let Some(argument) = argument {
                collect_pattern_bindings(argument, bindings);
            }
        }
        PatternKind::Literal(_) | PatternKind::Wildcard | PatternKind::Regex { .. } => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::ParserDriver;

    #[test]
    fn converts_parsed_module_to_syntax_index_input() {
        let source = [
            "module samples.main",
            "use std.text as Text",
            "use std.collections.{list, map as Map}",
            "",
            "type Result = Ok | Err",
            "fn run() -> Result {",
            "  Ok",
            "}",
            "",
        ]
        .join("\n");
        let parsed = ParserDriver::parse(&source);
        let module = parsed.value.expect("module should parse");
        let input = syntax_index_input_from_module("samples/main.reml", &module);

        assert_eq!(input.module_name, "samples.main");
        assert_eq!(input.module_span.map(|span| span.start), Some(0));
        let imports: Vec<_> = input
            .imports
            .iter()
            .map(|item| {
                (
                    item.target.as_str(),
                    item.binding.as_deref(),
                    item.alias.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            imports,
            vec![
                ("std.text", Some("Text"), Some("Text")),
                ("std.collections.list", Some("list"), None),
                ("std.collections.map", Some("Map"), Some("Map")),
            ]
        );
        let symbols: Vec<_> = input
            .symbols
            .iter()
            .map(|item| {
                (
                    item.name.as_str(),
                    item.kind.as_str(),
                    item.namespace.as_str(),
                )
            })
            .collect();
        assert!(symbols.contains(&("Result", "type", "type")));
        assert!(symbols.contains(&("Ok", "variant", "variant")));
        assert!(symbols.contains(&("Err", "variant", "variant")));
        assert!(symbols.contains(&("run", "fn", "value")));
    }
}
