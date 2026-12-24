use super::*;
use crate::parser::ast::{
    Ident, InlineAsmInput, InlineAsmOutput, Pattern, PatternKind, StringKind, TypeAnnot, TypeKind,
};
use crate::span::Span;
mod original {
    use super::*;
    /// Detects invalid uses of `rec`.
    pub(super) fn collect_rec_lambda_diagnostics(
        module: &Module,
        diagnostics: &mut Vec<FrontendDiagnostic>,
    ) {
        fn rec_invalid_form(span: Span) -> FrontendDiagnostic {
            FrontendDiagnostic::new("`rec` の後ろは識別子のみ許可されます。")
                .with_severity(DiagnosticSeverity::Error)
                .with_domain(DiagnosticDomain::Parser)
                .with_code("parser.rec.invalid_form")
                .with_recoverability(Recoverability::Recoverable)
                .with_span(span)
        }

        fn rec_unsupported_position(span: Span) -> FrontendDiagnostic {
            FrontendDiagnostic::new("`rec` を代入対象として使用できません。")
                .with_severity(DiagnosticSeverity::Error)
                .with_domain(DiagnosticDomain::Parser)
                .with_code("parser.rec.unsupported_position")
                .with_recoverability(Recoverability::Recoverable)
                .with_span(span)
        }

        fn walk_expr(expr: &Expr, diagnostics: &mut Vec<FrontendDiagnostic>) {
            match &expr.kind {
                ExprKind::InterpolatedString { segments, .. } => {
                    for segment in segments {
                        if let InterpolatedStringSegment::Expr { expr } = segment {
                            walk_expr(expr, diagnostics);
                        }
                    }
                }
                ExprKind::Lambda {
                    params: _, body, ..
                } => {
                    walk_expr(body, diagnostics);
                }
                ExprKind::Rec { expr: inner } => {
                    if !matches!(inner.kind, ExprKind::Identifier(_)) {
                        diagnostics.push(rec_invalid_form(inner.span));
                    }
                    walk_expr(inner, diagnostics);
                }
                ExprKind::Assign { target, value } => {
                    if matches!(target.kind, ExprKind::Rec { .. }) {
                        diagnostics.push(rec_unsupported_position(target.span));
                    }
                    walk_expr(target, diagnostics);
                    walk_expr(value, diagnostics);
                }
                ExprKind::Call { callee, args } => {
                    walk_expr(callee, diagnostics);
                    for arg in args {
                        walk_expr(arg, diagnostics);
                    }
                }
                ExprKind::PerformCall { call } => walk_expr(&call.argument, diagnostics),
                ExprKind::Resume { value } => walk_expr(value, diagnostics),
                ExprKind::InlineAsm(asm) => {
                    for output in &asm.outputs {
                        walk_expr(&output.target, diagnostics);
                    }
                    for input in &asm.inputs {
                        walk_expr(&input.expr, diagnostics);
                    }
                }
                ExprKind::LlvmIr(ir) => {
                    for input in &ir.inputs {
                        walk_expr(input, diagnostics);
                    }
                }
                ExprKind::Pipe { left, right, .. } | ExprKind::Binary { left, right, .. } => {
                    walk_expr(left, diagnostics);
                    walk_expr(right, diagnostics);
                }
                ExprKind::AsCast { expr: inner, .. } => walk_expr(inner, diagnostics),
                ExprKind::Unary { expr: inner, .. }
                | ExprKind::Propagate { expr: inner, .. }
                | ExprKind::Return { value: Some(inner) }
                | ExprKind::Await { expr: inner }
                | ExprKind::Spawn { expr: inner }
                | ExprKind::Join { expr: inner }
                | ExprKind::Yield { expr: inner } => walk_expr(inner, diagnostics),
                ExprKind::Break { value: Some(inner) } => walk_expr(inner, diagnostics),
                ExprKind::RecordUpdate { target, fields } => {
                    walk_expr(target, diagnostics);
                    for field in fields {
                        walk_expr(&field.value, diagnostics);
                    }
                }
                ExprKind::FieldAccess { target, .. }
                | ExprKind::TupleAccess { target, .. }
                | ExprKind::Index { target, .. } => walk_expr(target, diagnostics),
                ExprKind::IfElse {
                    condition,
                    then_branch,
                    else_branch,
                } => {
                    walk_expr(condition, diagnostics);
                    walk_expr(then_branch, diagnostics);
                    if let Some(branch) = else_branch.as_deref() {
                        walk_expr(branch, diagnostics);
                    }
                }
                ExprKind::Match { target, arms } => {
                    walk_expr(target, diagnostics);
                    for arm in arms {
                        if let Some(guard) = &arm.guard {
                            walk_expr(guard, diagnostics);
                        }
                        walk_expr(&arm.body, diagnostics);
                    }
                }
                ExprKind::While {
                    condition, body, ..
                } => {
                    walk_expr(condition, diagnostics);
                    walk_expr(body, diagnostics);
                }
                ExprKind::For { start, end, .. } => {
                    walk_expr(start, diagnostics);
                    walk_expr(end, diagnostics);
                }
                ExprKind::Loop { body }
                | ExprKind::Unsafe { body }
                | ExprKind::Defer { body }
                | ExprKind::EffectBlock { body, .. }
                | ExprKind::Async { body, .. } => walk_expr(body, diagnostics),
                ExprKind::Block {
                    statements, defers, ..
                } => {
                    for stmt in statements {
                        walk_stmt(stmt, diagnostics);
                    }
                    for defer in defers {
                        walk_expr(defer, diagnostics);
                    }
                }
                ExprKind::Break { value: None }
                | ExprKind::Return { value: None }
                | ExprKind::Continue
                | ExprKind::Literal(_)
                | ExprKind::FixityLiteral(_)
                | ExprKind::Identifier(_)
                | ExprKind::ModulePath(_)
                | ExprKind::TypeSelection { .. }
                | ExprKind::WitnessSelection { .. }
                | ExprKind::Handle { .. } => {}
            }
        }

        fn walk_stmt(stmt: &Stmt, diagnostics: &mut Vec<FrontendDiagnostic>) {
            match &stmt.kind {
                StmtKind::Decl { decl } => match &decl.kind {
                    DeclKind::Let { value, .. }
                    | DeclKind::Var { value, .. }
                    | DeclKind::Const { value, .. } => walk_expr(value, diagnostics),
                    _ => {}
                },
                StmtKind::Expr { expr } | StmtKind::Defer { expr } => walk_expr(expr, diagnostics),
                StmtKind::Expect { condition } | StmtKind::Require { condition } => {
                    walk_expr(condition, diagnostics)
                }
                StmtKind::Assign { target, value } => {
                    if matches!(target.kind, ExprKind::Rec { .. }) {
                        diagnostics.push(rec_unsupported_position(target.span));
                    }
                    walk_expr(target, diagnostics);
                    walk_expr(value, diagnostics);
                }
            }
        }

        fn walk_decl(decl: &Decl, diagnostics: &mut Vec<FrontendDiagnostic>) {
            match &decl.kind {
                DeclKind::Let { value, .. }
                | DeclKind::Var { value, .. }
                | DeclKind::Const { value, .. } => walk_expr(value, diagnostics),
                DeclKind::Handler(handler) => {
                    for entry in &handler.entries {
                        if let HandlerEntry::Operation { body, .. } = entry {
                            walk_expr(body, diagnostics);
                        }
                    }
                }
                _ => {}
            }
        }

        for function in &module.functions {
            walk_expr(&function.body, diagnostics);
        }
        for active in &module.active_patterns {
            walk_expr(&active.body, diagnostics);
        }
        for decl in &module.decls {
            walk_decl(decl, diagnostics);
        }
        for expr in &module.exprs {
            walk_expr(expr, diagnostics);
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
        kind: ExprKind::Rec {
            expr: Box::new(Expr::int(1, "1".into(), span)),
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
    original::collect_rec_lambda_diagnostics(module, &mut before);
    collect_rec_lambda_diagnostics(module, &mut after);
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
            vec![1, 2, 3],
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
            .all(|d| d.code.as_deref() == Some("parser.rec.invalid_form")));
    }
}

#[test]
fn assignment_reports_position_then_target_form_then_value() {
    let span = Span::new(100, 101);
    let input = Expr {
        span,
        kind: ExprKind::Assign {
            target: Box::new(leaf(1)),
            value: Box::new(leaf(2)),
        },
    };
    let diagnostics = compare(&module(vec![input.clone()], Vec::new()));
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.code.as_deref())
            .collect::<Vec<_>>(),
        vec![
            Some("parser.rec.unsupported_position"),
            Some("parser.rec.invalid_form"),
            Some("parser.rec.invalid_form")
        ]
    );
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.primary_span().unwrap().start)
            .collect::<Vec<_>>(),
        vec![1, 1, 2]
    );
    let block = Expr {
        span,
        kind: ExprKind::Block {
            comptime: false,
            attrs: Vec::new(),
            statements: vec![Stmt {
                terminated_with_semicolon: false,
                span,
                kind: StmtKind::Assign {
                    target: Box::new(leaf(1)),
                    value: Box::new(leaf(2)),
                },
            }],
            defers: vec![leaf(3)],
        },
    };
    let diagnostics = compare(&module(vec![block], Vec::new()));
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.primary_span().unwrap().start)
            .collect::<Vec<_>>(),
        vec![1, 1, 2, 3]
    );
}
#[test]
fn identifier_rec_is_valid_but_nested_invalid_rec_keeps_outer_first() {
    let span = Span::new(100, 101);
    let valid = Expr {
        span,
        kind: ExprKind::Rec {
            expr: Box::new(Expr::identifier(ident("f", span))),
        },
    };
    assert!(compare(&module(vec![valid], Vec::new())).is_empty());
    let outer = Expr {
        span,
        kind: ExprKind::Rec {
            expr: Box::new(leaf(1)),
        },
    };
    let diagnostics = compare(&module(vec![outer], Vec::new()));
    assert_eq!(diagnostics.len(), 2);
    assert!(diagnostics
        .iter()
        .all(|d| d.primary_span().unwrap().start == 1));
}
#[test]
fn declaration_handler_operations_keep_order_and_return_entries_are_excluded() {
    let span = Span::new(100, 101);
    let decl = Decl {
        attrs: Vec::new(),
        visibility: crate::parser::ast::Visibility::Private,
        span,
        kind: DeclKind::Handler(crate::parser::ast::HandlerDecl {
            name: ident("H", span),
            entries: vec![
                HandlerEntry::Operation {
                    attrs: Vec::new(),
                    name: ident("op", span),
                    params: Vec::new(),
                    body: leaf(1),
                    span,
                },
                HandlerEntry::Return {
                    value_ident: ident("v", span),
                    body: leaf(2),
                    span,
                },
                HandlerEntry::Operation {
                    attrs: Vec::new(),
                    name: ident("other", span),
                    params: Vec::new(),
                    body: leaf(3),
                    span,
                },
            ],
            span,
        }),
    };
    let diagnostics = compare(&module(Vec::new(), vec![decl]));
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.primary_span().unwrap().start)
            .collect::<Vec<_>>(),
        vec![1, 3]
    );
    for source in ["fn f(x: int) = rec f", "fn plain() = 1"] {
        let parsed = crate::parser::ParserDriver::parse(source);
        let value = parsed.value.expect("公開parserの正常関数を保持");
        assert!(compare(&value).is_empty(), "{source}");
    }
}
