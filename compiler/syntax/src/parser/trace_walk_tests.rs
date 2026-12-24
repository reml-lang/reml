use super::*;
use crate::parser::ast::{
    Ident, InlineAsmInput, InlineAsmOutput, Pattern, PatternKind, StringKind, TypeAnnot, TypeKind,
};
use crate::parser::ParserTraceEventKind;
mod original {
    use super::*;
    /// Collects trace events from a complete module.
    pub(super) fn append_module_trace_events(module: &Module, events: &mut Vec<ParserTraceEvent>) {
        for effect in &module.effects {
            record_effect_decl_trace_events(effect, events);
        }
        for decl in &module.decls {
            record_decl_trace_events(decl, events);
        }
        for active_pattern in &module.active_patterns {
            record_active_pattern_trace_events(active_pattern, events);
        }
        for function in &module.functions {
            record_function_trace_events(function, events);
        }
        for expr in &module.exprs {
            record_expr_trace_events(expr, events);
        }
    }

    /// Collects trace events from a module body.
    fn append_module_body_trace_events(body: &ModuleBody, events: &mut Vec<ParserTraceEvent>) {
        for effect in &body.effects {
            record_effect_decl_trace_events(effect, events);
        }
        for decl in &body.decls {
            record_decl_trace_events(decl, events);
        }
        for active_pattern in &body.active_patterns {
            record_active_pattern_trace_events(active_pattern, events);
        }
        for function in &body.functions {
            record_function_trace_events(function, events);
        }
        for expr in &body.exprs {
            record_expr_trace_events(expr, events);
        }
    }

    /// Collects trace events from a function.
    fn record_function_trace_events(function: &Function, events: &mut Vec<ParserTraceEvent>) {
        for param in &function.params {
            if let Some(default) = &param.default {
                record_expr_trace_events(default, events);
            }
        }
        record_expr_trace_events(&function.body, events);
    }

    /// Collects trace events from an active pattern.
    fn record_active_pattern_trace_events(
        active_pattern: &ActivePatternDecl,
        events: &mut Vec<ParserTraceEvent>,
    ) {
        for param in &active_pattern.params {
            if let Some(default) = &param.default {
                record_expr_trace_events(default, events);
            }
        }
        record_expr_trace_events(&active_pattern.body, events);
    }

    /// Collects trace events from a declaration.
    fn record_decl_trace_events(decl: &Decl, events: &mut Vec<ParserTraceEvent>) {
        match &decl.kind {
            DeclKind::Let { value, .. } => {
                events.push(ParserTraceEvent::expr_enter("let", decl.span));
                record_expr_trace_events(value, events);
                events.push(ParserTraceEvent::expr_leave("let", decl.span));
            }
            DeclKind::Var { value, .. } => {
                events.push(ParserTraceEvent::expr_enter("var", decl.span));
                record_expr_trace_events(value, events);
                events.push(ParserTraceEvent::expr_leave("var", decl.span));
            }
            DeclKind::Const { value, .. } => {
                events.push(ParserTraceEvent::expr_enter("const", decl.span));
                record_expr_trace_events(value, events);
                events.push(ParserTraceEvent::expr_leave("const", decl.span));
            }
            DeclKind::Test(test) => record_expr_trace_events(&test.body, events),
            DeclKind::Effect(effect) => record_effect_decl_trace_events(effect, events),
            DeclKind::Handler(handler) => {
                events.push(ParserTraceEvent::handler(handler));
            }
            DeclKind::Module(module_decl) => {
                append_module_body_trace_events(&module_decl.body, events);
            }
            DeclKind::Macro(macro_decl) => {
                for param in &macro_decl.params {
                    if let Some(default) = &param.default {
                        record_expr_trace_events(default, events);
                    }
                }
                record_expr_trace_events(&macro_decl.body, events);
            }
            DeclKind::ActorSpec(actor_spec) => {
                for param in &actor_spec.params {
                    if let Some(default) = &param.default {
                        record_expr_trace_events(default, events);
                    }
                }
                record_expr_trace_events(&actor_spec.body, events);
            }
            DeclKind::Fn { .. }
            | DeclKind::Type { .. }
            | DeclKind::Struct(_)
            | DeclKind::Enum(_)
            | DeclKind::Trait(_)
            | DeclKind::Impl(_)
            | DeclKind::Extern { .. } => {}
        }
    }

