use super::*;
use crate::parser::ast::{
    EffectDecl, HandlerDecl, Ident, InlineAsmInput, InlineAsmOutput, ModuleHeader, ModulePath,
    OperationDecl, Pattern, PatternKind, StringKind, TypeAnnot, TypeKind, Visibility,
};
use crate::span::Span;
mod original {
    use super::*;
    /// Evaluates `@cfg` attributes and reports invalid targets.
    #[allow(dead_code)]
    pub(super) fn collect_cfg_diagnostics(
        module: &Module,
        run_config: &RunConfig,
        diagnostics: &mut Vec<FrontendDiagnostic>,
    ) {
        let registry = CfgTargetRegistry::from_run_config(run_config);
        if registry.is_empty() {
            return;
        }
        if let Some(header) = &module.header {
            evaluate_cfg_attributes(&header.attrs, diagnostics, &registry);
        }
        for active_pattern in &module.active_patterns {
            evaluate_cfg_attributes(&active_pattern.attrs, diagnostics, &registry);
        }
        for decl in &module.decls {
            evaluate_cfg_attributes(&decl.attrs, diagnostics, &registry);
        }
        for effect in &module.effects {
            for op in &effect.operations {
                evaluate_cfg_attributes(&op.attrs, diagnostics, &registry);
            }
        }
        for function in &module.functions {
            evaluate_cfg_attributes(&function.attrs, diagnostics, &registry);
            inspect_cfg_expr(&function.body, diagnostics, &registry);
        }
        for active_pattern in &module.active_patterns {
            inspect_cfg_expr(&active_pattern.body, diagnostics, &registry);
        }
        for expr in &module.exprs {
            inspect_cfg_expr(expr, diagnostics, &registry);
        }
    }

