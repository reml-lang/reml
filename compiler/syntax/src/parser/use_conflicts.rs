//! Checks import and declaration name collisions. The coordinator owns the bindings and seen set, and each traversal borrows just the AST.
use super::ast::{
    Decl, DeclKind, Ident, Module, ModulePath, Pattern, PatternKind, PatternRecordField,
    RelativeHead, SlicePatternItem, UseDecl, UseItem, UseTree,
};
use crate::diagnostic::{DiagnosticDomain, DiagnosticNote, DiagnosticSeverity, FrontendDiagnostic};
use crate::error::Recoverability;
use crate::span::Span;
use std::collections::HashMap;
#[derive(Clone, Copy)]
/// The source of a name collision.
enum BindingSource {
    Use,
    Decl,
}

impl BindingSource {
    /// Returns the display label for the source.
    fn label(self) -> &'static str {
        match self {
            BindingSource::Use => "`use`",
            BindingSource::Decl => "宣言",
        }
    }
}

/// Identifier information used to detect collisions.
struct BindingName {
    name: String,
    span: Span,
    source: BindingSource,
}

/// Detects collisions between imports and declarations and adds diagnostics.
pub(super) fn collect_use_conflict_diagnostics(
    module: &Module,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    let mut bindings = Vec::new();
    collect_use_bindings(&module.uses, &mut bindings);
    collect_decl_bindings(module, &mut bindings);

    bindings.sort_by_key(|binding| binding.span.start);

    let mut seen: HashMap<String, BindingName> = HashMap::new();
    for binding in bindings {
        if let Some(previous) = seen.get(&binding.name) {
            if matches!(binding.source, BindingSource::Decl)
                && matches!(previous.source, BindingSource::Decl)
            {
                continue;
            }
            diagnostics.push(build_use_conflict_diagnostic(&binding, previous));
        } else {
            seen.insert(binding.name.clone(), binding);
        }
    }
}

/// Collects bindings introduced by a use declaration.
fn collect_use_bindings(uses: &[UseDecl], bindings: &mut Vec<BindingName>) {
    for decl in uses {
        collect_use_tree_bindings(&decl.tree, bindings);
    }
}

/// Collects the bindings from an import tree.
fn collect_use_tree_bindings(tree: &UseTree, bindings: &mut Vec<BindingName>) {
    match tree {
        UseTree::Path { path, alias } => {
            if let Some((name, span)) = use_path_binding(path, alias.as_ref()) {
                bindings.push(BindingName {
                    name,
                    span,
                    source: BindingSource::Use,
                });
            }
        }
        UseTree::Item { item, alias, .. } => {
            let binding = alias.as_ref().unwrap_or(item);
            bindings.push(BindingName {
                name: binding.name.clone(),
                span: binding.span,
                source: BindingSource::Use,
            });
        }
        UseTree::Brace { items, .. } => {
            for item in items {
                collect_use_item_bindings(item, bindings);
            }
        }
        UseTree::StaticItems { items, .. } => {
            for item in items {
                collect_use_item_bindings(item, bindings);
            }
        }
    }
}

/// Extracts the bindings from an import item.
fn collect_use_item_bindings(item: &UseItem, bindings: &mut Vec<BindingName>) {
    if item.glob {
        return;
    }
    if !item.nested.is_empty() {
        for nested in &item.nested {
            collect_use_item_bindings(nested, bindings);
        }
        return;
    }
    let (name, span) = if let Some(alias) = &item.alias {
        (alias.name.clone(), alias.span)
    } else if let Some(name) = &item.name {
        (name.name.clone(), name.span)
    } else {
        return;
    };
    bindings.push(BindingName {
        name,
        span,
        source: BindingSource::Use,
    });
}

/// Extracts the binding name and span from an import path.
fn use_path_binding(path: &ModulePath, alias: Option<&Ident>) -> Option<(String, Span)> {
    if let Some(alias) = alias {
        return Some((alias.name.clone(), alias.span));
    }
    module_path_last_segment(path).map(|segment| (segment.name.clone(), segment.span))
}

