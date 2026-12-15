use super::*;
use crate::parser::ast::{Expr, Ident, UseItem, Visibility};
mod original {
    use super::*;
    /// Adds diagnostics for top-level expressions.
    pub(super) fn collect_top_level_expr_diagnostics(
        module: &Module,
        diagnostics: &mut Vec<FrontendDiagnostic>,
    ) {
        if module.exprs.is_empty() {
            return;
        }
        let span = module.exprs.first().map(|expr| expr.span);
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
        diagnostics.push(diagnostic);
    }

    #[derive(Copy, Clone, Eq, PartialEq)]
    /// Kind of module scope.
    enum ModuleScope {
        Root,
        Nested,
    }

    /// Infers the scope kind from the module header.
    fn module_scope_kind(header: Option<&ModuleHeader>) -> ModuleScope {
        match header.map(|header| &header.path) {
            Some(ModulePath::Relative { head, .. }) => match head {
                RelativeHead::Self_ | RelativeHead::Super(_) => ModuleScope::Nested,
                RelativeHead::PlainIdent(_) => ModuleScope::Root,
            },
            _ => ModuleScope::Root,
        }
    }

    /// Checks use declarations and adds diagnostics.
    pub(super) fn collect_use_diagnostics(
        module: &Module,
        diagnostics: &mut Vec<FrontendDiagnostic>,
    ) {
        if module_scope_kind(module.header.as_ref()) == ModuleScope::Nested {
            return;
        }
        for decl in &module.uses {
            if use_tree_has_super(&decl.tree) {
                diagnostics.push(build_invalid_super_diagnostic(decl));
            }
        }
        collect_use_conflict_diagnostics(module, diagnostics);
    }

    /// Checks whether the import path contains `super`.
    fn use_tree_has_super(tree: &UseTree) -> bool {
        match tree {
            UseTree::Path { path, .. }
            | UseTree::Item { path, .. }
            | UseTree::Brace { path, .. }
            | UseTree::StaticItems { path, .. } => {
                matches!(
                    path,
                    ModulePath::Relative {
                        head: RelativeHead::Super(_),
                        ..
                    }
                )
            }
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
}
fn id(name: &str, offset: u32) -> Ident {
    Ident {
        name: name.into(),
        span: Span::new(offset, offset + 1),
    }
}
fn module() -> Module {
    Module {
        inserted_delimiters: Vec::new(),
        cfg_exclusions: Vec::new(),
        header: None,
        uses: Vec::new(),
        effects: Vec::new(),
        functions: Vec::new(),
        active_patterns: Vec::new(),
        decls: Vec::new(),
        exprs: Vec::new(),
    }
}
fn check(value: &Module, top_level: bool) -> Vec<FrontendDiagnostic> {
    let ast = serde_json::to_value(value).unwrap();
    let sentinel = FrontendDiagnostic::new("先行診断");
    let mut before = vec![sentinel.clone()];
    let mut after = vec![sentinel];
    if top_level {
        original::collect_top_level_expr_diagnostics(value, &mut before);
        collect_top_level_expr_diagnostics(value, &mut after);
    } else {
        original::collect_use_diagnostics(value, &mut before);
        collect_use_diagnostics(value, &mut after);
    }
    assert_eq!(format!("{before:?}"), format!("{after:?}"));
    assert_eq!(ast, serde_json::to_value(value).unwrap());
    after.remove(0);
    after
}
#[test]
fn top_level_empty_guard_first_span_and_notes_keep_input_order() {
    let mut value = module();
    assert!(check(&value, true).is_empty());
    value.exprs = vec![
        Expr::int(1, "1".into(), Span::new(10, 11)),
        Expr::int(2, "2".into(), Span::new(1, 2)),
    ];
    let diagnostics = check(&value, true);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].primary_span(), Some(Span::new(10, 11)));
    assert_eq!(
        diagnostics[0].code.as_deref(),
        Some("parser.top_level_expr.disallowed")
    );
}
fn use_trees() -> Vec<UseDecl> {
    let path = ModulePath::Relative {
        head: RelativeHead::Super(2),
        segments: vec![id("same", 1)],
    };
    let item = || UseItem {
        name: Some(id("same", 3)),
        alias: None,
        nested: Vec::new(),
        glob: false,
        span: Span::new(3, 4),
    };
    [
        UseTree::Path {
            path: path.clone(),
            alias: None,
        },
        UseTree::Item {
            path: path.clone(),
            item: id("same", 2),
            alias: None,
        },
        UseTree::Brace {
            path: path.clone(),
            items: vec![item()],
        },
        UseTree::StaticItems {
            path,
            items: vec![item()],
        },
    ]
    .into_iter()
    .enumerate()
    .map(|(i, tree)| UseDecl {
        is_pub: false,
        tree,
        span: Span::new(10 + i as u32, 11 + i as u32),
    })
    .collect()
}
#[test]
fn root_header_matrix_keeps_super_errors_before_conflicts() {
    let paths = vec![
        None,
        Some(ModulePath::Root {
            segments: Vec::new(),
        }),
        Some(ModulePath::Root {
            segments: vec![id("Root", 0)],
        }),
        Some(ModulePath::Relative {
            head: RelativeHead::PlainIdent(id("Root", 0)),
            segments: Vec::new(),
        }),
    ];
    for path in paths {
        let mut value = module();
        value.header = path.map(|path| ModuleHeader {
            path,
            visibility: Visibility::Private,
            attrs: Vec::new(),
            span: Span::new(0, 1),
        });
        value.uses = use_trees();
        let diagnostics = check(&value, false);
        assert_eq!(diagnostics.len(), 7);
        assert!(diagnostics[..4]
            .iter()
            .all(|d| d.code.as_deref() == Some("language.use.invalid_super")));
        assert!(diagnostics[4..]
            .iter()
            .all(|d| d.code.as_deref() == Some("language.use.name_conflict")));
        assert_eq!(
            diagnostics[..4]
                .iter()
                .map(|d| d.primary_span().unwrap().start)
                .collect::<Vec<_>>(),
            vec![10, 11, 12, 13]
        );
    }
}
#[test]
fn nested_self_and_super_skip_both_validation_and_conflicts() {
    for head in [
        RelativeHead::Self_,
        RelativeHead::Super(0),
        RelativeHead::Super(1),
        RelativeHead::Super(9),
    ] {
        let mut value = module();
        value.header = Some(ModuleHeader {
            path: ModulePath::Relative {
                head,
                segments: vec![id("Nested", 0)],
            },
            visibility: Visibility::Private,
            attrs: Vec::new(),
            span: Span::new(0, 1),
        });
        value.uses = use_trees();
        assert!(check(&value, false).is_empty());
    }
}