    /// Collects trace events from an effect declaration.
    fn record_effect_decl_trace_events(effect: &EffectDecl, events: &mut Vec<ParserTraceEvent>) {
        let effect_label = Some(effect.name.name.clone());
        events.push(ParserTraceEvent::effect_enter(
            "decl",
            effect.span,
            effect_label.clone(),
        ));
        for operation in &effect.operations {
            let op_label = format!("{}::{}", effect.name.name, operation.name.name);
            events.push(ParserTraceEvent::effect_enter(
                "operation",
                operation.span,
                Some(op_label.clone()),
            ));
            events.push(ParserTraceEvent::effect_exit(
                "operation",
                operation.span,
                Some(op_label),
            ));
        }
        events.push(ParserTraceEvent::effect_exit(
            "decl",
            effect.span,
            effect_label,
        ));
    }

    /// Collects trace events from a statement.
    fn record_stmt_trace_events(stmt: &Stmt, events: &mut Vec<ParserTraceEvent>) {
        match &stmt.kind {
            StmtKind::Decl { decl } => record_decl_trace_events(decl, events),
            StmtKind::Expr { expr } => record_expr_trace_events(expr, events),
            StmtKind::Assign { target, value } => {
                record_expr_trace_events(target, events);
                record_expr_trace_events(value, events);
            }
            StmtKind::Defer { expr } => record_expr_trace_events(expr, events),
            StmtKind::Expect { condition } | StmtKind::Require { condition } => {
                record_expr_trace_events(condition, events)
            }
        }
    }