    /// Visits expressions that may contain a `@cfg` target.
    #[allow(dead_code)]
    fn inspect_cfg_expr(
        expr: &Expr,
        diagnostics: &mut Vec<FrontendDiagnostic>,
        registry: &CfgTargetRegistry,
    ) {
        match &expr.kind {
            ExprKind::InterpolatedString { segments, .. } => {
                for segment in segments {
                    if let InterpolatedStringSegment::Expr { expr } = segment {
                        inspect_cfg_expr(expr, diagnostics, registry);
                    }
                }
            }
            ExprKind::Block {
                attrs, statements, ..
            } => {
                evaluate_cfg_attributes(attrs, diagnostics, registry);
                for stmt in statements {
                    inspect_cfg_stmt(stmt, diagnostics, registry);
                }
            }
            ExprKind::Lambda { body, .. }
            | ExprKind::Loop { body }
            | ExprKind::Unsafe { body }
            | ExprKind::Defer { body }
            | ExprKind::EffectBlock { body, .. }
            | ExprKind::Async { body, .. }
            | ExprKind::AsCast { expr: body, .. }
            | ExprKind::Return {
                value: Some(body), ..
            } => inspect_cfg_expr(body, diagnostics, registry),
            ExprKind::Pipe { left, right, .. }
            | ExprKind::Binary { left, right, .. }
            | ExprKind::Assign {
                target: left,
                value: right,
            } => {
                inspect_cfg_expr(left, diagnostics, registry);
                inspect_cfg_expr(right, diagnostics, registry);
            }
            ExprKind::Unary { expr: inner, .. }
            | ExprKind::Rec { expr: inner }
            | ExprKind::Propagate { expr: inner, .. }
            | ExprKind::Await { expr: inner }
            | ExprKind::Spawn { expr: inner }
            | ExprKind::Join { expr: inner }
            | ExprKind::Yield { expr: inner }
            | ExprKind::PerformCall {
                call: EffectCall {
                    argument: inner, ..
                },
            }
            | ExprKind::Resume { value: inner }
            | ExprKind::FieldAccess { target: inner, .. }
            | ExprKind::TupleAccess { target: inner, .. }
            | ExprKind::Index { target: inner, .. } => {
                inspect_cfg_expr(inner, diagnostics, registry);
            }
            ExprKind::RecordUpdate { target, fields } => {
                inspect_cfg_expr(target, diagnostics, registry);
                for field in fields {
                    inspect_cfg_expr(&field.value, diagnostics, registry);
                }
            }
            ExprKind::InlineAsm(asm) => {
                for output in &asm.outputs {
                    inspect_cfg_expr(&output.target, diagnostics, registry);
                }
                for input in &asm.inputs {
                    inspect_cfg_expr(&input.expr, diagnostics, registry);
                }
            }
            ExprKind::LlvmIr(ir) => {
                for input in &ir.inputs {
                    inspect_cfg_expr(input, diagnostics, registry);
                }
            }
            ExprKind::Call { callee, args } => {
                inspect_cfg_expr(callee, diagnostics, registry);
                for arg in args {
                    inspect_cfg_expr(arg, diagnostics, registry);
                }
            }
            ExprKind::IfElse {
                condition,
                then_branch,
                else_branch,
            } => {
                inspect_cfg_expr(condition, diagnostics, registry);
                inspect_cfg_expr(then_branch, diagnostics, registry);
                if let Some(else_branch) = else_branch {
                    inspect_cfg_expr(else_branch, diagnostics, registry);
                }
            }
            ExprKind::Match { target, arms } => {
                inspect_cfg_expr(target, diagnostics, registry);
                for arm in arms {
                    inspect_cfg_expr(&arm.body, diagnostics, registry);
                    if let Some(guard) = &arm.guard {
                        inspect_cfg_expr(guard, diagnostics, registry);
                    }
                }
            }
            ExprKind::While {
                condition, body, ..
            } => {
                inspect_cfg_expr(condition, diagnostics, registry);
                inspect_cfg_expr(body, diagnostics, registry);
            }
            ExprKind::For { start, end, .. } => {
                inspect_cfg_expr(start, diagnostics, registry);
                inspect_cfg_expr(end, diagnostics, registry);
            }
            ExprKind::Handle { handle } => {
                inspect_cfg_expr(&handle.target, diagnostics, registry);
                for entry in &handle.handler.entries {
                    if let HandlerEntry::Operation { attrs, body, .. } = entry {
                        evaluate_cfg_attributes(attrs, diagnostics, registry);
                        inspect_cfg_expr(body, diagnostics, registry);
                    }
                }
            }
            ExprKind::Identifier(_)
            | ExprKind::ModulePath(_)
            | ExprKind::TypeSelection { .. }
            | ExprKind::WitnessSelection { .. }
            | ExprKind::Literal(_)
            | ExprKind::FixityLiteral(_)
            | ExprKind::Break { value: None }
            | ExprKind::Return { value: None }
            | ExprKind::Continue => {}
            ExprKind::Break { value: Some(inner) } => {
                inspect_cfg_expr(inner, diagnostics, registry);
            }
        }
    }

    /// Visits statements that may contain a `@cfg` target.
    #[allow(dead_code)]
    fn inspect_cfg_stmt(
        stmt: &Stmt,
        diagnostics: &mut Vec<FrontendDiagnostic>,
        registry: &CfgTargetRegistry,
    ) {
        match &stmt.kind {
            StmtKind::Decl { decl } => evaluate_cfg_attributes(&decl.attrs, diagnostics, registry),
            StmtKind::Expr { expr } => inspect_cfg_expr(expr, diagnostics, registry),
            StmtKind::Assign { target, value } => {
                inspect_cfg_expr(target, diagnostics, registry);
                inspect_cfg_expr(value, diagnostics, registry);
            }
            StmtKind::Defer { expr } => inspect_cfg_expr(expr, diagnostics, registry),
            StmtKind::Expect { condition } | StmtKind::Require { condition } => {
                inspect_cfg_expr(condition, diagnostics, registry)
            }
        }
    }

    /// Evaluates a `@cfg` attribute and adds any diagnostics.
    #[allow(dead_code)]
    fn evaluate_cfg_attributes(
        attrs: &[Attribute],
        diagnostics: &mut Vec<FrontendDiagnostic>,
        registry: &CfgTargetRegistry,
    ) {
        for attr in attrs {
            if attr.name.name != "cfg" {
                continue;
            }
            for expr in &attr.args {
                if let Some(target_value) = extract_target_literal(expr) {
                    if !registry.is_allowed(&target_value) {
                        diagnostics.push(build_cfg_target_diagnostic(
                            attr,
                            &target_value,
                            registry,
                        ));
                    }
                }
            }
        }
    }

