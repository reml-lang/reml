//! Infers match expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    accepts_numeric_literal_type, algebraic_place, analyze_match_exhaustiveness, apply_numeric_literal_type,
    bind_pattern_to_env_with_type,
    check_bool_condition, coerce_numeric_literal, constrain_unresolved_target_from_pattern, detect_duplicate_bindings,
    expand_type_aliases, expr_exits_control_flow, StmtKind,
    infer_expr_with_state, lower_typed_pattern, make_typed, pattern_referent, typed,
    typed_match_coverage, validate_pattern_against_type, Expr, ExprKind, InferState, MatchArm,
    Pattern, PatternKind, Scheme, Type, TypeDeclKind, TypeEnv, TypecheckViolation,
    TypecheckViolationKind, TypedExprDraft, TypedExprKindDraft, TypedMatchArmDraft,
};
mod arm_types;
use arm_types::ArmTypes;

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Match { target, arms } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let target_result = infer_expr_with_state(target, state);
        let mut dicts = target_result.dict_ref_ids.clone();
        for arm in arms {
            constrain_unresolved_target_from_pattern(
                &arm.pattern,
                &target_result.ty,
                state.env,
                state.var_gen,
                state.solver,
                state.violations,
            );
        }
        let target_ty = state.solver.substitution().apply(&target_result.ty);
        if matches!(&target_ty, Type::Ref { target, mutable: true }
            if matches!(target.as_ref(), Type::App { constructor, .. }
                if state.env.lookup_type_decl(constructor).is_some_and(|decl| decl.kind == TypeDeclKind::Sum)))
        {
            validate_write_match(target, arms, &target_ty, state);
        }
        // else のない if let だけが末尾にゼロ幅の代替枝を持つ。
        let implicit_else = arms.len() == 2 && arms[1].span.start == arms[1].span.end &&
            matches!(arms[1].pattern.kind, PatternKind::Wildcard);
        if implicit_else {
            super::propagate::warn_lost_error(&arms[0].pattern, target, &target_ty, state);
        }
        let shape = pattern_referent(&target_ty);
        for arm in arms {
            if let PatternKind::Var(name) = &arm.pattern.kind {
                if super::super::lookup_contextual_constructor(state.env, shape, &name.name)
                    .is_some_and(|binding| binding.payload.is_none())
                {
                    state.violations.push(TypecheckViolation::pattern_variant_binding(
                        name.span, &name.name,
                    ));
                }
            }
        }
        let coverage = analyze_match_exhaustiveness(arms, shape, state.env);
        let mut arm_types = ArmTypes::new();
        let mut typed_arms = Vec::new();
        let mut has_excluded_pattern = false;
        for arm in arms {
            let ArmDraft {
                guard: typed_guard_draft,
                body: mut body_result,
                body_had_violations,
                excluded_pattern,
            } = infer_arm(
                arm,
                &target_result.ty,
                expected.filter(|_| !arm.requires_exit),
                &mut dicts,
                state,
                implicit_else,
            );
            has_excluded_pattern |= excluded_pattern;
            if arm.requires_exit {
                check_leaves(&arm.body, &body_result, state);
            } else {
                align_literals(&mut typed_arms, &mut body_result, &mut arm_types, state);
                arm_types.observe(&arm.body, &body_result, body_had_violations, state);
            }
            dicts.extend(body_result.dict_ref_ids.clone());
            typed_arms.push(TypedMatchArmDraft {
                pattern: lower_typed_pattern(&arm.pattern, state.env, Some(&target_ty)),
                guard: typed_guard_draft,
                alias: arm.alias.as_ref().map(|ident| ident.name.clone()),
                body: body_result,
            });
        }
        if !has_excluded_pattern {
            for &index in &coverage.unreachable_arm_indices {
                state
                    .violations
                    .push(TypecheckViolation::pattern_unreachable_arm(
                        arms[index].span,
                    ));
            }
        }
        if !has_excluded_pattern && coverage.should_report_missing && !coverage.coverage_reached {
            state
                .violations
                .push(TypecheckViolation::pattern_exhaustiveness_missing(
                    expr.span(),
                    coverage.missing_variants.clone(),
                    coverage.missing_ranges.clone(),
                ));
        }
        let ty = arm_types.resolve(state.solver);
        make_typed(
            expr,
            TypedExprKindDraft::Match {
                target: Box::new(target_result),
                arms: typed_arms,
                coverage: typed_match_coverage(shape, state.env, arms, &coverage),
            },
            ty,
            dicts,
        )
    }
}

