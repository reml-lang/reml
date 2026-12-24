use super::*;
use crate::parser::ast::{
    self, HandleExpr, HandlerDecl, HandlerEntry, Ident, InlineAsmInput, InlineAsmOutput, Pattern,
    PatternKind, StringKind, TypeAnnot, TypeKind, Visibility,
};
use crate::span::Span;
mod original {
    use super::*;
    /// Adds diagnostics for missing `with` keywords in handle expressions.
    pub(super) fn collect_effect_handler_diagnostics(
        module: &Module,
        diagnostics: &mut Vec<FrontendDiagnostic>,
    ) {
        let already_reported = diagnostics.iter().any(|diag| {
            diag.code
                .as_deref()
                .map(|code| code == "effects.handler.missing_with")
                .unwrap_or(false)
                || diag
                    .codes
                    .iter()
                    .any(|code| code == "effects.handler.missing_with")
        });
        if already_reported {
            return;
        }

        fn record(expr: &Expr, diagnostics: &mut Vec<FrontendDiagnostic>) {
            if let ExprKind::Handle { handle } = &expr.kind {
                if !handle.with_keyword {
                    let mut diagnostic = FrontendDiagnostic::new(
                        "`handle expr with handler` 構文で `with` キーワードが欠落しています。",
                    )
                    .with_severity(DiagnosticSeverity::Error)
                    .with_domain(DiagnosticDomain::Parser)
                    .with_code("effects.handler.missing_with")
                    .with_recoverability(Recoverability::Recoverable)
                    .with_span(handle.handler.span);
                    diagnostic.add_note(DiagnosticNote::new(
                        "effects.handler.fix",
                        "`handle emit() with handler Console { ... }` の形式へ修正してください。",
                    ));
                    diagnostics.push(diagnostic);
                }
                record(&handle.target, diagnostics);
            }
            match &expr.kind {
                ExprKind::Literal(_)
                | ExprKind::FixityLiteral(_)
                | ExprKind::Identifier(_)
                | ExprKind::ModulePath(_)
                | ExprKind::TypeSelection { .. }
                | ExprKind::WitnessSelection { .. } => {}
                ExprKind::InterpolatedString { segments, .. } => {
                    for segment in segments {
                        if let InterpolatedStringSegment::Expr { expr } = segment {
                            record(expr, diagnostics);
                        }
                    }
                }
                ExprKind::Call { callee, args } => {
                    record(callee, diagnostics);
                    for arg in args {
                        record(arg, diagnostics);
                    }
                }
                ExprKind::PerformCall { call } => record(&call.argument, diagnostics),
                ExprKind::Resume { value } => record(value, diagnostics),
                ExprKind::InlineAsm(asm) => {
                    for output in &asm.outputs {
                        record(&output.target, diagnostics);
                    }
                    for input in &asm.inputs {
                        record(&input.expr, diagnostics);
                    }
                }
                ExprKind::LlvmIr(ir) => {
                    for input in &ir.inputs {
                        record(input, diagnostics);
                    }
                }
                ExprKind::Lambda { body, .. }
                | ExprKind::Loop { body }
                | ExprKind::Unsafe { body }
                | ExprKind::Defer { body }
                | ExprKind::EffectBlock { body, .. }
                | ExprKind::Async { body, .. } => record(body, diagnostics),
                ExprKind::AsCast { expr: inner, .. } => record(inner, diagnostics),
                ExprKind::Pipe { left, right, .. } | ExprKind::Binary { left, right, .. } => {
                    record(left, diagnostics);
                    record(right, diagnostics);
                }
                ExprKind::Unary { expr: inner, .. }
                | ExprKind::Rec { expr: inner }
                | ExprKind::Propagate { expr: inner, .. }
                | ExprKind::Return { value: Some(inner) } => record(inner, diagnostics),
                ExprKind::Await { expr: inner }
                | ExprKind::Spawn { expr: inner }
                | ExprKind::Join { expr: inner }
                | ExprKind::Yield { expr: inner } => record(inner, diagnostics),
                ExprKind::Break { value } => {
                    if let Some(inner) = value {
                        record(inner, diagnostics);
                    }
                }
                ExprKind::Return { value: None } | ExprKind::Continue => {}
                ExprKind::RecordUpdate { target, fields } => {
                    record(target, diagnostics);
                    for field in fields {
                        record(&field.value, diagnostics);
                    }
                }
                ExprKind::FieldAccess { target, .. }
                | ExprKind::TupleAccess { target, .. }
                | ExprKind::Index { target, .. } => record(target, diagnostics),
                ExprKind::IfElse {
                    condition,
                    then_branch,
                    else_branch,
                } => {
                    record(condition, diagnostics);
                    record(then_branch, diagnostics);
                    if let Some(branch) = else_branch {
                        record(branch, diagnostics);
                    }
                }
                ExprKind::Match { target, arms } => {
                    record(target, diagnostics);
                    for arm in arms {
                        if let Some(guard) = &arm.guard {
                            record(guard, diagnostics);
                        }
                        record(&arm.body, diagnostics);
                    }
                }
                ExprKind::While {
                    condition, body, ..
                } => {
                    record(condition, diagnostics);
                    record(body, diagnostics);
                }
                ExprKind::For { start, end, .. } => {
                    record(start, diagnostics);
                    record(end, diagnostics);
                }
                ExprKind::Block { statements, .. } => {
                    for stmt in statements {
                        match &stmt.kind {
                            StmtKind::Decl { decl } => match &decl.kind {
                                DeclKind::Let { value, .. }
                                | DeclKind::Var { value, .. }
                                | DeclKind::Const { value, .. } => record(value, diagnostics),
                                _ => {}
                            },
                            StmtKind::Expr { expr } | StmtKind::Defer { expr } => {
                                record(expr, diagnostics)
                            }
                            StmtKind::Expect { condition } | StmtKind::Require { condition } => {
                                record(condition, diagnostics)
                            }
                            StmtKind::Assign { target, value } => {
                                record(target, diagnostics);
                                record(value, diagnostics);
                            }
                        }
                    }
                }
                ExprKind::Assign { target, value } => {
                    record(target, diagnostics);
                    record(value, diagnostics);
                }
                ExprKind::Handle { .. } => {}
            }
        }

        fn record_module_body(body: &ModuleBody, diagnostics: &mut Vec<FrontendDiagnostic>) {
            for function in &body.functions {
                record(&function.body, diagnostics);
            }
            for active_pattern in &body.active_patterns {
                for param in &active_pattern.params {
                    if let Some(default) = &param.default {
                        record(default, diagnostics);
                    }
                }
                record(&active_pattern.body, diagnostics);
            }
            for decl in &body.decls {
                match &decl.kind {
                    DeclKind::Let { value, .. }
                    | DeclKind::Var { value, .. }
                    | DeclKind::Const { value, .. } => record(value, diagnostics),
                    DeclKind::Module(module_decl) => {
                        record_module_body(&module_decl.body, diagnostics)
                    }
                    DeclKind::Macro(macro_decl) => {
                        for param in &macro_decl.params {
                            if let Some(default) = &param.default {
                                record(default, diagnostics);
                            }
                        }
                        record(&macro_decl.body, diagnostics);
                    }
                    DeclKind::ActorSpec(actor_spec) => {
                        for param in &actor_spec.params {
                            if let Some(default) = &param.default {
                                record(default, diagnostics);
                            }
                        }
                        record(&actor_spec.body, diagnostics);
                    }
                    _ => {}
                }
            }
            for expr in &body.exprs {
                record(expr, diagnostics);
            }
        }

        for function in &module.functions {
            record(&function.body, diagnostics);
        }
        for active_pattern in &module.active_patterns {
            for param in &active_pattern.params {
                if let Some(default) = &param.default {
                    record(default, diagnostics);
                }
            }
            record(&active_pattern.body, diagnostics);
        }
        for decl in &module.decls {
            match &decl.kind {
                DeclKind::Let { value, .. }
                | DeclKind::Var { value, .. }
                | DeclKind::Const { value, .. } => record(value, diagnostics),
                DeclKind::Module(module_decl) => {
                    record_module_body(&module_decl.body, diagnostics);
                }
                DeclKind::Macro(macro_decl) => {
                    for param in &macro_decl.params {
                        if let Some(default) = &param.default {
                            record(default, diagnostics);
                        }
                    }
                    record(&macro_decl.body, diagnostics);
                }
                DeclKind::ActorSpec(actor_spec) => {
                    for param in &actor_spec.params {
                        if let Some(default) = &param.default {
                            record(default, diagnostics);
                        }
                    }
                    record(&actor_spec.body, diagnostics);
                }
                _ => {}
            }
        }
        for expr in &module.exprs {
            record(expr, diagnostics);
        }
    }
}
fn ident(name: &str, span: Span) -> Ident {
    Ident {
        name: name.into(),
        span,
    }
}
fn leaf(offset: u32) -> Expr {
    let span = Span::new(offset, offset + 1);
    Expr {
        span,
        kind: ExprKind::Handle {
            handle: HandleExpr {
                target: Box::new(Expr::identifier(ident("x", span))),
                with_keyword: false,
                handler: HandlerDecl {
                    name: ident("H", span),
                    entries: Vec::new(),
                    span,
                },
            },
        },
    }
}
fn module(exprs: Vec<Expr>, decls: Vec<Decl>) -> Module {
    Module {
        inserted_delimiters: Vec::new(),
        cfg_exclusions: Vec::new(),
        header: None,
        uses: Vec::new(),
        effects: Vec::new(),
        functions: Vec::new(),
        active_patterns: Vec::new(),
        decls,
        exprs,
    }
}
fn compare(module: &Module) -> Vec<FrontendDiagnostic> {
    let ast = serde_json::to_value(module).unwrap();
    let sentinel = FrontendDiagnostic::new("既存診断").with_code("sentinel");
    let mut before = vec![sentinel.clone()];
    let mut after = vec![sentinel];
    original::collect_effect_handler_diagnostics(module, &mut before);
    collect_effect_handler_diagnostics(module, &mut after);
    assert_eq!(format!("{before:?}"), format!("{after:?}"));
    assert_eq!(ast, serde_json::to_value(module).unwrap());
    after.remove(0);
    after
}
#[test]
fn compound_expression_branches_keep_diagnostic_order_and_excluded_children() {
    let span = Span::new(100, 101);
    let a = leaf(1);
    let b = leaf(2);
    let c = leaf(3);
    let d = leaf(4);
    let cases = vec![
        (
            vec![1],
            Expr::interpolated_string(
                vec![
                    InterpolatedStringSegment::Text { value: "x".into() },
                    InterpolatedStringSegment::Expr {
                        expr: Box::new(a.clone()),
                    },
                ],
                StringKind::Normal,
                span,
            ),
        ),
        (
            vec![1, 2, 3],
            Expr::call(a.clone(), vec![b.clone(), c.clone()], span),
        ),
        (
            vec![1, 2, 3],
            Expr::if_else(a.clone(), b.clone(), c.clone(), span),
        ),
        (
            vec![1, 4],
            Expr {
                span,
                kind: ExprKind::While {
                    pattern: None,
                    condition: Box::new(a.clone()),
                    body: Box::new(d.clone()),
                },
            },
        ),
        (
            vec![1, 2, 3],
            Expr {
                span,
                kind: ExprKind::Match {
                    target: Box::new(a.clone()),
                    arms: vec![MatchArm {
                        requires_exit: false,
                        pattern: Pattern {
                            kind: PatternKind::Wildcard,
                            span,
                        },
                        guard: Some(b.clone()),
                        guard_used_if: false,
                        body: c.clone(),
                        alias: None,
                        span,
                    }],
                },
            },
        ),
        (
            vec![1, 2],
            Expr {
                span,
                kind: ExprKind::InlineAsm(InlineAsmExpr {
                    template: "nop".into(),
                    outputs: vec![InlineAsmOutput {
                        constraint: "=r".into(),
                        target: a.clone(),
                    }],
                    inputs: vec![InlineAsmInput {
                        constraint: "r".into(),
                        expr: b.clone(),
                    }],
                    clobbers: Vec::new(),
                    options: Vec::new(),
                }),
            },
        ),
        (
            vec![1, 2],
            Expr {
                span,
                kind: ExprKind::LlvmIr(LlvmIrExpr {
                    result_type: TypeAnnot {
                        kind: TypeKind::Ident {
                            name: ident("Int", span),
                        },
                        annotation_kind: None,
                        span,
                    },
                    template: "ret i64 0".into(),
                    inputs: vec![a.clone(), b.clone()],
                }),
            },
        ),
        (
            vec![1],
            Expr {
                span,
                kind: ExprKind::Index {
                    target: Box::new(a.clone()),
                    index: Box::new(b.clone()),
                },
            },
        ),
        (
            vec![1, 2],
            Expr {
                span,
                kind: ExprKind::Block {
                    comptime: false,
                    attrs: Vec::new(),
                    statements: vec![
                        Stmt {
                            terminated_with_semicolon: false,
                            span,
                            kind: StmtKind::Expr {
                                expr: Box::new(a.clone()),
                            },
                        },
                        Stmt {
                            terminated_with_semicolon: false,
                            span,
                            kind: StmtKind::Defer {
                                expr: Box::new(b.clone()),
                            },
                        },
                    ],
                    defers: vec![c.clone()],
                },
            },
        ),
    ];
    for (expected, expr) in cases {
        let diagnostics = compare(&module(vec![expr], Vec::new()));
        assert_eq!(
            diagnostics
                .iter()
                .map(|d| d.primary_span().unwrap().start)
                .collect::<Vec<_>>(),
            expected
        );
        assert!(diagnostics
            .iter()
            .all(|d| d.code.as_deref() == Some("effects.handler.missing_with")));
    }
}

