//! Infers spawn expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    future_type, infer_expr_with_state, make_typed, task_type, unify_with_span, Constraint, Expr,
    ExprKind, InferState, TypedExprDraft, TypedExprKindDraft,
};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Spawn { expr: inner } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let inner_result = infer_expr_with_state(inner, state);
        let spawned_ty = state.var_gen.fresh_type();
        let expected_future = future_type(spawned_ty.clone());
        state.stats.constraints += 1;
        state.metrics.record_constraint("spawn.future");
        state.constraints.push(Constraint::equal(
            inner_result.ty.clone(),
            expected_future.clone(),
        ));
        state.metrics.record_unify_call();
        let before_unify = state.violations.len();
        unify_with_span(
            state.env,
            state.solver,
            expected_future.clone(),
            inner_result.ty.clone(),
            inner_result.span,
            state.violations,
        );
        for violation in &mut state.violations[before_unify..] {
            violation.message.push_str(" `spawn` には Future が必要です。ブロック全体を遅らせるなら `spawn async { … }` を検討してください。");
        }
        make_typed(
            expr,
            TypedExprKindDraft::Spawn {
                expr: Box::new(inner_result.clone()),
            },
            task_type(state.solver.substitution().apply(&spawned_ty)),
            inner_result.dict_ref_ids,
        )
    }
}