    /// Extracts the string from a `target = "..."` argument.
    #[allow(dead_code)]
    fn extract_target_literal(expr: &Expr) -> Option<String> {
        if let ExprKind::Binary {
            operator,
            left,
            right,
        } = &expr.kind
        {
            if matches!(operator, BinaryOp::Eq) && is_target_ident(left) {
                return literal_string(right);
            }
        } else if let ExprKind::Assign { target, value } = &expr.kind {
            if is_target_ident(target) {
                return literal_string(value);
            }
        }
        None
    }

    /// Checks whether the expression names `target`.
    #[allow(dead_code)]
    fn is_target_ident(expr: &Expr) -> bool {
        matches!(&expr.kind, ExprKind::Identifier(ident) if ident.name == "target")
    }

    /// Extracts a string literal.
    #[allow(dead_code)]
    fn literal_string(expr: &Expr) -> Option<String> {
        match &expr.kind {
            ExprKind::Literal(Literal {
                value: LiteralKind::String { value, .. },
            }) => Some(value.clone()),
            _ => None,
        }
    }

    /// Builds a diagnostic for an invalid `@cfg` target.
    #[allow(dead_code)]
    fn build_cfg_target_diagnostic(
        attr: &Attribute,
        value: &str,
        registry: &CfgTargetRegistry,
    ) -> FrontendDiagnostic {
        let message = format!("未定義ターゲット `{value}` を参照する `@cfg` は評価できません。");
        let mut diagnostic = FrontendDiagnostic::new(message)
            .with_code("language.cfg.unsatisfied_branch")
            .with_severity(DiagnosticSeverity::Error)
            .with_domain(DiagnosticDomain::Parser)
            .with_span(attr.span)
            .with_recoverability(Recoverability::Fatal);
        if let Some(example) = registry.example_label() {
            let note_message = format!(
                "`target = \"{example}\"` などサポート済みのプロファイルを利用してください。"
            );
            diagnostic.add_note(DiagnosticNote::new("cfg.target.example", note_message));
        }
        diagnostic
    }

    /// The targets allowed in `@cfg`.
    #[allow(dead_code)]
    struct CfgTargetRegistry {
        allowed: HashSet<String>,
    }

    #[allow(dead_code)]
    impl CfgTargetRegistry {
        /// Builds the allowed target set from the run configuration.
        fn from_run_config(run_config: &RunConfig) -> Self {
            let mut allowed = HashSet::new();
            if let Some(target_ext) = run_config.extension("target") {
                if let Some(profile_id) = target_ext.get("profile_id").and_then(Value::as_str) {
                    allowed.insert(profile_id.to_string());
                }
                if let Some(detected) = target_ext.get("detected") {
                    if let Some(profile_id) = detected.get("profile_id").and_then(Value::as_str) {
                        allowed.insert(profile_id.to_string());
                    }
                }
                if let Some(extra) = target_ext.get("extra").and_then(Value::as_object) {
                    if let Some(value) = extra.get("target").and_then(Value::as_str) {
                        allowed.insert(value.to_string());
                    }
                }
            }
            allowed.insert("cli".to_string());
            Self { allowed }
        }

        /// Checks whether the target is allowed.
        fn is_allowed(&self, requested: &str) -> bool {
            let normalized = requested.to_ascii_lowercase();
            self.allowed
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(&normalized))
        }

        /// Checks whether the allowed target set is empty.
        fn is_empty(&self) -> bool {
            self.allowed.is_empty()
        }