/// Returns the last segment of a module path.
fn module_path_last_segment(path: &ModulePath) -> Option<&Ident> {
    match path {
        ModulePath::Root { segments } => segments.last(),
        ModulePath::Relative {
            head: RelativeHead::PlainIdent(head),
            segments,
        } => segments.last().or(Some(head)),
        ModulePath::Relative { segments, .. } => segments.last(),
    }
}

/// Collects declaration bindings in a module.
fn collect_decl_bindings(module: &Module, bindings: &mut Vec<BindingName>) {
    for effect in &module.effects {
        bindings.push(BindingName {
            name: effect.name.name.clone(),
            span: effect.name.span,
            source: BindingSource::Decl,
        });
    }
    for active_pattern in &module.active_patterns {
        bindings.push(BindingName {
            name: active_pattern.name.name.clone(),
            span: active_pattern.name.span,
            source: BindingSource::Decl,
        });
    }
    for function in &module.functions {
        bindings.push(BindingName {
            name: function.binding_key(),
            span: function.name.span,
            source: BindingSource::Decl,
        });
    }
    for decl in &module.decls {
        collect_decl_binding(decl, bindings);
    }
}

/// Collects bindings from a declaration.
fn collect_decl_binding(decl: &Decl, bindings: &mut Vec<BindingName>) {
    match &decl.kind {
        DeclKind::Let { pattern, .. } | DeclKind::Var { pattern, .. } => {
            collect_pattern_bindings(pattern, bindings);
        }
        DeclKind::Const { name, .. } => {
            record_decl_ident(name, bindings);
        }
        DeclKind::Fn { signature } => {
            bindings.push(BindingName {
                name: signature.binding_key(),
                span: signature.name.span,
                source: BindingSource::Decl,
            });
        }
        DeclKind::Type { decl } => {
            record_decl_ident(&decl.name, bindings);
        }
        DeclKind::Struct(decl) => {
            record_decl_ident(&decl.name, bindings);
        }
        DeclKind::Enum(decl) => {
            record_decl_ident(&decl.name, bindings);
        }
        DeclKind::Trait(decl) => {
            record_decl_ident(&decl.name, bindings);
        }
        DeclKind::Extern { functions, .. } => {
            for function in functions {
                bindings.push(BindingName {
                    name: function.signature.binding_key(),
                    span: function.signature.name.span,
                    source: BindingSource::Decl,
                });
            }
        }
        DeclKind::Effect(decl) => {
            record_decl_ident(&decl.name, bindings);
        }
        DeclKind::Handler(decl) => {
            record_decl_ident(&decl.name, bindings);
        }
        DeclKind::Module(decl) => {
            if let Some((name, span)) = module_path_last_segment(&decl.path)
                .map(|segment| (segment.name.clone(), segment.span))
            {
                bindings.push(BindingName {
                    name,
                    span,
                    source: BindingSource::Decl,
                });
            }
        }
        DeclKind::Macro(decl) => {
            record_decl_ident(&decl.name, bindings);
        }
        DeclKind::ActorSpec(decl) => {
            record_decl_ident(&decl.name, bindings);
        }
        DeclKind::Impl(_) | DeclKind::Test(_) => {}
    }
}

pub(crate) fn declaration_binding_names(decl: &Decl) -> Vec<String> {
    let mut bindings = Vec::new();
    collect_decl_binding(decl, &mut bindings);
    bindings.into_iter().map(|binding| binding.name).collect()
}

