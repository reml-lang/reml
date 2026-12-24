use super::*;
use crate::parser::ast::{
    Ident, InlineAsmInput, InlineAsmOutput, Pattern, PatternKind, StringKind, TypeAnnot, TypeKind,
    Visibility,
};
use crate::span::Span;

mod original {
    use super::*;
    /// Checks the common contract for built-in attributes and the syntax specific to `@intrinsic`.
    pub(super) fn collect_attribute_diagnostics(
        module: &Module,
        diagnostics: &mut Vec<FrontendDiagnostic>,
    ) {
        fn report_intrinsic_error(
            attr: &Attribute,
            message: impl Into<String>,
            diagnostics: &mut Vec<FrontendDiagnostic>,
        ) {
            let diagnostic = FrontendDiagnostic::new(message)
                .with_severity(DiagnosticSeverity::Error)
                .with_domain(DiagnosticDomain::Parser)
                .with_code("native.intrinsic.invalid_syntax")
                .with_recoverability(Recoverability::Recoverable)
                .with_span(attr.span);
            diagnostics.push(diagnostic);
        }

        fn intrinsic_literal_arg(attr: &Attribute) -> Option<&str> {
            if attr.args.len() != 1 {
                return None;
            }
            match &attr.args[0].kind {
                ExprKind::Literal(Literal {
                    value: LiteralKind::String { value, .. },
                }) => Some(value.as_str()),
                _ => None,
            }
        }

        fn validate_intrinsic_attr(
            attr: &Attribute,
            allow_on_target: bool,
            target_label: &str,
            diagnostics: &mut Vec<FrontendDiagnostic>,
        ) {
            if attr.name.name != "intrinsic" {
                return;
            }
            if !allow_on_target {
                report_intrinsic_error(
                    attr,
                    format!("`@intrinsic` は関数宣言にのみ付与できます（対象: {target_label}）。"),
                    diagnostics,
                );
                return;
            }
            if intrinsic_literal_arg(attr).is_none() {
                report_intrinsic_error(
                    attr,
                    "`@intrinsic(\"llvm.sqrt.f64\")` の形式で intrinsic 名を指定してください。",
                    diagnostics,
                );
            }
        }

        fn validate_attrs(
            attrs: &[Attribute],
            target: AttributeTarget,
            diagnostics: &mut Vec<FrontendDiagnostic>,
        ) {
            validate_registered_attributes(attrs, target, diagnostics);
            for attr in attrs {
                validate_intrinsic_attr(
                    attr,
                    matches!(
                        target,
                        AttributeTarget::Function
                            | AttributeTarget::ImplFunction
                            | AttributeTarget::TraitItem
                    ),
                    target.label(),
                    diagnostics,
                );
            }
        }

        fn inspect_expr(expr: &Expr, diagnostics: &mut Vec<FrontendDiagnostic>) {
            match &expr.kind {
                ExprKind::InterpolatedString { segments, .. } => {
                    for segment in segments {
                        if let InterpolatedStringSegment::Expr { expr } = segment {
                            inspect_expr(expr, diagnostics);
                        }
                    }
                }
                ExprKind::Block {
                    attrs, statements, ..
                } => {
                    validate_attrs(attrs, AttributeTarget::Block, diagnostics);
                    for stmt in statements {
                        inspect_stmt(stmt, diagnostics);
                    }
                }
                ExprKind::Call { callee, args } => {
                    inspect_expr(callee, diagnostics);
                    for arg in args {
                        inspect_expr(arg, diagnostics);
                    }
                }
                ExprKind::PerformCall { call } => inspect_expr(&call.argument, diagnostics),
                ExprKind::Resume { value } => inspect_expr(value, diagnostics),
                ExprKind::InlineAsm(asm) => {
                    for output in &asm.outputs {
                        inspect_expr(&output.target, diagnostics);
                    }
                    for input in &asm.inputs {
                        inspect_expr(&input.expr, diagnostics);
                    }
                }
                ExprKind::LlvmIr(ir) => {
                    for input in &ir.inputs {
                        inspect_expr(input, diagnostics);
                    }
                }
                ExprKind::Lambda { body, .. }
                | ExprKind::Loop { body }
                | ExprKind::Unsafe { body }
                | ExprKind::Defer { body }
                | ExprKind::EffectBlock { body, .. }
                | ExprKind::Async { body, .. } => inspect_expr(body, diagnostics),
                ExprKind::AsCast { expr: inner, .. } => inspect_expr(inner, diagnostics),
                ExprKind::Pipe { left, right, .. } | ExprKind::Binary { left, right, .. } => {
                    inspect_expr(left, diagnostics);
                    inspect_expr(right, diagnostics);
                }
                ExprKind::Unary { expr: inner, .. }
                | ExprKind::Rec { expr: inner }
                | ExprKind::Propagate { expr: inner, .. }
                | ExprKind::Return { value: Some(inner) } => inspect_expr(inner, diagnostics),
                ExprKind::Await { expr: inner }
                | ExprKind::Spawn { expr: inner }
                | ExprKind::Join { expr: inner }
                | ExprKind::Yield { expr: inner } => inspect_expr(inner, diagnostics),
                ExprKind::Break { value } => {
                    if let Some(inner) = value {
                        inspect_expr(inner, diagnostics);
                    }
                }
                ExprKind::Return { value: None } | ExprKind::Continue => {}
                ExprKind::RecordUpdate { target, fields } => {
                    inspect_expr(target, diagnostics);
                    for field in fields {
                        inspect_expr(&field.value, diagnostics);
                    }
                }
                ExprKind::FieldAccess { target, .. }
                | ExprKind::TupleAccess { target, .. }
                | ExprKind::Index { target, .. } => inspect_expr(target, diagnostics),
                ExprKind::IfElse {
                    condition,
                    then_branch,
                    else_branch,
                } => {
                    inspect_expr(condition, diagnostics);
                    inspect_expr(then_branch, diagnostics);
                    if let Some(branch) = else_branch {
                        inspect_expr(branch, diagnostics);
                    }
                }
                ExprKind::Match { target, arms } => {
                    inspect_expr(target, diagnostics);
                    for arm in arms {
                        if let Some(guard) = &arm.guard {
                            inspect_expr(guard, diagnostics);
                        }
                        inspect_expr(&arm.body, diagnostics);
                    }
                }
                ExprKind::While {
                    condition, body, ..
                } => {
                    inspect_expr(condition, diagnostics);
                    inspect_expr(body, diagnostics);
                }
                ExprKind::For { start, end, .. } => {
                    inspect_expr(start, diagnostics);
                    inspect_expr(end, diagnostics);
                }
                ExprKind::Assign { target, value } => {
                    inspect_expr(target, diagnostics);
                    inspect_expr(value, diagnostics);
                }
                ExprKind::Handle { handle } => {
                    inspect_expr(&handle.target, diagnostics);
                    for entry in &handle.handler.entries {
                        match entry {
                            HandlerEntry::Operation { attrs, body, .. } => {
                                validate_attrs(
                                    attrs,
                                    AttributeTarget::HandlerOperation,
                                    diagnostics,
                                );
                                inspect_expr(body, diagnostics);
                            }
                            HandlerEntry::Return { body, .. } => inspect_expr(body, diagnostics),
                        }
                    }
                }
                ExprKind::Literal(_)
                | ExprKind::FixityLiteral(_)
                | ExprKind::Identifier(_)
                | ExprKind::ModulePath(_)
                | ExprKind::TypeSelection { .. }
                | ExprKind::WitnessSelection { .. } => {}
            }
        }

        fn inspect_stmt(stmt: &Stmt, diagnostics: &mut Vec<FrontendDiagnostic>) {
            match &stmt.kind {
                StmtKind::Decl { decl } => inspect_decl(decl, diagnostics),
                StmtKind::Expr { expr } | StmtKind::Defer { expr } => {
                    inspect_expr(expr, diagnostics)
                }
                StmtKind::Expect { condition } | StmtKind::Require { condition } => {
                    inspect_expr(condition, diagnostics)
                }
                StmtKind::Assign { target, value } => {
                    inspect_expr(target, diagnostics);
                    inspect_expr(value, diagnostics);
                }
            }
        }

        fn decl_target(decl: &Decl) -> AttributeTarget {
            match &decl.kind {
                DeclKind::Let { .. } => AttributeTarget::Let,
                DeclKind::Var { .. } => AttributeTarget::Var,
                DeclKind::Const { .. } => AttributeTarget::Const,
                DeclKind::Fn { .. } => AttributeTarget::FunctionSignature,
                DeclKind::Test(_) => AttributeTarget::Test,
                DeclKind::Type { .. } => AttributeTarget::Type,
                DeclKind::Struct(_) => AttributeTarget::Struct,
                DeclKind::Enum(_) => AttributeTarget::Enum,
                DeclKind::Trait(_) => AttributeTarget::Trait,
                DeclKind::Impl(_) => AttributeTarget::Impl,
                DeclKind::Extern { .. } => AttributeTarget::ExternBlock,
                DeclKind::Effect(_) => AttributeTarget::Effect,
                DeclKind::Handler(_) => AttributeTarget::Handler,
                DeclKind::Module(_) => AttributeTarget::ModuleDeclaration,
                DeclKind::Macro(_) => AttributeTarget::Macro,
                DeclKind::ActorSpec(_) => AttributeTarget::ActorSpec,
            }
        }

        fn inspect_decl(decl: &Decl, diagnostics: &mut Vec<FrontendDiagnostic>) {
            validate_attrs(&decl.attrs, decl_target(decl), diagnostics);
            match &decl.kind {
                DeclKind::Extern { functions, .. } => {
                    for func in functions {
                        validate_attrs(&func.attrs, AttributeTarget::ExternFunction, diagnostics);
                        validate_extern_ownership_subjects(func, diagnostics);
                    }
                }
                DeclKind::Handler(handler) => {
                    for entry in &handler.entries {
                        match entry {
                            HandlerEntry::Operation { attrs, body, .. } => {
                                validate_attrs(
                                    attrs,
                                    AttributeTarget::HandlerOperation,
                                    diagnostics,
                                );
                                inspect_expr(body, diagnostics);
                            }
                            HandlerEntry::Return { body, .. } => inspect_expr(body, diagnostics),
                        }
                    }
                }
                DeclKind::Module(module_decl) => {
                    inspect_module_body(&module_decl.body, diagnostics);
                }
                DeclKind::Macro(macro_decl) => {
                    for param in &macro_decl.params {
                        if let Some(default) = &param.default {
                            inspect_expr(default, diagnostics);
                        }
                    }
                    inspect_expr(&macro_decl.body, diagnostics);
                }
                DeclKind::ActorSpec(actor_spec) => {
                    for param in &actor_spec.params {
                        if let Some(default) = &param.default {
                            inspect_expr(default, diagnostics);
                        }
                    }
                    inspect_expr(&actor_spec.body, diagnostics);
                }
                DeclKind::Let { value, .. }
                | DeclKind::Var { value, .. }
                | DeclKind::Const { value, .. } => {
                    inspect_expr(value, diagnostics);
                }
                DeclKind::Effect(effect) => {
                    for op in &effect.operations {
                        validate_attrs(&op.attrs, AttributeTarget::EffectOperation, diagnostics);
                    }
                }
                DeclKind::Trait(trait_decl) => {
                    for item in &trait_decl.items {
                        match &item.kind {
                            ast::TraitItemKind::Function { default_body, .. } => {
                                validate_attrs(
                                    &item.attrs,
                                    AttributeTarget::TraitMethod,
                                    diagnostics,
                                );
                                if let Some(body) = default_body {
                                    inspect_expr(body, diagnostics);
                                }
                            }
                            ast::TraitItemKind::AssociatedConst { default, .. } => {
                                validate_attrs(
                                    &item.attrs,
                                    AttributeTarget::TraitItem,
                                    diagnostics,
                                );
                                if let Some(value) = default {
                                    inspect_expr(value, diagnostics);
                                }
                            }
                            ast::TraitItemKind::AssociatedType { .. } => {
                                validate_attrs(
                                    &item.attrs,
                                    AttributeTarget::TraitItem,
                                    diagnostics,
                                );
                            }
                        }
                    }
                }
                DeclKind::Impl(impl_decl) => {
                    for item in &impl_decl.items {
                        match item {
                            ImplItem::Function(function) => {
                                validate_attrs(
                                    &function.attrs,
                                    AttributeTarget::ImplFunction,
                                    diagnostics,
                                );
                                inspect_expr(&function.body, diagnostics);
                            }
                            ImplItem::Decl(nested) => inspect_decl(nested, diagnostics),
                        }
                    }
                }
                _ => {}
            }
        }

        fn inspect_module_body(body: &ModuleBody, diagnostics: &mut Vec<FrontendDiagnostic>) {
            for effect in &body.effects {
                validate_attrs(&effect.attrs, AttributeTarget::Effect, diagnostics);
                for operation in &effect.operations {
                    validate_attrs(
                        &operation.attrs,
                        AttributeTarget::EffectOperation,
                        diagnostics,
                    );
                }
            }
            for function in &body.functions {
                validate_attrs(&function.attrs, AttributeTarget::Function, diagnostics);
                inspect_expr(&function.body, diagnostics);
            }
            for active in &body.active_patterns {
                validate_attrs(&active.attrs, AttributeTarget::ActivePattern, diagnostics);
                inspect_expr(&active.body, diagnostics);
            }
            for decl in &body.decls {
                inspect_decl(decl, diagnostics);
            }
            for expr in &body.exprs {
                inspect_expr(expr, diagnostics);
            }
        }

        if let Some(header) = &module.header {
            validate_attrs(&header.attrs, AttributeTarget::Module, diagnostics);
        }
        for effect in &module.effects {
            validate_attrs(&effect.attrs, AttributeTarget::Effect, diagnostics);
            for operation in &effect.operations {
                validate_attrs(
                    &operation.attrs,
                    AttributeTarget::EffectOperation,
                    diagnostics,
                );
            }
        }
        for function in &module.functions {
            validate_attrs(&function.attrs, AttributeTarget::Function, diagnostics);
            inspect_expr(&function.body, diagnostics);
        }
        for active in &module.active_patterns {
            validate_attrs(&active.attrs, AttributeTarget::ActivePattern, diagnostics);
            inspect_expr(&active.body, diagnostics);
        }
        for decl in &module.decls {
            inspect_decl(decl, diagnostics);
        }
        for expr in &module.exprs {
            inspect_expr(expr, diagnostics);
        }
    }
}