    /// Collects trace events from an expression.
    fn record_expr_trace_events(expr: &Expr, events: &mut Vec<ParserTraceEvent>) {
        let kind = expr_trace_kind(expr);
        events.push(ParserTraceEvent::expr_enter(kind, expr.span));
        if let Some(label) = resume_call_label(expr) {
            events.push(ParserTraceEvent::operation_resume(label, expr.span));
        }
        match &expr.kind {
            ExprKind::InterpolatedString { segments, .. } => {
                for segment in segments {
                    if let InterpolatedStringSegment::Expr { expr } = segment {
                        record_expr_trace_events(expr, events);
                    }
                }
            }
            ExprKind::Literal(literal) => record_literal_trace_events(literal, events),
            ExprKind::FixityLiteral(_) => {}
            ExprKind::Identifier(_)
            | ExprKind::ModulePath(_)
            | ExprKind::TypeSelection { .. }
            | ExprKind::WitnessSelection { .. } => {}
            ExprKind::Call { callee, args } => {
                record_expr_trace_events(callee, events);
                for arg in args {
                    record_expr_trace_events(arg, events);
                }
            }
            ExprKind::PerformCall { call } => {
                let label = Some(call.effect.name.clone());
                events.push(ParserTraceEvent::effect_enter(
                    "perform",
                    expr.span,
                    label.clone(),
                ));
                record_expr_trace_events(&call.argument, events);
                events.push(ParserTraceEvent::effect_exit("perform", expr.span, label));
            }
            ExprKind::Resume { value } => {
                record_expr_trace_events(value, events);
            }
            ExprKind::InlineAsm(asm) => {
                for output in &asm.outputs {
                    record_expr_trace_events(&output.target, events);
                }
                for input in &asm.inputs {
                    record_expr_trace_events(&input.expr, events);
                }
            }
            ExprKind::LlvmIr(ir) => {
                for input in &ir.inputs {
                    record_expr_trace_events(input, events);
                }
            }
            ExprKind::Lambda { body, .. } => {
                record_expr_trace_events(body, events);
            }
            ExprKind::AsCast { expr: inner, .. } => {
                record_expr_trace_events(inner, events);
            }
            ExprKind::Pipe { left, right, .. } => {
                record_expr_trace_events(left, events);
                record_expr_trace_events(right, events);
            }
            ExprKind::Binary { left, right, .. } => {
                record_expr_trace_events(left, events);
                record_expr_trace_events(right, events);
            }
            ExprKind::Unary { expr: inner, .. }
            | ExprKind::Rec { expr: inner }
            | ExprKind::Await { expr: inner }
            | ExprKind::Yield { expr: inner }
            | ExprKind::Spawn { expr: inner }
            | ExprKind::Join { expr: inner } => record_expr_trace_events(inner, events),
            ExprKind::RecordUpdate { target, fields } => {
                record_expr_trace_events(target, events);
                for field in fields {
                    record_expr_trace_events(&field.value, events);
                }
            }
            ExprKind::FieldAccess { target, .. }
            | ExprKind::TupleAccess { target, .. }
            | ExprKind::Propagate { expr: target, .. }
            | ExprKind::Loop { body: target }
            | ExprKind::Unsafe { body: target }
            | ExprKind::Defer { body: target }
            | ExprKind::EffectBlock { body: target, .. }
            | ExprKind::Async { body: target, .. } => {
                record_expr_trace_events(target, events);
            }
            ExprKind::Index { target, index } => {
                record_expr_trace_events(target, events);
                record_expr_trace_events(index, events);
            }
            ExprKind::IfElse {
                condition,
                then_branch,
                else_branch,
            } => {
                record_expr_trace_events(condition, events);
                record_expr_trace_events(then_branch, events);
                if let Some(else_branch) = else_branch {
                    record_expr_trace_events(else_branch, events);
                }
            }
            ExprKind::Match { target, arms } => {
                record_expr_trace_events(target, events);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        record_expr_trace_events(guard, events);
                    }
                    record_expr_trace_events(&arm.body, events);
                }
            }
            ExprKind::While {
                condition, body, ..
            } => {
                record_expr_trace_events(condition, events);
                record_expr_trace_events(body, events);
            }
            ExprKind::For { start, end, .. } => {
                record_expr_trace_events(start, events);
                record_expr_trace_events(end, events);
            }
            ExprKind::Handle { handle } => {
                events.push(ParserTraceEvent::handler(&handle.handler));
                record_expr_trace_events(&handle.target, events);
            }
            ExprKind::Break { value } => {
                if let Some(inner) = value {
                    record_expr_trace_events(inner, events);
                }
            }
            ExprKind::Continue => {}
            ExprKind::Block { statements, .. } => {
                for stmt in statements {
                    record_stmt_trace_events(stmt, events);
                }
            }
            ExprKind::Return { value } => {
                if let Some(expr) = value {
                    record_expr_trace_events(expr, events);
                }
            }
            ExprKind::Assign { target, value } => {
                record_expr_trace_events(target, events);
                record_expr_trace_events(value, events);
            }
        }
        events.push(ParserTraceEvent::expr_leave(kind, expr.span));
    }

    /// Collects trace events from a literal expression.
    fn record_literal_trace_events(literal: &Literal, events: &mut Vec<ParserTraceEvent>) {
        match &literal.value {
            LiteralKind::Tuple { elements }
            | LiteralKind::Array { elements }
            | LiteralKind::Buffer { elements }
            | LiteralKind::Set { elements } => {
                for element in elements {
                    record_expr_trace_events(element, events);
                }
            }
            LiteralKind::Record { fields, .. } => {
                for field in fields {
                    record_expr_trace_events(&field.value, events);
                }
            }
            _ => {}
        }
    }

    /// Returns the trace label for an expression kind.
    fn expr_trace_kind(expr: &Expr) -> &'static str {
        match &expr.kind {
            ExprKind::Literal(_) => "literal",
            ExprKind::InterpolatedString { .. } => "interpolated-string",
            ExprKind::FixityLiteral(_) => "fixity",
            ExprKind::Identifier(_) => "identifier",
            ExprKind::ModulePath(_) => "module-path",
            ExprKind::TypeSelection { .. } => "type-selection",
            ExprKind::WitnessSelection { .. } => "witness-selection",
            ExprKind::Call { .. } => "call",
            ExprKind::PerformCall { .. } => "perform",
            ExprKind::Resume { .. } => "resume",
            ExprKind::Lambda { .. } => "lambda",
            ExprKind::Pipe { .. } => "pipe",
            ExprKind::Binary { .. } => "binary",
            ExprKind::Unary { .. } => "unary",
            ExprKind::AsCast { .. } => "as-cast",
            ExprKind::Rec { .. } => "rec",
            ExprKind::FieldAccess { .. } => "field-access",
            ExprKind::RecordUpdate { .. } => "record-update",
            ExprKind::TupleAccess { .. } => "tuple-access",
            ExprKind::Index { .. } => "index",
            ExprKind::Propagate { .. } => "propagate",
            ExprKind::IfElse { .. } => "if",
            ExprKind::Match { .. } => "match",
            ExprKind::While { .. } => "while",
            ExprKind::For { .. } => "for",
            ExprKind::Loop { .. } => "loop",
            ExprKind::Handle { .. } => "handle",
            ExprKind::EffectBlock { .. } => "effect-block",
            ExprKind::Async { .. } => "async",
            ExprKind::Await { .. } => "await",
            ExprKind::Yield { .. } => "yield",
            ExprKind::Spawn { .. } => "spawn",
            ExprKind::Join { .. } => "join",
            ExprKind::Break { .. } => "break",
            ExprKind::Continue => "continue",
            ExprKind::Block { .. } => "block",
            ExprKind::Unsafe { .. } => "unsafe",
            ExprKind::Return { .. } => "return",
            ExprKind::Defer { .. } => "defer",
            ExprKind::Assign { .. } => "assign",
            ExprKind::InlineAsm(_) => "inline-asm",
            ExprKind::LlvmIr(_) => "llvm-ir",
        }
    }

    /// Extracts the trace label for a resume call.
    fn resume_call_label(expr: &Expr) -> Option<String> {
        if let ExprKind::Resume { .. } = &expr.kind {
            return Some("resume".to_string());
        }
        if let ExprKind::Call { callee, .. } = &expr.kind {
            if let ExprKind::Identifier(ident) = &callee.kind {
                if ident.name == "resume" {
                    return Some(ident.name.clone());
                }
            }
        }
        None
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
    Expr::identifier(ident("x", span))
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
fn compare(module: &Module) -> Vec<ParserTraceEvent> {
    let ast = serde_json::to_value(module).unwrap();
    let sentinel = ParserTraceEvent::expr_enter("sentinel", Span::new(0, 0));
    let mut before = vec![sentinel.clone()];
    let mut after = vec![sentinel];
    original::append_module_trace_events(module, &mut before);
    append_module_trace_events(module, &mut after);
    assert_eq!(format!("{before:?}"), format!("{after:?}"));
    assert_eq!(
        serde_json::to_value(&before).unwrap(),
        serde_json::to_value(&after).unwrap()
    );
    assert_eq!(ast, serde_json::to_value(module).unwrap());
    assert_eq!(after.remove(0).label.as_deref(), Some("sentinel"));
    after
}
#[test]
fn compound_expression_branches_keep_event_order_and_excluded_children() {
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
            vec![1, 2],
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
        let events = compare(&module(vec![expr], Vec::new()));
        assert_eq!(
            events
                .iter()
                .filter(
                    |event| matches!(event.kind, ParserTraceEventKind::ExprEnter)
                        && event.label.as_deref() == Some("identifier")
                )
                .map(|event| event.span.start)
                .collect::<Vec<_>>(),
            expected
        );
    }
}
#[test]
fn perform_resume_and_handler_markers_keep_exact_event_sequence() {
    let span = Span::new(100, 101);
    let effect_span = Span::new(80, 81);
    let perform = Expr {
        span,
        kind: ExprKind::PerformCall {
            call: EffectCall {
                effect: ident("E.op", effect_span),
                argument: Box::new(leaf(1)),
            },
        },
    };
    let events = compare(&module(vec![perform], Vec::new()));
    assert_eq!(
        events
            .iter()
            .map(|e| format!("{:?}", e.kind))
            .collect::<Vec<_>>(),
        vec![
            "ExprEnter",
            "EffectEnter",
            "ExprEnter",
            "ExprLeave",
            "EffectExit",
            "ExprLeave"
        ]
    );
    assert_eq!(events[1].label.as_deref(), Some("E.op"));
    assert_eq!(events[1].span, span);
    let resume = Expr::call(
        Expr::identifier(ident("resume", Span::new(2, 3))),
        vec![leaf(4)],
        span,
    );
    let events = compare(&module(vec![resume], Vec::new()));
    assert!(matches!(
        events[1].kind,
        ParserTraceEventKind::OperationResume
    ));
    assert_eq!(events[1].span, span);
    assert_eq!(events[1].label.as_deref(), Some("resume"));
    let handle = Expr {
        span,
        kind: ExprKind::Handle {
            handle: HandleExpr {
                target: Box::new(leaf(1)),
                with_keyword: true,
                handler: crate::parser::ast::HandlerDecl {
                    name: ident("H", effect_span),
                    span: effect_span,
                    entries: vec![crate::parser::ast::HandlerEntry::Return {
                        value_ident: ident("v", span),
                        body: leaf(9),
                        span,
                    }],
                },
            },
        },
    };
    let events = compare(&module(vec![handle], Vec::new()));
    assert!(matches!(
        events[1].kind,
        ParserTraceEventKind::HandlerAccepted
    ));
    assert_eq!(events[1].span, effect_span);
    assert!(!events.iter().any(|e| e.span.start == 9));
}
#[test]
fn literal_collection_children_keep_enter_and_leave_order() {
    let span = Span::new(100, 101);
    let elements = vec![leaf(1), leaf(2)];
    for value in [
        LiteralKind::Tuple {
            elements: elements.clone(),
        },
        LiteralKind::Array {
            elements: elements.clone(),
        },
        LiteralKind::Set { elements },
        LiteralKind::Record {
            type_name: None,
            fields: vec![
                crate::parser::ast::RecordField {
                    key: ident("a", span),
                    value: leaf(1),
                },
                crate::parser::ast::RecordField {
                    key: ident("b", span),
                    value: leaf(2),
                },
            ],
        },
    ] {
        let expr = Expr {
            span,
            kind: ExprKind::Literal(Literal { value }),
        };
        let events = compare(&module(vec![expr], Vec::new()));
        assert_eq!(
            events
                .iter()
                .map(|e| format!("{:?}", e.kind))
                .collect::<Vec<_>>(),
            vec![
                "ExprEnter",
                "ExprEnter",
                "ExprLeave",
                "ExprEnter",
                "ExprLeave",
                "ExprLeave"
            ]
        );
        assert_eq!(events[1].span.start, 1);
        assert_eq!(events[3].span.start, 2);
    }
}
#[test]
fn declaration_and_module_body_orders_match_original_and_public_parser_ast() {
    let span = Span::new(100, 101);
    let pattern = Pattern {
        kind: PatternKind::Wildcard,
        span,
    };
    let param = crate::parser::ast::Param {
        external_label: None,
        pattern: pattern.clone(),
        type_annotation: None,
        default: Some(leaf(1)),
        span,
    };
    let kinds = vec![
        DeclKind::Let {
            comptime: false,
            pattern: pattern.clone(),
            type_annotation: None,
            value: leaf(2),
        },
        DeclKind::Var {
            pattern,
            type_annotation: None,
            value: leaf(2),
        },
        DeclKind::Const {
            comptime: false,
            name: ident("C", span),
            type_annotation: TypeAnnot {
                kind: TypeKind::Ident {
                    name: ident("Int", span),
                },
                span,
                annotation_kind: None,
            },
            value: leaf(2),
        },
        DeclKind::Macro(MacroDecl {
            name: ident("M", span),
            params: vec![param.clone()],
            body: leaf(2),
            span,
        }),
        DeclKind::ActorSpec(ActorSpecDecl {
            name: ident("A", span),
            params: vec![param.clone()],
            body: leaf(2),
            span,
        }),
        DeclKind::Module(crate::parser::ast::ModuleDecl {
            path: crate::parser::ast::ModulePath::Root {
                segments: vec![ident("N", span)],
            },
            span,
            body: ModuleBody {
                effects: Vec::new(),
                functions: Vec::new(),
                active_patterns: vec![ActivePatternDecl {
                    name: ident("P", span),
                    is_partial: false,
                    params: vec![param],
                    body: leaf(2),
                    span,
                    attrs: Vec::new(),
                    visibility: crate::parser::ast::Visibility::Private,
                }],
                decls: Vec::new(),
                exprs: vec![leaf(3)],
            },
        }),
    ];
    for (i, kind) in kinds.into_iter().enumerate() {
        let decl = Decl {
            attrs: Vec::new(),
            visibility: crate::parser::ast::Visibility::Private,
            span,
            kind,
        };
        let events = compare(&module(Vec::new(), vec![decl]));
        let seen = events
            .iter()
            .filter(|e| {
                matches!(e.kind, ParserTraceEventKind::ExprEnter)
                    && e.label.as_deref() == Some("identifier")
            })
            .map(|e| e.span.start)
            .collect::<Vec<_>>();
        assert_eq!(
            seen,
            if i < 3 {
                vec![2]
            } else if i < 5 {
                vec![1, 2]
            } else {
                vec![1, 2, 3]
            }
        );
    }
    for source in ["fn f(x: int) = x", "fn f() = 1 + 2"] {
        let parsed = crate::parser::ParserDriver::parse(source);
        compare(&parsed.value.expect("公開正常parserのASTを走査"));
    }
}
#[test]
fn effect_and_operation_labels_precede_declarations_and_expression_events() {
    let span = Span::new(100, 101);
    let mut input = module(
        vec![leaf(30)],
        vec![Decl {
            attrs: Vec::new(),
            visibility: crate::parser::ast::Visibility::Private,
            span,
            kind: DeclKind::Let {
                comptime: false,
                pattern: Pattern {
                    kind: PatternKind::Wildcard,
                    span,
                },
                type_annotation: None,
                value: leaf(20),
            },
        }],
    );
    input.effects = vec![EffectDecl {
        attrs: Vec::new(),
        name: ident("効果", Span::new(1, 2)),
        span: Span::new(1, 2),
        tag: None,
        operations: vec![crate::parser::ast::OperationDecl {
            attrs: Vec::new(),
            name: ident("操作", Span::new(3, 4)),
            signature: None,
            span: Span::new(3, 4),
        }],
    }];
    let events = compare(&input);
    assert_eq!(
        events[..4]
            .iter()
            .map(|e| e.label.as_deref())
            .collect::<Vec<_>>(),
        vec![
            Some("効果"),
            Some("効果::操作"),
            Some("効果::操作"),
            Some("効果")
        ]
    );
    assert_eq!(
        events[..4].iter().map(|e| e.span.start).collect::<Vec<_>>(),
        vec![1, 3, 3, 1]
    );
    assert!(matches!(events[4].kind, ParserTraceEventKind::ExprEnter));
    assert_eq!(events[4].label.as_deref(), Some("let"));
    assert_eq!(events.last().unwrap().span.start, 30);
}
