use super::*;
use crate::parser::ast::{Expr, ExprKind, RelativeHead, Visibility};
mod original {
    use super::*;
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
                bindings.push(BindingName {
                    name: name.name.clone(),
                    span: name.span,
                    source: BindingSource::Decl,
                });
            }
            DeclKind::Fn { signature } => {
                bindings.push(BindingName {
                    name: signature.binding_key(),
                    span: signature.name.span,
                    source: BindingSource::Decl,
                });
            }
            DeclKind::Type { decl } => {
                bindings.push(BindingName {
                    name: decl.name.name.clone(),
                    span: decl.name.span,
                    source: BindingSource::Decl,
                });
            }
            DeclKind::Struct(decl) => {
                bindings.push(BindingName {
                    name: decl.name.name.clone(),
                    span: decl.name.span,
                    source: BindingSource::Decl,
                });
            }
            DeclKind::Enum(decl) => {
                bindings.push(BindingName {
                    name: decl.name.name.clone(),
                    span: decl.name.span,
                    source: BindingSource::Decl,
                });
            }
            DeclKind::Trait(decl) => {
                bindings.push(BindingName {
                    name: decl.name.name.clone(),
                    span: decl.name.span,
                    source: BindingSource::Decl,
                });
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
                bindings.push(BindingName {
                    name: decl.name.name.clone(),
                    span: decl.name.span,
                    source: BindingSource::Decl,
                });
            }
            DeclKind::Handler(decl) => {
                bindings.push(BindingName {
                    name: decl.name.name.clone(),
                    span: decl.name.span,
                    source: BindingSource::Decl,
                });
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
                bindings.push(BindingName {
                    name: decl.name.name.clone(),
                    span: decl.name.span,
                    source: BindingSource::Decl,
                });
            }
            DeclKind::ActorSpec(decl) => {
                bindings.push(BindingName {
                    name: decl.name.name.clone(),
                    span: decl.name.span,
                    source: BindingSource::Decl,
                });
            }
            DeclKind::Impl(_) | DeclKind::Test(_) => {}
        }
    }

    /// Collects bindings from a pattern.
    fn collect_pattern_bindings(pattern: &Pattern, bindings: &mut Vec<BindingName>) {
        match &pattern.kind {
            PatternKind::Var(ident) => bindings.push(BindingName {
                name: ident.name.clone(),
                span: ident.span,
                source: BindingSource::Decl,
            }),
            PatternKind::Tuple { elements } => {
                for element in elements {
                    collect_pattern_bindings(element, bindings);
                }
            }
            PatternKind::Record { fields, .. } => {
                for field in fields {
                    if let Some(value) = &field.value {
                        collect_pattern_bindings(value, bindings);
                    } else {
                        bindings.push(BindingName {
                            name: field.key.name.clone(),
                            span: field.key.span,
                            source: BindingSource::Decl,
                        });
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
                bindings.push(BindingName {
                    name: name.name.clone(),
                    span: name.span,
                    source: BindingSource::Decl,
                });
                collect_pattern_bindings(pattern, bindings);
            }
            PatternKind::Or { variants } => {
                for variant in variants {
                    collect_pattern_bindings(variant, bindings);
                }
            }
            PatternKind::Slice { elements } => {
                for element in elements {
                    match element {
                        SlicePatternItem::Element(pattern) => {
                            collect_pattern_bindings(pattern, bindings);
                        }
                        SlicePatternItem::Rest { ident } => {
                            if let Some(ident) = ident {
                                bindings.push(BindingName {
                                    name: ident.name.clone(),
                                    span: ident.span,
                                    source: BindingSource::Decl,
                                });
                            }
                        }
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
        diagnostic
    }

    pub(super) fn pattern_names(pattern: &Pattern) -> Vec<(String, Span, &'static str)> {
        let mut bindings = Vec::new();
        collect_pattern_bindings(pattern, &mut bindings);
        bindings
            .into_iter()
            .map(|b| (b.name, b.span, b.source.label()))
            .collect()
    }
    pub(super) fn module_names(module: &Module) -> Vec<(String, Span, &'static str)> {
        let mut bindings = Vec::new();
        collect_use_bindings(&module.uses, &mut bindings);
        collect_decl_bindings(module, &mut bindings);
        bindings
            .into_iter()
            .map(|b| (b.name, b.span, b.source.label()))
            .collect()
    }
}
fn id(name: &str, offset: u32) -> Ident {
    Ident {
        name: name.into(),
        span: Span::new(offset, offset + 1),
    }
}
fn pat(kind: PatternKind) -> Pattern {
    Pattern {
        kind,
        span: Span::new(0, 100),
    }
}
fn var(name: &str, offset: u32) -> Pattern {
    pat(PatternKind::Var(id(name, offset)))
}
fn expr() -> Expr {
    Expr {
        kind: ExprKind::Identifier(id("guard_excluded", 90)),
        span: Span::new(90, 91),
    }
}
fn empty_module() -> Module {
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
fn check(module: &Module) -> Vec<FrontendDiagnostic> {
    let ast = serde_json::to_value(module).unwrap();
    let mut before = vec![FrontendDiagnostic::new("先行診断")];
    let mut after = before.clone();
    original::collect_use_conflict_diagnostics(module, &mut before);
    collect_use_conflict_diagnostics(module, &mut after);
    let mut without_alias_notes = after.clone();
    for diagnostic in without_alias_notes.iter_mut().skip(1) {
        let notes = diagnostic.notes.len();
        diagnostic
            .notes
            .retain(|note| note.label != "language.use.name_conflict.alias");
        assert_eq!(diagnostic.notes.len() + 1, notes);
    }
    assert_eq!(format!("{before:?}"), format!("{without_alias_notes:?}"));
    assert_eq!(ast, serde_json::to_value(module).unwrap());
    let mut bindings = Vec::new();
    collect_use_bindings(&module.uses, &mut bindings);
    collect_decl_bindings(module, &mut bindings);
    assert_eq!(
        original::module_names(module),
        bindings
            .into_iter()
            .map(|b| (b.name, b.span, b.source.label()))
            .collect::<Vec<_>>()
    );
    after
}
#[test]
fn recursive_pattern_branches_preserve_binding_order_and_excluded_names() {
    let patterns = vec![
        pat(PatternKind::Record {
            fields: vec![
                PatternRecordField {
                    key: id("key_excluded", 1),
                    value: Some(Box::new(var("value", 2))),
                },
                PatternRecordField {
                    key: id("shorthand", 3),
                    value: None,
                },
            ],
            has_rest: true,
        }),
        pat(PatternKind::Constructor {
            name: id("constructor_excluded", 4),
            args: vec![var("arg", 5)],
            source_spelling: None,
        }),
        pat(PatternKind::Guard {
            pattern: Box::new(var("guarded", 6)),
            guard: Box::new(expr()),
        }),
        pat(PatternKind::Binding {
            name: id("outer", 7),
            pattern: Box::new(var("inner", 8)),
            via_at: true,
        }),
        pat(PatternKind::Or {
            variants: vec![var("or1", 9), var("or2", 10)],
        }),
        pat(PatternKind::Slice {
            elements: vec![
                SlicePatternItem::Element(var("element", 11)),
                SlicePatternItem::Rest {
                    ident: Some(id("rest", 12)),
                },
                SlicePatternItem::Rest { ident: None },
            ],
        }),
        pat(PatternKind::Range {
            start: Some(Box::new(var("start", 13))),
            end: Some(Box::new(var("end", 14))),
            inclusive: true,
        }),
        pat(PatternKind::ActivePattern {
            name: id("active_excluded", 15),
            is_partial: true,
            argument: Some(Box::new(var("argument", 16))),
        }),
        pat(PatternKind::Wildcard),
        pat(PatternKind::Regex {
            pattern: "ignored".into(),
            string_kind: crate::parser::ast::StringKind::Normal,
        }),
    ];
    let pattern = pat(PatternKind::Tuple { elements: patterns });
    let ast = serde_json::to_value(&pattern).unwrap();
    let mut actual = Vec::new();
    collect_pattern_bindings(&pattern, &mut actual);
    let actual = actual
        .into_iter()
        .map(|b| (b.name, b.span, b.source.label()))
        .collect::<Vec<_>>();
    assert_eq!(original::pattern_names(&pattern), actual);
    assert_eq!(
        actual.iter().map(|b| b.0.as_str()).collect::<Vec<_>>(),
        vec![
            "value",
            "shorthand",
            "arg",
            "guarded",
            "outer",
            "inner",
            "or1",
            "or2",
            "element",
            "rest",
            "start",
            "end",
            "argument"
        ]
    );
    assert_eq!(ast, serde_json::to_value(pattern).unwrap());
}
#[test]
fn stable_span_order_keeps_first_binding_and_decl_decl_skip() {
    for flags in 0..16 {
        let mut module = empty_module();
        let path = ModulePath::Root {
            segments: vec![id("pkg", 0), id("same", 10)],
        };
        module.uses = vec![
            UseDecl {
                is_pub: false,
                tree: UseTree::Path {
                    path: path.clone(),
                    alias: None,
                },
                span: Span::new(0, 20),
            },
            UseDecl {
                is_pub: true,
                tree: UseTree::Item {
                    path,
                    item: id("item", 21),
                    alias: Some(id("same", 10)),
                },
                span: Span::new(21, 30),
            },
        ];
        for i in 0..4 {
            let offset = if flags & (1 << i) != 0 { 5 + i } else { 10 };
            module.decls.push(Decl {
                attrs: Vec::new(),
                visibility: Visibility::Private,
                kind: DeclKind::Let {
                    comptime: false,
                    pattern: var("same", offset),
                    type_annotation: None,
                    value: expr(),
                },
                span: Span::new(offset, offset + 1),
            });
        }
        let diagnostics = check(&module);
        assert!(diagnostics.len() > 1);
        let first = diagnostics[1].primary_span().unwrap().start;
        assert_eq!(first, 10);
    }
}
#[test]
fn all_use_tree_forms_keep_alias_nested_and_glob_early_returns() {
    let path = ModulePath::Relative {
        head: RelativeHead::Super(1),
        segments: vec![id("path", 1)],
    };
    let item =
        |name: Option<&str>, alias: Option<&str>, glob: bool, nested: Vec<UseItem>| UseItem {
            name: name.map(|s| id(s, 2)),
            alias: alias.map(|s| id(s, 3)),
            glob,
            nested,
            span: Span::new(2, 4),
        };
    let mut module = empty_module();
    module.uses = vec![
        UseDecl {
            is_pub: false,
            tree: UseTree::Brace {
                path: path.clone(),
                items: vec![
                    item(
                        Some("ignored_parent"),
                        None,
                        false,
                        vec![item(Some("nested"), Some("alias"), false, Vec::new())],
                    ),
                    item(Some("glob_excluded"), Some("alias"), true, Vec::new()),
                    item(None, None, false, Vec::new()),
                ],
            },
            span: Span::new(0, 5),
        },
        UseDecl {
            is_pub: false,
            tree: UseTree::StaticItems {
                path,
                items: vec![
                    item(Some("alias"), None, false, Vec::new()),
                    item(None, Some("alone_alias"), false, Vec::new()),
                ],
            },
            span: Span::new(5, 6),
        },
    ];
    let diagnostics = check(&module);
    assert_eq!(diagnostics.len(), 2);
    let expected = original::module_names(&module);
    assert_eq!(
        expected.iter().map(|b| b.0.as_str()).collect::<Vec<_>>(),
        vec!["alias", "alias", "alone_alias"]
    );
}

#[test]
fn repeated_single_segment_import_points_to_both_bindings_and_suggests_an_alias() {
    let parsed = crate::parser::ParserDriver::parse("use std\nuse std\nfn main() -> Int = 0\n");
    let conflict = parsed
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code.as_deref() == Some("language.use.name_conflict"))
        .expect("the `std` namespace is bound by the first import");
    assert_eq!(conflict.primary_span(), Some(Span::new(12, 15)));
    assert_eq!(conflict.notes[0].span, Some(Span::new(4, 7)));
    assert!(conflict.notes[1].message.contains("`as`"));
}