/// `let ... else` の `else` 側は束縛の後に続けられないため、すべての経路が抜ける必要がある。
fn check_leaves(body: &Expr, result: &TypedExprDraft, state: &mut InferState<'_, '_>) {
    let ty = state.solver.substitution().apply(&result.ty);
    if always_leaves(body)
        || expand_type_aliases(&ty, state.env, state.violations).is_never()
    {
        return;
    }
    state
        .violations
        .push(TypecheckViolation::let_else_falls_through(body.span()));
}

fn always_leaves(expr: &Expr) -> bool {
    if expr_exits_control_flow(expr) {
        return true;
    }
    match &expr.kind {
        ExprKind::Continue => true,
        ExprKind::Block { statements, .. } => statements.iter().any(|statement| {
            matches!(&statement.kind, StmtKind::Expr { expr } if always_leaves(expr))
        }),
        ExprKind::IfElse {
            then_branch,
            else_branch: Some(else_branch),
            ..
        } => always_leaves(then_branch) && always_leaves(else_branch),
        ExprKind::Match { arms, .. } => {
            !arms.is_empty() && arms.iter().all(|arm| always_leaves(&arm.body))
        }
        _ => false,
    }
}

fn validate_write_match(
    target: &Expr,
    arms: &[MatchArm],
    ty: &Type,
    state: &mut InferState<'_, '_>,
) {
    if !matches!(&target.kind, ExprKind::Identifier(_))
        || !algebraic_place::writable_sum(ty, state.env)
            .is_some_and(|referent| algebraic_place::can_borrow(referent, state))
    {
        state
            .violations
            .push(TypecheckViolation::record_field_error(
                target.span,
                "type.write_match.place",
                "書き込み借用の照合には、不変かつ共有可能な直和型の借用を束縛した名前が必要です。"
                    .into(),
            ));
    }
    for arm in arms {
        let simple_pattern = match &arm.pattern.kind {
            PatternKind::Wildcard => true,
            PatternKind::Constructor { args, .. } => match args.as_slice() {
                [] => true,
                [record] => match &record.kind {
                    PatternKind::Record { fields, .. } => {
                        let mut seen = std::collections::HashSet::new();
                        fields.iter().all(|field| {
                            seen.insert(&field.key.name)
                                && field.value.as_ref().is_none_or(|pattern| {
                                    matches!(
                                        pattern.kind,
                                        PatternKind::Var(_)
                                            | PatternKind::Wildcard
                                            | PatternKind::Literal(_)
                                    )
                                })
                        })
                    }
                    _ => false,
                },
                _ => false,
            },
            _ => false,
        };
        if !simple_pattern || arm.guard.is_some() || arm.alias.is_some() {
            state.violations.push(TypecheckViolation::record_field_error(
                arm.pattern.span,
                "type.write_match.pattern",
                "書き込み借用の照合には、ガードと別名を伴わないバリアントパターンか `_` を使い、フィールドは一段ずつ分解してください。".into(),
            ));
        }
    }
}

// Collect the guard's dictionary references before the body's, changing only the scope.
pub(super) fn pattern_scope(
    pattern: &Pattern,
    target_type: &Type,
    state: &mut InferState<'_, '_>,
) -> (TypeEnv, bool) {
    let mut arm_env = state.env.enter_scope();
    detect_duplicate_bindings(pattern, state.violations);
    let violation_count_before_pattern = state.violations.len();
    validate_pattern_against_type(
        pattern,
        target_type,
        state.env,
        state.var_gen,
        state.violations,
    );
    let excluded_pattern = state.violations[violation_count_before_pattern..]
        .iter()
        .any(|violation| matches!(violation.kind, TypecheckViolationKind::CfgExcludedName));
    bind_pattern_to_env_with_type(
        pattern,
        target_type,
        &mut arm_env,
        state.var_gen,
        state.violations,
    );
    (arm_env, excluded_pattern)
}

