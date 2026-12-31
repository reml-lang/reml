//! Infers resume expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    apply_substitution_fully, expand_type_aliases, infer_expr_with_expected, make_typed,
    Constraint, ConstraintSolverError, Expr, ExprKind, InferState, Type, TypecheckViolation,
    TypedExprDraft, TypedExprKindDraft,
};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Resume { value } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let expected = state.context.handler_resume_arg_ty.cloned();
        let value_result = infer_expr_with_expected(value, expected.as_ref(), state);
        if state.context.in_return_handler {
            state
                .violations
                .push(TypecheckViolation::handler_resume_in_return(expr.span()));
        }
        if let Some(resume_arg_ty) = expected {
            state.stats.constraints += 1;
            state.metrics.record_constraint("resume.type");
            let mut without_aliases = |ty: &Type| {
                let ty = apply_substitution_fully(state.solver.substitution(), ty);
                expand_type_aliases(&ty, state.env, state.violations)
            };
            let required = without_aliases(&resume_arg_ty);
            let given = without_aliases(&value_result.ty);
            state
                .constraints
                .push(Constraint::equal(given.clone(), required.clone()));
            if let Err(error) = state.solver.unify(required, given) {
                let expected = state.solver.substitution().apply(&resume_arg_ty);
                let actual = state.solver.substitution().apply(&value_result.ty);
                if matches!(error, ConstraintSolverError::Mismatch(_, _)) {
                    state
                        .violations
                        .push(TypecheckViolation::handler_resume_type_mismatch(
                            expr.span(),
                            expected,
                            actual,
                        ));
                } else {
                    state.violations.push(TypecheckViolation::type_mismatch(
                        expr.span(),
                        expected,
                        actual,
                        None,
                    ));
                }
            }
        }
        let result_ty = state
            .context
            .handler_return_ty
            .cloned()
            .unwrap_or_else(|| state.var_gen.fresh_type());
        make_typed(
            expr,
            TypedExprKindDraft::Resume {
                value: Box::new(value_result.clone()),
            },
            result_ty,
            value_result.dict_ref_ids.clone(),
        )
    }
}