        /// Returns example targets for a diagnostic.
        fn example_label(&self) -> Option<String> {
            if self.allowed.contains("cli") {
                return Some("cli".to_string());
            }
            self.allowed.iter().next().cloned()
        }
    }

    pub(super) fn allowed_names(config: &RunConfig) -> Vec<String> {
        let registry = CfgTargetRegistry::from_run_config(config);
        let mut names = registry.allowed.into_iter().collect::<Vec<_>>();
        names.sort();
        names
    }
    pub(super) fn extraction(expr: &Expr) -> Option<String> {
        extract_target_literal(expr)
    }
    pub(super) fn allowed(config: &RunConfig, value: &str) -> bool {
        CfgTargetRegistry::from_run_config(config).is_allowed(value)
    }
}
fn ident(name: &str, span: Span) -> Ident {
    Ident {
        name: name.into(),
        span,
    }
}
fn string(value: &str) -> Expr {
    Expr {
        span: Span::new(0, 1),
        kind: ExprKind::Literal(Literal {
            value: LiteralKind::String {
                value: value.into(),
                string_kind: StringKind::Normal,
            },
        }),
    }
}
fn attribute(_name: &str, span: Span) -> Attribute {
    Attribute {
        name: ident("cfg", span),
        args: vec![Expr {
            span,
            kind: ExprKind::Assign {
                target: Box::new(Expr {
                    span,
                    kind: ExprKind::Identifier(ident("target", span)),
                }),
                value: Box::new(string(&format!("unavailable{}", span.start))),
            },
        }],
        span,
    }
}
fn leaf(offset: u32) -> Expr {
    let span = Span::new(offset, offset + 1);
    Expr {
        span,
        kind: ExprKind::Block {
            comptime: false,
            attrs: vec![attribute("marker", span)],
            statements: Vec::new(),
            defers: Vec::new(),
        },
    }
}
fn module(exprs: Vec<Expr>, decls: Vec<crate::parser::ast::Decl>) -> Module {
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
    let sentinel = FrontendDiagnostic::new("先行診断");
    let mut before = vec![sentinel.clone()];
    let mut after = vec![sentinel];
    let config = RunConfig::default();
    original::collect_cfg_diagnostics(module, &config, &mut before);
    collect_cfg_diagnostics(module, &config, &mut after);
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
            vec![1, 3, 2],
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
        vec![1, 2, 3],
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
            .all(|d| d.code.as_deref() == Some("language.cfg.unsatisfied_branch")));
    }
}

