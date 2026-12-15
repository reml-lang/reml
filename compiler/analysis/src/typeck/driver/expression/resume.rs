//! Infers resume expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    infer_expr_with_state, make_typed, Constraint, ConstraintSolverError, Expr, ExprKind,
    InferState, TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Resume { value } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let value_result = infer_expr_with_state(value, state);
        if state.context.in_return_handler {
            state
                .violations
                .push(TypecheckViolation::handler_resume_in_return(expr.span()));
        }
        if let Some(resume_arg_ty) = state.context.handler_resume_arg_ty.cloned() {
            state.stats.constraints += 1;
            state.metrics.record_constraint("resume.type");
            state.constraints.push(Constraint::equal(
                value_result.ty.clone(),
                resume_arg_ty.clone(),
            ));
            if let Err(error) = state
                .solver
                .unify(resume_arg_ty.clone(), value_result.ty.clone())
            {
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