#[test]
fn handle_target_is_after_own_diagnostic_and_handler_entries_are_excluded() {
    let span = Span::new(50, 51);
    let inner = leaf(2);
    let mut outer = leaf(1);
    let ExprKind::Handle { handle } = &mut outer.kind else {
        unreachable!()
    };
    *handle.target = inner;
    handle.handler.entries = vec![HandlerEntry::Return {
        value_ident: ident("v", span),
        body: leaf(3),
        span,
    }];
    let diagnostics = compare(&module(vec![outer], Vec::new()));
    assert_eq!(
        diagnostics
            .iter()
            .map(|x| x.primary_span().unwrap().start)
            .collect::<Vec<_>>(),
        vec![1, 2]
    );
}
#[test]
fn existing_primary_or_secondary_handler_code_suppresses_entire_collector() {
    let input = module(vec![leaf(1), leaf(2)], Vec::new());
    for secondary in [false, true] {
        let mut sentinel = FrontendDiagnostic::new("既存");
        if secondary {
            sentinel.codes.push("effects.handler.missing_with".into());
        } else {
            sentinel.code = Some("effects.handler.missing_with".into());
        }
        let mut before = vec![sentinel.clone()];
        let mut after = vec![sentinel];
        original::collect_effect_handler_diagnostics(&input, &mut before);
        collect_effect_handler_diagnostics(&input, &mut after);
        assert_eq!(format!("{before:?}"), format!("{after:?}"));
        assert_eq!(after.len(), 1);
    }
}
#[test]
fn declarations_and_module_bodies_keep_defaults_then_body_order() {
    let span = Span::new(100, 101);
    let pattern = Pattern {
        kind: PatternKind::Wildcard,
        span,
    };
    let param = ast::Param {
        external_label: None,
        pattern: pattern.clone(),
        type_annotation: None,
        default: Some(leaf(1)),
        span,
    };
    let kinds = vec![
        (
            vec![1, 2],
            DeclKind::Macro(ast::MacroDecl {
                name: ident("M", span),
                params: vec![param.clone()],
                body: leaf(2),
                span,
            }),
        ),
        (
            vec![1, 2],
            DeclKind::ActorSpec(ast::ActorSpecDecl {
                name: ident("A", span),
                params: vec![param.clone()],
                body: leaf(2),
                span,
            }),
        ),
        (
            vec![2],
            DeclKind::Let {
                comptime: false,
                pattern: pattern.clone(),
                type_annotation: None,
                value: leaf(2),
            },
        ),
        (
            Vec::new(),
            DeclKind::Handler(HandlerDecl {
                name: ident("H", span),
                entries: vec![HandlerEntry::Return {
                    value_ident: ident("v", span),
                    body: leaf(2),
                    span,
                }],
                span,
            }),
        ),
        (
            vec![1, 2, 3],
            DeclKind::Module(ast::ModuleDecl {
                path: ast::ModulePath::Root {
                    segments: vec![ident("N", span)],
                },
                span,
                body: ModuleBody {
                    effects: Vec::new(),
                    functions: Vec::new(),
                    active_patterns: vec![ast::ActivePatternDecl {
                        name: ident("P", span),
                        is_partial: false,
                        params: vec![param],
                        body: leaf(2),
                        span,
                        attrs: Vec::new(),
                        visibility: Visibility::Private,
                    }],
                    decls: Vec::new(),
                    exprs: vec![leaf(3)],
                },
            }),
        ),
    ];
    for (expected, kind) in kinds {
        let decl = Decl {
            attrs: Vec::new(),
            visibility: Visibility::Private,
            span,
            kind,
        };
        let diagnostics = compare(&module(Vec::new(), vec![decl]));
        assert_eq!(
            diagnostics
                .iter()
                .map(|x| x.primary_span().unwrap().start)
                .collect::<Vec<_>>(),
            expected
        );
    }
}
#[test]
fn all_statement_forms_keep_initializer_and_assignment_child_order() {
    let span = Span::new(100, 101);
    let pattern = Pattern {
        kind: PatternKind::Wildcard,
        span,
    };
    let decl = Decl {
        attrs: Vec::new(),
        visibility: Visibility::Private,
        span,
        kind: DeclKind::Var {
            pattern,
            type_annotation: None,
            value: leaf(1),
        },
    };
    let kinds = vec![
        StmtKind::Decl {
            decl: Box::new(decl),
        },
        StmtKind::Expr {
            expr: Box::new(leaf(2)),
        },
        StmtKind::Defer {
            expr: Box::new(leaf(3)),
        },
        StmtKind::Expect {
            condition: Box::new(leaf(4)),
        },
        StmtKind::Require {
            condition: Box::new(leaf(5)),
        },
        StmtKind::Assign {
            target: Box::new(leaf(6)),
            value: Box::new(leaf(7)),
        },
    ];
    let expr = Expr {
        span,
        kind: ExprKind::Block {
            comptime: false,
            attrs: Vec::new(),
            statements: kinds
                .into_iter()
                .map(|kind| Stmt {
                    span,
                    kind,
                    terminated_with_semicolon: false,
                })
                .collect(),
            defers: vec![leaf(8)],
        },
    };
    let diagnostics = compare(&module(vec![expr], Vec::new()));
    assert_eq!(
        diagnostics
            .iter()
            .map(|x| x.primary_span().unwrap().start)
            .collect::<Vec<_>>(),
        vec![1, 2, 3, 4, 5, 6, 7]
    );
}
