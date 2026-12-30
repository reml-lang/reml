//! Finds captures and reads their types independently of type variable generation, constraints, solving, and loops.
use super::super::{
    collect_pattern_binding_names, lookup_named_type_decl, BuiltinType, DeclKind, EffectDecl,
    EnumDecl, Expr, ExprKind, FunctionSignature, HandlerDecl, HandlerEntry, HashMap, HashSet,
    Ident, InterpolatedStringSegment, LambdaCaptureDraft, LiteralKind, Param, Pattern, Span, Stmt,
    StmtKind, StructDecl, TraitDecl, Type, TypeDecl, TypeEnv, TypecheckViolation,
};

pub(in crate::typeck::driver) fn infer(
    body: &Expr,
    params: &[Param],
    env: &TypeEnv,
    bindings: &HashSet<String>,
    violations: &mut Vec<TypecheckViolation>,
) -> Vec<LambdaCaptureDraft> {
    let capture_report = if bindings.is_empty() {
        None
    } else {
        Some(detect_lambda_captures(body, params, bindings))
    };
    let mut captures = Vec::new();
    if let Some(report) = capture_report {
        let builtin_list = lookup_named_type_decl(env, "List")
            .is_some_and(|declaration| declaration.span == Span::default());
        // `bindings` covers the whole function, so a name in it can still refer to the module here.
        let from_function = |(name, _): &(String, Span)| !env.resolves_to_module_scope(name);
        for (name, span) in report.captures.into_iter().filter(from_function) {
            let binding = env.lookup(&name);
            let ty = binding
                .map(|binding| binding.scheme.ty.clone())
                .unwrap_or_else(|| Type::builtin(BuiltinType::Unknown));
            captures.push(LambdaCaptureDraft {
                name,
                span,
                ty,
                mutable: false,
                parallel_list_binding: builtin_list
                    && binding.is_some_and(|binding| !binding.mutable),
            });
        }
        for (name, span) in report.mut_captures.into_iter().filter(from_function) {
            violations.push(TypecheckViolation::lambda_capture_mut_unsupported(
                span, &name,
            ));
            let ty = env
                .lookup(&name)
                .map(|binding| binding.scheme.ty.clone())
                .unwrap_or_else(|| Type::builtin(BuiltinType::Unknown));
            captures.push(LambdaCaptureDraft {
                name,
                span,
                ty,
                mutable: true,
                parallel_list_binding: false,
            });
        }
    }
    captures
}

struct LambdaCaptureReport {
    captures: Vec<(String, Span)>,
    mut_captures: Vec<(String, Span)>,
    /// 一部へ代入した外側の変数。
    place_captures: Vec<(String, Span)>,
}

/// `scope` の本体が使う外側の名前。
pub(in crate::typeck::driver) struct OuterUses {
    pub read: Vec<(String, Span)>,
    pub written: Vec<(String, Span)>,
}

pub(in crate::typeck::driver) fn outer_uses(
    body: &Expr,
    bindings: &HashSet<String>,
) -> OuterUses {
    let report = detect_lambda_captures(body, &[], bindings);
    let mut written = report.mut_captures;
    written.extend(report.place_captures);
    OuterUses {
        read: report.captures,
        written,
    }
}

/// 既定式の中で参照する外側の仮引数を集める。
pub(in crate::typeck::driver) fn referenced_parameters(
    body: &Expr,
    names: &HashSet<String>,
) -> HashSet<String> {
    let report = detect_lambda_captures(body, &[], names);
    report
        .captures
        .into_iter()
        .chain(report.mut_captures)
        .map(|(name, _)| name)
        .collect()
}

