//! Checks module scope and diagnostic order, passing builders and import checks only the information they need.
use super::ast::{Module, ModuleHeader, ModulePath, RelativeHead, UseDecl, UseItem, UseTree};
use super::collect_use_conflict_diagnostics;
use crate::diagnostic::{DiagnosticDomain, DiagnosticNote, DiagnosticSeverity, FrontendDiagnostic};
use crate::error::Recoverability;
use crate::span::Span;
/// Adds diagnostics for top-level expressions.
pub(super) fn collect_top_level_expr_diagnostics(
    module: &Module,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    if module.exprs.is_empty() {
        return;
    }
    let span = module.exprs.first().map(|expr| expr.span);
    diagnostics.push(build_top_level_expr_diagnostic(span));
}

/// Counts known parent modules without counting the optional package anchor.
fn module_parent_count(header: Option<&ModuleHeader>) -> Option<usize> {
    match header.map(|header| &header.path) {
        Some(ModulePath::Root { segments }) => Some(segments.len().saturating_sub(1)),
        Some(ModulePath::Relative { head, segments }) => match head {
            RelativeHead::PlainIdent(_) => Some(segments.len()),
            RelativeHead::Self_ | RelativeHead::Super(_) => None,
        },
        None => Some(0),
    }
}

/// Checks use declarations and adds diagnostics.
pub(super) fn collect_use_diagnostics(module: &Module, diagnostics: &mut Vec<FrontendDiagnostic>) {
    for decl in &module.uses {
        if let UseTree::Brace { items, .. } = &decl.tree {
            check_use_group(items, decl.span, diagnostics);
        }
        if let UseTree::StaticItems { items, .. } = &decl.tree {
            if items.is_empty() {
                diagnostics.push(
                    FrontendDiagnostic::new("静的項目のグループ import に項目を指定してください。")
                        .with_code("language.use.empty_static_import")
                        .with_severity(DiagnosticSeverity::Error)
                        .with_domain(DiagnosticDomain::Parser)
                        .with_span(decl.span),
                );
            }
            for item in items
                .iter()
                .filter(|item| item.static_leaf_name().is_none())
            {
                diagnostics.push(
                    FrontendDiagnostic::new(
                        "静的項目のグループ import では項目名を個別に指定してください。",
                    )
                    .with_code("language.use.unsupported_static_import")
                    .with_severity(DiagnosticSeverity::Error)
                    .with_domain(DiagnosticDomain::Parser)
                    .with_span(item.span),
                );
            }
        }
    }
    let Some(parents) = module_parent_count(module.header.as_ref()) else {
        return;
    };
    for decl in &module.uses {
        if use_tree_super_depth(&decl.tree).is_some_and(|depth| depth as usize > parents) {
            diagnostics.push(build_invalid_super_diagnostic(decl));
        }
    }
    collect_use_conflict_diagnostics(module, diagnostics);
}

fn check_use_group(items: &[UseItem], span: Span, diagnostics: &mut Vec<FrontendDiagnostic>) {
    if items.is_empty() {
        diagnostics.push(
            FrontendDiagnostic::new("一括導入には項目を1つ以上指定してください。")
                .with_code("language.use.empty_group")
                .with_severity(DiagnosticSeverity::Error)
                .with_domain(DiagnosticDomain::Parser)
                .with_span(span),
        );
    }
    for item in items {
        if item.glob {
            diagnostics.push(
                FrontendDiagnostic::new("一括導入では `*` の代わりに項目名を列挙してください。")
                    .with_code("language.use.glob_unsupported")
                    .with_severity(DiagnosticSeverity::Error)
                    .with_domain(DiagnosticDomain::Parser)
                    .with_span(item.span),
            );
        } else if let Some(name) = item.alias.as_ref().or(item.name.as_ref()) {
            // The item includes the closing brace when a nested group was written.
            if name.span.end < item.span.end {
                check_use_group(
                    &item.nested,
                    Span::new(name.span.end, item.span.end),
                    diagnostics,
                );
            }
        }
    }
}

fn use_tree_super_depth(tree: &UseTree) -> Option<u32> {
    let path = match tree {
        UseTree::Path { path, .. }
        | UseTree::Item { path, .. }
        | UseTree::Brace { path, .. }
        | UseTree::StaticItems { path, .. } => path,
    };
    match path {
        ModulePath::Relative {
            head: RelativeHead::Super(depth),
            ..
        } => Some(*depth),
        _ => None,
    }
}

/// Builds a diagnostic for using `super` at the root.
fn build_invalid_super_diagnostic(decl: &UseDecl) -> FrontendDiagnostic {
    let mut diagnostic =
        FrontendDiagnostic::new("`super` が存在する親モジュールの範囲を超えています。")
            .with_code("language.use.invalid_super")
            .with_severity(DiagnosticSeverity::Error)
            .with_domain(DiagnosticDomain::Parser)
            .with_span(decl.span)
            .with_recoverability(Recoverability::Fatal);
    diagnostic.add_note(DiagnosticNote::new(
        "language.use.invalid_super.note",
        "現在のパッケージのルートから参照するには `package.` を指定してください。",
    ));
    diagnostic
}

fn build_top_level_expr_diagnostic(span: Option<Span>) -> FrontendDiagnostic {
    let mut diagnostic = FrontendDiagnostic::new("トップレベル式は許可されていません。")
        .with_severity(DiagnosticSeverity::Error)
        .with_domain(DiagnosticDomain::Parser)
        .with_code("parser.top_level_expr.disallowed")
        .with_recoverability(Recoverability::Recoverable);
    if let Some(span) = span {
        diagnostic = diagnostic.with_span(span);
    }
    diagnostic.add_note(DiagnosticNote::new(
        "parser.top_level_expr.hint",
        "`fn` で包むか、`RunConfig.allow_top_level_expr = true` / `--allow-top-level-expr` を利用してください。",
    ));
    diagnostic
}

#[cfg(test)]
#[path = "module_policy_tests.rs"]
mod tests;
