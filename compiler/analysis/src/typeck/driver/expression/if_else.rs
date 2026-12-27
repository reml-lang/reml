//! Infers if-else expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    check_bool_condition, coerce_numeric_literal, expand_type_aliases, expr_exits_control_flow,
    infer_expr_with_expected, infer_expr_with_state, make_typed, BuiltinType, Constraint,
    ConstraintSolverError, Expr, ExprKind, InferState, Literal, LiteralKind, Type,
    TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::IfElse {
        condition,
        then_branch,
        else_branch,
    } = &expr.kind
    else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        // 空の分岐は、期待する型が `Json` や `Map` でも、空の値ではなく書き忘れとして扱う。
        let expected_of = |branch: &Expr| {
            expected.filter(|_| !super::json_literal::is_empty_braces(branch))
        };
        let condition_result = infer_expr_with_state(condition, state);
        let violation_count_before_then = state.violations.len();
        let mut then_result = if else_branch.is_none() && super::propagate::active(state) {
            super::propagate::statement(then_branch, state, false)
        } else {
            infer_expr_with_expected(then_branch, expected_of(then_branch), state)
        };
        let then_had_violations = state.violations.len() > violation_count_before_then;
        let synthetic_else = Expr::literal(
            Literal {
                value: LiteralKind::Unit,
            },
            expr.span(),
        );
        let else_expr = else_branch.as_deref().unwrap_or(&synthetic_else);
        let violation_count_before_else = state.violations.len();
        let mut else_result = infer_expr_with_expected(else_expr, expected_of(else_expr), state);
        let else_had_violations = state.violations.len() > violation_count_before_else;
        let then_exits = expr_exits_control_flow(then_branch);
        let else_exits = expr_exits_control_flow(else_expr);
        state.stats.constraints += 1;
        let mut conditional_unify_error = None;
        if !(then_exits || else_exits) {
            let then_ty = state.solver.substitution().apply(&then_result.ty);
            let else_ty = state.solver.substitution().apply(&else_result.ty);
            let is_default_numeric =
                |ty: &Type| matches!(ty, Type::Builtin(BuiltinType::Int | BuiltinType::Float));
            if matches!(else_ty, Type::FixedArray { .. })
                || (is_default_numeric(&then_ty) && !is_default_numeric(&else_ty))
            {
                coerce_numeric_literal(&mut then_result, &else_ty);
            } else if matches!(then_ty, Type::FixedArray { .. })
                || (is_default_numeric(&else_ty) && !is_default_numeric(&then_ty))
            {
                coerce_numeric_literal(&mut else_result, &then_ty);
            } else if then_ty != else_ty {
                // 一方が整数リテラルで、もう一方の型が `float` のとき。
                coerce_numeric_literal(&mut then_result, &else_ty);
                coerce_numeric_literal(&mut else_result, &then_ty);
            }
            state.metrics.record_constraint("conditional");
            state.constraints.push(Constraint::equal(
                then_result.ty.clone(),
                else_result.ty.clone(),
            ));
            state.metrics.record_unify_call();
            // Expand type aliases structurally when comparing branches, as for function returns and match arms.
            // Passing unexpanded types to the solver here would reject a `ParseError` alias against
            // its underlying record and cause later branches to receive
            // an `Unknown` type.
            let then_ty = state.solver.substitution().apply(&then_result.ty);
            let else_ty = state.solver.substitution().apply(&else_result.ty);
            let conditional_then = expand_type_aliases(&then_ty, state.env, state.violations);
            let conditional_else = expand_type_aliases(&else_ty, state.env, state.violations);
            if !conditional_then.is_never() && !conditional_else.is_never() {
                conditional_unify_error =
                    state.solver.unify(conditional_then, conditional_else).err();
            }
        }
        if let Some(error) = conditional_unify_error {
            let resolved_then = state.solver.substitution().apply(&then_result.ty);
            let resolved_else = state.solver.substitution().apply(&else_result.ty);
            let unknown_then_without_branch_violation = !then_had_violations
                && matches!(resolved_then, Type::Builtin(BuiltinType::Unknown));
            let unknown_else_without_branch_violation = !else_had_violations
                && matches!(resolved_else, Type::Builtin(BuiltinType::Unknown));
            if unknown_then_without_branch_violation || unknown_else_without_branch_violation {
                check_bool_condition(
                    condition,
                    &condition_result.ty,
                    state.violations,
                    state.context,
                );
                let ty = if unknown_then_without_branch_violation {
                    resolved_else
                } else {
                    resolved_then
                };
                return make_typed(
                    expr,
                    TypedExprKindDraft::IfElse {
                        condition: Box::new(condition_result),
                        then_branch: Box::new(then_result),
                        else_branch: Box::new(else_result),
                    },
                    ty,
                    Vec::new(),
                );
            }
            if let Some((left, right)) = match error {
                ConstraintSolverError::Mismatch(left, right) => Some((left, right)),
                ConstraintSolverError::Occurs(variable, ty) => Some((Type::Var(variable), ty)),
                ConstraintSolverError::NotImplemented(_) => None,
            } {
                state.violations.push(TypecheckViolation::return_conflict(
                    expr.span(),
                    state.context.name.map(|name| name.to_string()),
                    left,
                    right,
                ));
            }
        }
        check_bool_condition(
            condition,
            &condition_result.ty,
            state.violations,
            state.context,
        );
        let then_ty = state.solver.substitution().apply(&then_result.ty);
        let else_ty = state.solver.substitution().apply(&else_result.ty);
        // 別名を付けた型と、その元の型は同じ型として比べる。
        let then_expanded = expand_type_aliases(&then_ty, state.env, state.violations);
        let else_expanded = expand_type_aliases(&else_ty, state.env, state.violations);
        let ty = if then_exits && !else_exits {
            else_ty.clone()
        } else if else_exits && !then_exits {
            then_ty.clone()
        } else if then_expanded.is_never() {
            else_ty.clone()
        } else if else_expanded.is_never() {
            then_ty.clone()
        } else if then_ty == else_ty || then_expanded == else_expanded {
            then_ty
        } else {
            let mut then_shape = then_expanded;
            let mut else_shape = else_expanded;
            then_shape.forget_call_effects();
            else_shape.forget_call_effects();
            if then_shape == else_shape {
                then_shape
            } else {
                Type::builtin(BuiltinType::Unknown)
            }
        };
        make_typed(
            expr,
            TypedExprKindDraft::IfElse {
                condition: Box::new(condition_result),
                then_branch: Box::new(then_result),
                else_branch: Box::new(else_result),
            },
            ty,
            Vec::new(),
        )
    }
}