/// Detects a lambda's captures.
fn detect_lambda_captures(
    body: &Expr,
    params: &[Param],
    function_bindings: &HashSet<String>,
) -> LambdaCaptureReport {
    struct CaptureState<'a> {
        function_bindings: &'a HashSet<String>,
        scopes: Vec<HashSet<String>>,
        captures: HashMap<String, Span>,
        mut_captures: HashMap<String, Span>,
        place_captures: HashMap<String, Span>,
    }

    impl<'a> CaptureState<'a> {
        /// Builds the initial capture state.
        fn new(function_bindings: &'a HashSet<String>, params: &[Param]) -> Self {
            let mut scopes = Vec::new();
            let mut current = HashSet::new();
            for param in params {
                collect_pattern_binding_names(&param.pattern, &mut current);
            }
            scopes.push(current);
            Self {
                function_bindings,
                scopes,
                captures: HashMap::new(),
                mut_captures: HashMap::new(),
                place_captures: HashMap::new(),
            }
        }

        /// Pushes a binding scope.
        fn push_scope(&mut self) {
            self.scopes.push(HashSet::new());
        }

        /// Pops a binding scope.
        fn pop_scope(&mut self) {
            self.scopes.pop();
        }

        /// Checks whether the name is bound locally.
        fn is_local(&self, name: &str) -> bool {
            self.scopes.iter().rev().any(|scope| scope.contains(name))
        }

        /// Registers a binding name.
        fn insert_binding(&mut self, name: String) {
            if let Some(scope) = self.scopes.last_mut() {
                scope.insert(name);
            }
        }

        /// Records the names bound by a pattern.
        fn record_pattern(&mut self, pattern: &Pattern) {
            let mut names = HashSet::new();
            collect_pattern_binding_names(pattern, &mut names);
            for name in names {
                self.insert_binding(name);
            }
        }

        /// Records a capture candidate.
        fn consider_capture(&mut self, ident: &Ident) {
            if self.is_local(ident.name.as_str()) {
                return;
            }
            if !self.function_bindings.contains(ident.name.as_str()) {
                return;
            }
            self.captures
                .entry(ident.name.clone())
                .or_insert(ident.span);
        }

        /// 一部への代入先の、根元の変数を記録する。
        fn consider_place(&mut self, mut place: &Expr) {
            loop {
                match &place.kind {
                    ExprKind::FieldAccess { target, .. }
                    | ExprKind::TupleAccess { target, .. }
                    | ExprKind::Index { target, .. }
                    | ExprKind::Unary { expr: target, .. } => place = target,
                    ExprKind::Identifier(ident) => {
                        if !self.is_local(&ident.name)
                            && self.function_bindings.contains(ident.name.as_str())
                        {
                            self.place_captures
                                .entry(ident.name.clone())
                                .or_insert(ident.span);
                        }
                        return;
                    }
                    _ => return,
                }
            }
        }

        /// Records a mutable capture candidate.
        fn consider_mut_capture(&mut self, ident: &Ident) {
            if self.is_local(ident.name.as_str()) {
                return;
            }
            if !self.function_bindings.contains(ident.name.as_str()) {
                return;
            }
            self.mut_captures
                .entry(ident.name.clone())
                .or_insert(ident.span);
        }
    }

    /// Visits an expression.
    fn walk_expr(expr: &Expr, state: &mut CaptureState<'_>) {
        match &expr.kind {
            ExprKind::Lambda { params, body, .. } => {
                // The outer closure must carry names that an inner closure captures from outside it.
                state.push_scope();
                for param in params {
                    state.record_pattern(&param.pattern);
                }
                walk_expr(body, state);
                state.pop_scope();
            }
            ExprKind::Identifier(ident) => state.consider_capture(ident),
            ExprKind::InterpolatedString { segments, .. } => {
                for segment in segments {
                    if let InterpolatedStringSegment::Expr { expr } = segment {
                        walk_expr(expr, state);
                    }
                }
            }
            ExprKind::AsCast { expr, .. } => walk_expr(expr, state),
            ExprKind::Assign { target, value } => {
                if let ExprKind::Identifier(ident) = &target.kind {
                    state.consider_mut_capture(ident);
                } else {
                    state.consider_place(target);
                    walk_expr(target, state);
                }
                walk_expr(value, state);
            }
            ExprKind::Block { statements, .. } => {
                state.push_scope();
                for stmt in statements {
                    walk_stmt(stmt, state);
                }
                state.pop_scope();
            }
            ExprKind::Call { callee, args } => {
                walk_expr(callee, state);
                for arg in args {
                    match &arg.kind {
                        ExprKind::Assign { target, value }
                            if matches!(target.kind, ExprKind::Identifier(_)) =>
                        {
                            walk_expr(value, state);
                        }
                        _ => walk_expr(arg, state),
                    }
                }
            }
            ExprKind::PerformCall { call } => walk_expr(&call.argument, state),
            ExprKind::Resume { value } => walk_expr(value, state),
            ExprKind::Handle { handle } => {
                walk_expr(&handle.target, state);
                for entry in &handle.handler.entries {
                    state.push_scope();
                    let body = match entry {
                        HandlerEntry::Operation { params, body, .. } => {
                            for param in params {
                                state.record_pattern(&param.pattern);
                            }
                            body
                        }
                        HandlerEntry::Return {
                            value_ident, body, ..
                        } => {
                            state.insert_binding(value_ident.name.clone());
                            body
                        }
                    };
                    walk_expr(body, state);
                    state.pop_scope();
                }
            }
            ExprKind::Asm(asm) => {
                for operand in &asm.operands {
                    walk_expr(&operand.value, state);
                }
            }
            ExprKind::LlvmIr(ir) => {
                for input in &ir.inputs {
                    walk_expr(input, state);
                }
            }
            ExprKind::Pipe { left, right, .. } | ExprKind::Binary { left, right, .. } => {
                walk_expr(left, state);
                walk_expr(right, state);
            }
            ExprKind::Unary { expr: inner, .. }
            | ExprKind::Rec { expr: inner }
            | ExprKind::Propagate { expr: inner, .. }
            | ExprKind::Return { value: Some(inner) } => walk_expr(inner, state),
            ExprKind::Yield { expr: inner }
            | ExprKind::Spawn { expr: inner }
            | ExprKind::Join { expr: inner } => walk_expr(inner, state),
            ExprKind::Break { value: Some(inner) } => walk_expr(inner, state),
            ExprKind::RecordUpdate { target, fields } => {
                walk_expr(target, state);
                for field in fields {
                    walk_expr(&field.value, state);
                }
            }
            ExprKind::FieldAccess { target, .. } | ExprKind::TupleAccess { target, .. } => {
                walk_expr(target, state)
            }
            ExprKind::Index { target, index } => {
                walk_expr(target, state);
                walk_expr(index, state);
            }
            ExprKind::Literal(literal) => match &literal.value {
                LiteralKind::Tuple { elements }
                | LiteralKind::Array { elements }
                | LiteralKind::Buffer { elements }
                | LiteralKind::Set { elements } => {
                    for element in elements {
                        walk_expr(element, state);
                    }
                }
                LiteralKind::Repeat { value, .. } => walk_expr(value, state),
                LiteralKind::Record { fields, .. } => {
                    for field in fields {
                        walk_expr(&field.value, state);
                    }
                }
                _ => {}
            },
            ExprKind::IfElse {
                condition,
                then_branch,
                else_branch,
            } => {
                walk_expr(condition, state);
                walk_expr(then_branch, state);
                if let Some(branch) = else_branch.as_deref() {
                    walk_expr(branch, state);
                }
            }
            ExprKind::Match { target, arms } => {
                walk_expr(target, state);
                for arm in arms {
                    state.push_scope();
                    state.record_pattern(&arm.pattern);
                    if let Some(alias) = &arm.alias {
                        state.insert_binding(alias.name.clone());
                    }
                    if let Some(guard) = &arm.guard {
                        walk_expr(guard, state);
                    }
                    walk_expr(&arm.body, state);
                    state.pop_scope();
                }
            }
            ExprKind::While {
                pattern,
                condition,
                body,
            } => {
                walk_expr(condition, state);
                state.push_scope();
                if let Some(pattern) = pattern {
                    state.record_pattern(pattern);
                }
                walk_expr(body, state);
                state.pop_scope();
            }
            ExprKind::For {
                pattern,
                start,
                end,
            } => {
                walk_expr(start, state);
                // `for` の変数は、ループの後には見えない。
                state.push_scope();
                state.record_pattern(pattern);
                walk_expr(end, state);
                state.pop_scope();
            }
            ExprKind::Loop { body } | ExprKind::Unsafe { body } | ExprKind::Defer { body } => {
                walk_expr(body, state)
            }
            ExprKind::Scope { name, body } => {
                state.push_scope();
                if let Some(name) = name {
                    state.insert_binding(name.name.clone());
                }
                walk_expr(body, state);
                state.pop_scope();
            }
            ExprKind::Race { arms } => {
                for arm in arms {
                    walk_expr(&arm.work, state);
                    state.push_scope();
                    if let Some(pattern) = &arm.pattern {
                        state.record_pattern(pattern);
                    }
                    if let Some(body) = &arm.body {
                        walk_expr(body, state);
                    }
                    state.pop_scope();
                }
            }
            ExprKind::EffectBlock { body, .. } => walk_expr(body, state),
            ExprKind::Break { value: None }
            | ExprKind::Return { value: None }
            | ExprKind::Continue
            | ExprKind::FixityLiteral(_)
            | ExprKind::ModulePath(_)
            | ExprKind::TypeSelection { .. }
            | ExprKind::WitnessSelection { .. } => {}
        }
    }

    /// Visits a statement.
    fn walk_stmt(stmt: &Stmt, state: &mut CaptureState<'_>) {
        match &stmt.kind {
            StmtKind::Decl { decl } => match &decl.kind {
                DeclKind::Let { pattern, value, .. } | DeclKind::Var { pattern, value, .. } => {
                    walk_expr(value, state);
                    state.record_pattern(pattern);
                }
                DeclKind::Const { name, value, .. } => {
                    walk_expr(value, state);
                    state.insert_binding(name.name.clone());
                }
                DeclKind::Fn {
                    signature: FunctionSignature { name, .. },
                }
                | DeclKind::Type {
                    decl: TypeDecl { name, .. },
                }
                | DeclKind::Struct(StructDecl { name, .. })
                | DeclKind::Enum(EnumDecl { name, .. })
                | DeclKind::Trait(TraitDecl { name, .. })
                | DeclKind::Effect(EffectDecl { name, .. })
                | DeclKind::Handler(HandlerDecl { name, .. }) => {
                    state.insert_binding(name.name.clone());
                }
                _ => {}
            },
            StmtKind::Expr { expr } | StmtKind::Defer { expr } => walk_expr(expr, state),
            StmtKind::Expect { condition } | StmtKind::Require { condition } => {
                walk_expr(condition, state)
            }
            StmtKind::Assign { target, value } => {
                if let ExprKind::Identifier(ident) = &target.kind {
                    state.consider_mut_capture(ident);
                } else {
                    state.consider_place(target);
                    walk_expr(target, state);
                }
                walk_expr(value, state);
            }
        }
    }

    let mut state = CaptureState::new(function_bindings, params);
    walk_expr(body, &mut state);
    LambdaCaptureReport {
        captures: in_source_order(state.captures),
        mut_captures: in_source_order(state.mut_captures),
        place_captures: in_source_order(state.place_captures),
    }
}

/// Orders captures by first use, because engines derive the closure layout from this order.
fn in_source_order(captures: HashMap<String, Span>) -> Vec<(String, Span)> {
    let mut captures = captures.into_iter().collect::<Vec<_>>();
    captures.sort_unstable_by(|(left_name, left), (right_name, right)| {
        (left.start, left.end, left_name).cmp(&(right.start, right.end, right_name))
    });
    captures
}