// Collect the guard's dictionary references before the body's, changing only the scope.
/// 整数リテラルの腕を、ほかの腕で決まった数値の型に合わせる。
fn align_literals(
    arms: &mut [TypedMatchArmDraft],
    body: &mut TypedExprDraft,
    arm_types: &mut ArmTypes,
    state: &mut InferState<'_, '_>,
) {
    let Some(current) = arm_types.current(state.solver) else {
        return;
    };
    let current = expand_type_aliases(&current, state.env, state.violations);
    let ty = state.solver.substitution().apply(&body.ty);
    let ty = expand_type_aliases(&ty, state.env, state.violations);
    let numeric = |ty: &Type| matches!(ty, Type::Builtin(builtin) if builtin.is_numeric());
    if current == ty || !numeric(&current) || !numeric(&ty) {
        return;
    }
    coerce_numeric_literal(body, &current);
    let literal = |arm: &TypedMatchArmDraft| {
        arm.body.ty.is_never() || accepts_numeric_literal_type(&arm.body, &ty)
    };
    if body.ty != current && arms.iter().all(literal) {
        for arm in arms.iter_mut().filter(|arm| !arm.body.ty.is_never()) {
            apply_numeric_literal_type(&mut arm.body, &ty);
        }
        arm_types.replace(ty);
    }
}

fn infer_arm(
    arm: &MatchArm,
    target_type: &Type,
    expected: Option<&Type>,
    dicts: &mut Vec<typed::DictRefId>,
    state: &mut InferState<'_, '_>,
    implicit_else: bool,
) -> ArmDraft {
    let arm_target_ty = state.solver.substitution().apply(target_type);
    let (mut arm_env, excluded_pattern) = pattern_scope(&arm.pattern, &arm_target_ty, state);
    if let Some(alias) = &arm.alias {
        arm_env.insert(alias.name.clone(), Scheme::simple(arm_target_ty));
    }
    let typed_guard_draft = if let Some(guard) = &arm.guard {
        let mut arm_state = InferState {
            env: &mut arm_env,
            var_gen: state.var_gen,
            solver: state.solver,
            constraints: state.constraints,
            stats: state.stats,
            metrics: state.metrics,
            violations: state.violations,
            dict_refs: state.dict_refs,
            context: state.context,
            loop_context: state.loop_context,
        };
        let guard_result = infer_expr_with_state(guard, &mut arm_state);
        check_bool_condition(
            guard.span(),
            &guard_result.ty,
            state.violations,
            state.context,
        );
        dicts.extend(guard_result.dict_ref_ids.clone());
        Some(guard_result)
    } else {
        None
    };
    let violation_count_before_body = state.violations.len();
    let mut arm_state = InferState {
        env: &mut arm_env,
        var_gen: state.var_gen,
        solver: state.solver,
        constraints: state.constraints,
        stats: state.stats,
        metrics: state.metrics,
        violations: state.violations,
        dict_refs: state.dict_refs,
        context: state.context,
        loop_context: state.loop_context,
    };
    let body_result = if implicit_else && super::propagate::active(&arm_state) {
        super::propagate::statement(&arm.body, &mut arm_state, false)
    } else {
        super::super::infer_expr_with_expected(&arm.body, expected, &mut arm_state)
    };
    let body_had_violations = state.violations.len() > violation_count_before_body;
    ArmDraft {
        guard: typed_guard_draft,
        body: body_result,
        body_had_violations,
        excluded_pattern,
    }
}
struct ArmDraft {
    guard: Option<TypedExprDraft>,
    body: TypedExprDraft,
    body_had_violations: bool,
    excluded_pattern: bool,
}
