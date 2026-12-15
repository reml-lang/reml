//! Infers unsafe block expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    infer_expr_with_state, make_typed, Expr, ExprKind, InferState, TypecheckViolation,
    TypedExprDraft, TypedExprKindDraft,
};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Unsafe { body } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        if state.context.is_pure {
            state
                .violations
                .push(TypecheckViolation::unsafe_in_pure_context(
                    expr.span(),
                    state.context.name.map(|name| name.to_string()),
                ));
        }
        let previous = std::mem::replace(&mut state.context.in_unsafe_block, true);
        let body_result = infer_expr_with_state(body, state);
        state.context.in_unsafe_block = previous;
        make_typed(
            expr,
            TypedExprKindDraft::Unsafe {
                body: Box::new(body_result.clone()),
            },
            body_result.ty.clone(),
            body_result.dict_ref_ids,
        )
    }
}
