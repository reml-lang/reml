//! Infers join expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    infer_expr_with_state, make_typed, task_type, unify_with_span, Constraint, Expr, ExprKind,
    InferState, Type, TypedExprDraft, TypedExprKindDraft,
};
use reml_api_ids::StdApiId;

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Join { expr: inner } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let inner_result = infer_expr_with_state(inner, state);
        let joined_ty = state.var_gen.fresh_type();
        let expected_task = task_type(joined_ty.clone());
        state.stats.constraints += 1;
        state.metrics.record_constraint("join.task");
        state.constraints.push(Constraint::equal(
            inner_result.ty.clone(),
            expected_task.clone(),
        ));
        state.metrics.record_unify_call();
        let before_unify = state.violations.len();
        unify_with_span(
            state.env,
            state.solver,
            expected_task.clone(),
            inner_result.ty.clone(),
            inner_result.span,
            state.violations,
        );
        for violation in &mut state.violations[before_unify..] {
            violation.message.push_str(
                " `join` には Task が必要です。Future を待つ場合は `await` を使用してください。",
            );
        }
        let joined_ty = state.solver.substitution().apply(&joined_ty);
        let mut result = make_typed(
            expr,
            TypedExprKindDraft::Join {
                expr: Box::new(inner_result.clone()),
            },
            Type::app("Result", vec![joined_ty, Type::app("AsyncError", vec![])]),
            inner_result.dict_ref_ids,
        );
        result.std_api_id = Some(StdApiId::from_canonical_path(
            "std.concurrency.task.join_task",
        ));
        result
    }
}