fn ident(name: &str, span: Span) -> Ident {
    Ident {
        name: name.into(),
        span,
    }
}
fn attribute(name: &str, span: Span) -> Attribute {
    Attribute {
        name: ident(name, span),
        args: Vec::new(),
        span,
    }
}
fn leaf(offset: u32) -> Expr {
    let span = Span::new(offset, offset + 1);
    Expr {
        span,
        kind: ExprKind::Block {
            comptime: false,
            attrs: vec![attribute("unknown_walk_marker", span)],
            statements: Vec::new(),
            defers: Vec::new(),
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
    let before_ast = serde_json::to_value(module).unwrap();
    let sentinel = FrontendDiagnostic::new("既存診断").with_code("sentinel");
    let mut before = vec![sentinel.clone()];
    let mut after = vec![sentinel];
    original::collect_attribute_diagnostics(module, &mut before);
    collect_attribute_diagnostics(module, &mut after);
    assert_eq!(
        format!("{before:?}"),
        format!("{after:?}"),
        "診断全fieldと順序を保持"
    );
    assert_eq!(
        before_ast,
        serde_json::to_value(module).unwrap(),
        "AST読取りのみ"
    );
    assert_eq!(after.remove(0).code.as_deref(), Some("sentinel"));
    after
}

#[test]
fn compound_expression_branches_keep_diagnostic_order_and_excluded_children() {
    let span = Span::new(100, 101);
    let a = leaf(1);
    let b = leaf(2);
    let c = leaf(3);
    let d = leaf(4);
    let mut cases = vec![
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
    let handler = HandlerDecl {
        name: ident("H", span),
        span,
        entries: vec![
            HandlerEntry::Operation {
                attrs: vec![attribute("unknown_walk_marker", Span::new(2, 3))],
                name: ident("op", span),
                params: Vec::new(),
                body: c.clone(),
                span,
            },
            HandlerEntry::Return {
                value_ident: ident("value", span),
                body: d,
                span,
            },
        ],
    };
    cases.push((
        vec![1, 2, 3, 4],
        Expr {
            span,
            kind: ExprKind::Handle {
                handle: HandleExpr {
                    target: Box::new(a),
                    with_keyword: true,
                    handler,
                },
            },
        },
    ));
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
            .all(|d| d.code.as_deref() == Some("language.attribute.unknown")));
    }
}

#[test]
fn declaration_branches_match_original_without_inspecting_metadata() {
    let span = Span::new(100, 101);
    let pattern = Pattern {
        kind: PatternKind::Wildcard,
        span,
    };
    let param = ast::Param {
        external_label: None,
        pattern: pattern.clone(),
        type_annotation: None,
        default: Some(leaf(2)),
        span,
    };
    let handler = HandlerDecl {
        name: ident("H", span),
        span,
        entries: vec![
            HandlerEntry::Operation {
                attrs: vec![attribute("unknown_walk_marker", Span::new(2, 3))],
                name: ident("op", span),
                params: vec![param.clone()],
                body: leaf(3),
                span,
            },
            HandlerEntry::Return {
                value_ident: ident("value", span),
                body: leaf(4),
                span,
            },
        ],
    };
    let kinds = vec![
        (
            vec![1, 2, 3],
            DeclKind::Macro(MacroDecl {
                name: ident("M", span),
                params: vec![param.clone()],
                body: leaf(3),
                span,
            }),
        ),
        (
            vec![1, 2, 3],
            DeclKind::ActorSpec(ActorSpecDecl {
                name: ident("A", span),
                params: vec![param],
                body: leaf(3),
                span,
            }),
        ),
        (vec![1, 2, 3, 4], DeclKind::Handler(handler)),
        (
            vec![1, 2],
            DeclKind::Let {
                comptime: false,
                pattern: pattern.clone(),
                type_annotation: None,
                value: leaf(2),
            },
        ),
        (
            vec![1, 2],
            DeclKind::Module(ast::ModuleDecl {
                path: ast::ModulePath::Root {
                    segments: vec![ident("M", span)],
                },
                body: ModuleBody {
                    effects: Vec::new(),
                    functions: Vec::new(),
                    active_patterns: Vec::new(),
                    decls: Vec::new(),
                    exprs: vec![leaf(2)],
                },
                span,
            }),
        ),
    ];
    for (expected, kind) in kinds {
        let decl = Decl {
            attrs: vec![attribute("unknown_walk_marker", Span::new(1, 2))],
            visibility: Visibility::Private,
            span,
            kind,
        };
        let diagnostics = compare(&module(Vec::new(), vec![decl]));
        assert_eq!(
            diagnostics
                .iter()
                .map(|d| d.primary_span().unwrap().start)
                .collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
fn registered_contract_precedes_intrinsic_and_target_rejection_keeps_span() {
    let span = Span::new(4, 9);
    for target in [
        AttributeTarget::Function,
        AttributeTarget::ImplFunction,
        AttributeTarget::TraitItem,
        AttributeTarget::Block,
        AttributeTarget::ExternFunction,
    ] {
        let attrs = vec![attribute("intrinsic", span)];
        let mut diagnostics = Vec::new();
        validate_attrs(&attrs, target, &mut diagnostics);
        assert!(diagnostics.len() >= 2, "{target:?}: {diagnostics:?}");
        assert!(diagnostics[0]
            .code
            .as_deref()
            .unwrap()
            .starts_with("language.attribute."));
        let last = diagnostics.last().unwrap();
        assert_eq!(
            last.code.as_deref(),
            Some("native.intrinsic.invalid_syntax")
        );
        assert_eq!(last.primary_span(), Some(span));
        assert_eq!(last.recoverability, Recoverability::Recoverable);
        assert!(matches!(last.severity, Some(DiagnosticSeverity::Error)));
        let permitted = matches!(
            target,
            AttributeTarget::Function | AttributeTarget::ImplFunction | AttributeTarget::TraitItem
        );
        assert_eq!(last.message.contains("形式"), permitted);
    }
}

#[test]
fn public_attribute_targets_and_rejections_match_original_collector() {
    for source in [
        "@intrinsic(1) fn sqrt(x: int) = x",
        "@must_ues\nfn value() = 1",
        "@pure\n@pure\nfn value() = 1",
        "extern \"C\" { @ownership(parameter: \"missing\", mode: \"borrowed\") fn f(value: Ptr<int>) -> int; }",
        "trait A { @pure fn f() -> int; }",
        "impl A { @pure fn f() = 1 }",
    ] {
        let parsed=crate::parser::ParserDriver::parse(source);
        let value=parsed.value.expect("属性診断は回復可能でASTを保持");
        compare(&value);
    }
}