#[test]
fn target_extension_matrix_keeps_allowed_set_normalization_and_cli_example() {
    let values = [
        serde_json::Value::Null,
        serde_json::json!(true),
        serde_json::json!("Linux-日本語"),
    ];
    for direct in &values {
        for detected in &values {
            for extra in &values {
                let config=RunConfig::default().insert_extension("target",serde_json::json!({"profile_id":direct,"detected":{"profile_id":detected},"extra":{"target":extra}}));
                let current = CfgTargetRegistry::from_run_config(&config);
                let mut names = current.allowed.iter().cloned().collect::<Vec<_>>();
                names.sort();
                assert_eq!(original::allowed_names(&config), names);
                assert_eq!(current.example_label(), Some("cli".into()));
                assert!(!current.is_empty());
                for value in ["cli", "CLI", "Linux-日本語", "LINUX-日本語", "missing", ""] {
                    assert_eq!(original::allowed(&config, value), current.is_allowed(value));
                }
            }
        }
    }
}
#[test]
fn target_expression_shapes_keep_rejections_and_string_values() {
    let span = Span::new(1, 2);
    for name in ["target", "Target", "other"] {
        for right in [
            string("cli"),
            string(""),
            Expr {
                span,
                kind: ExprKind::Identifier(ident("cli", span)),
            },
        ] {
            let left = Expr {
                span,
                kind: ExprKind::Identifier(ident(name, span)),
            };
            for expression in [
                Expr {
                    span,
                    kind: ExprKind::Assign {
                        target: Box::new(left.clone()),
                        value: Box::new(right.clone()),
                    },
                },
                Expr {
                    span,
                    kind: ExprKind::Binary {
                        operator: BinaryOp::Eq,
                        left: Box::new(left.clone()),
                        right: Box::new(right.clone()),
                    },
                },
                Expr {
                    span,
                    kind: ExprKind::Binary {
                        operator: BinaryOp::Add,
                        left: Box::new(left.clone()),
                        right: Box::new(right.clone()),
                    },
                },
            ] {
                let ast = serde_json::to_value(&expression).unwrap();
                assert_eq!(
                    original::extraction(&expression),
                    extract_target_literal(&expression)
                );
                assert_eq!(ast, serde_json::to_value(expression).unwrap());
            }
        }
    }
}
#[test]
fn module_attribute_and_body_orders_keep_declaration_initializer_exclusion() {
    let span = Span::new(100, 101);
    let mut value = module(
        vec![leaf(9)],
        vec![crate::parser::ast::Decl {
            attrs: vec![attribute("marker", Span::new(2, 3))],
            visibility: Visibility::Private,
            kind: crate::parser::ast::DeclKind::Let {
                comptime: false,
                pattern: Pattern {
                    kind: PatternKind::Wildcard,
                    span,
                },
                type_annotation: None,
                value: leaf(90),
            },
            span,
        }],
    );
    value.header = Some(ModuleHeader {
        path: ModulePath::Root {
            segments: vec![ident("M", span)],
        },
        visibility: Visibility::Private,
        attrs: vec![attribute("marker", Span::new(1, 2))],
        span,
    });
    value.effects = vec![EffectDecl {
        name: ident("E", span),
        attrs: vec![attribute("excluded_effect", Span::new(91, 92))],
        tag: None,
        operations: vec![OperationDecl {
            name: ident("op", span),
            attrs: vec![attribute("marker", Span::new(3, 4))],
            signature: None,
            span,
        }],
        span,
    }];
    let parsed = crate::parser::ParserDriver::parse("fn cfg_source() = 1");
    assert!(!parsed
        .diagnostics
        .iter()
        .any(|d| d.code.as_deref() == Some("language.cfg.unsatisfied_branch")));
    value.functions = parsed.value.expect("公開正常関数を保持").functions;
    assert_eq!(value.functions.len(), 1);
    value.functions[0].attrs = vec![attribute("marker", Span::new(4, 5))];
    value.functions[0].body = leaf(5);
    value.active_patterns = vec![crate::parser::ast::ActivePatternDecl {
        name: ident("Active", span),
        is_partial: false,
        params: vec![crate::parser::ast::Param {
            external_label: None,
            pattern: Pattern {
                kind: PatternKind::Wildcard,
                span,
            },
            type_annotation: None,
            default: Some(leaf(92)),
            span,
        }],
        body: leaf(7),
        span,
        attrs: vec![attribute("marker", Span::new(6, 7))],
        visibility: Visibility::Private,
    }];
    let diagnostics = compare(&value);
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.primary_span().unwrap().start)
            .collect::<Vec<_>>(),
        vec![1, 6, 2, 3, 4, 5, 7, 9]
    );
}

#[test]
fn statement_family_keeps_attributes_and_target_value_order() {
    let span = Span::new(100, 101);
    let decl = crate::parser::ast::Decl {
        attrs: vec![attribute("marker", Span::new(1, 2))],
        visibility: Visibility::Private,
        kind: crate::parser::ast::DeclKind::Let {
            comptime: false,
            pattern: Pattern {
                kind: PatternKind::Wildcard,
                span,
            },
            type_annotation: None,
            value: leaf(90),
        },
        span,
    };
    let cases = vec![
        (
            vec![1],
            StmtKind::Decl {
                decl: Box::new(decl),
            },
        ),
        (
            vec![2],
            StmtKind::Expr {
                expr: Box::new(leaf(2)),
            },
        ),
        (
            vec![3, 4],
            StmtKind::Assign {
                target: Box::new(leaf(3)),
                value: Box::new(leaf(4)),
            },
        ),
        (
            vec![5],
            StmtKind::Defer {
                expr: Box::new(leaf(5)),
            },
        ),
        (
            vec![6],
            StmtKind::Expect {
                condition: Box::new(leaf(6)),
            },
        ),
        (
            vec![7],
            StmtKind::Require {
                condition: Box::new(leaf(7)),
            },
        ),
    ];
    for (expected, kind) in cases {
        let block = Expr {
            span,
            kind: ExprKind::Block {
                comptime: false,
                attrs: Vec::new(),
                statements: vec![Stmt {
                    kind,
                    span,
                    terminated_with_semicolon: false,
                }],
                defers: vec![leaf(91)],
            },
        };
        let diagnostics = compare(&module(vec![block], Vec::new()));
        assert_eq!(
            diagnostics
                .iter()
                .map(|d| d.primary_span().unwrap().start)
                .collect::<Vec<_>>(),
            expected
        );
    }
}
