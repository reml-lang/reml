//! Infers async block expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    collect_function_bindings, future_type, infer_expr_with_state, make_typed, Expr, ExprKind,
    InferState, TypedExprDraft, TypedExprKindDraft,
};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Async { body, is_move } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let captures = super::captures::infer(
            body,
            &[],
            state.env,
            &state.stats.local_bindings,
            state.violations,
        );
        let mut nested_local_bindings = state.stats.local_bindings.clone();
        nested_local_bindings.extend(collect_function_bindings(&[], body));
        let previous_local_bindings =
            std::mem::replace(&mut state.stats.local_bindings, nested_local_bindings);
        let previous_async = std::mem::replace(&mut state.context.is_async, true);
        let enclosing_loop = std::mem::take(state.loop_context);
        let body_result = infer_expr_with_state(body, state);
        *state.loop_context = enclosing_loop;
        state.context.is_async = previous_async;
        state.stats.local_bindings = previous_local_bindings;
        let async_ty = future_type(body_result.ty.clone());
        make_typed(
            expr,
            TypedExprKindDraft::Async {
                body: Box::new(body_result.clone()),
                is_move: *is_move,
                captures,
            },
            async_ty,
            body_result.dict_ref_ids,
        )
    }
}