/// Collects bindings from a pattern.
fn collect_pattern_bindings(pattern: &Pattern, bindings: &mut Vec<BindingName>) {
    match &pattern.kind {
        PatternKind::Var(ident) => record_decl_ident(ident, bindings),
        PatternKind::Tuple { elements } => collect_pattern_sequence(elements, bindings),
        PatternKind::Record { fields, .. } => collect_record_pattern_fields(fields, bindings),
        PatternKind::Constructor { args, .. } => collect_pattern_sequence(args, bindings),
        PatternKind::Guard { pattern, .. } => collect_pattern_bindings(pattern, bindings),
        PatternKind::Binding { name, pattern, .. } => {
            collect_named_pattern(name, pattern, bindings)
        }
        PatternKind::Or { variants } => collect_pattern_sequence(variants, bindings),
        PatternKind::Slice { elements } => collect_slice_pattern_items(elements, bindings),
        PatternKind::Range { start, end, .. } => collect_range_pattern_bounds(start, end, bindings),
        PatternKind::ActivePattern { argument, .. } => {
            if let Some(argument) = argument {
                collect_pattern_bindings(argument, bindings);
            }
        }
        PatternKind::Literal(_) | PatternKind::Wildcard | PatternKind::Regex { .. } => {}
    }
}

/// Builds a diagnostic for a collision between imports and declarations.
fn build_use_conflict_diagnostic(
    binding: &BindingName,
    previous: &BindingName,
) -> FrontendDiagnostic {
    let mut diagnostic = FrontendDiagnostic::new(format!(
        "`{}` は既に同じスコープで定義されています。",
        binding.name
    ))
    .with_code("language.use.name_conflict")
    .with_severity(DiagnosticSeverity::Error)
    .with_domain(DiagnosticDomain::Parser)
    .with_span(binding.span)
    .with_recoverability(Recoverability::Fatal);
    diagnostic.add_note(
        DiagnosticNote::new(
            "language.use.name_conflict.previous",
            format!(
                "既存の{}は {} にあります。",
                previous.source.label(),
                previous.span
            ),
        )
        .with_span(previous.span),
    );
    diagnostic.add_note(DiagnosticNote::new(
        "language.use.name_conflict.alias",
        "`use` に `as` を付けて、導入する名前を変えられます。",
    ));
    diagnostic
}

fn record_decl_ident(ident: &Ident, bindings: &mut Vec<BindingName>) {
    bindings.push(BindingName {
        name: ident.name.clone(),
        span: ident.span,
        source: BindingSource::Decl,
    });
}

fn collect_record_pattern_fields(fields: &[PatternRecordField], bindings: &mut Vec<BindingName>) {
    for field in fields {
        if let Some(value) = &field.value {
            collect_pattern_bindings(value, bindings);
        } else {
            record_decl_ident(&field.key, bindings);
        }
    }
}

fn collect_slice_pattern_items(elements: &[SlicePatternItem], bindings: &mut Vec<BindingName>) {
    for element in elements {
        match element {
            SlicePatternItem::Element(pattern) => {
                collect_pattern_bindings(pattern, bindings);
            }
            SlicePatternItem::Rest { ident } => {
                if let Some(ident) = ident {
                    record_decl_ident(ident, bindings);
                }
            }
        }
    }
}

fn collect_range_pattern_bounds(
    start: &Option<Box<Pattern>>,
    end: &Option<Box<Pattern>>,
    bindings: &mut Vec<BindingName>,
) {
    if let Some(start) = start {
        collect_pattern_bindings(start, bindings);
    }
    if let Some(end) = end {
        collect_pattern_bindings(end, bindings);
    }
}

fn collect_named_pattern(name: &Ident, pattern: &Pattern, bindings: &mut Vec<BindingName>) {
    record_decl_ident(name, bindings);
    collect_pattern_bindings(pattern, bindings);
}

fn collect_pattern_sequence(patterns: &[Pattern], bindings: &mut Vec<BindingName>) {
    for pattern in patterns {
        collect_pattern_bindings(pattern, bindings);
    }
}

#[cfg(test)]
#[path = "use_conflicts_tests.rs"]
mod tests;
