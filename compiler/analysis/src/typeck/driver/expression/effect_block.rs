//! Infers effect block expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    infer_expr_with_state, make_typed, Expr, ExprKind, InferState, TypedExprDraft,
    TypedExprKindDraft,
};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::EffectBlock { body } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let body_result = infer_expr_with_state(body, state);
        make_typed(
            expr,
            TypedExprKindDraft::EffectBlock {
                body: Box::new(body_result.clone()),
            },
            body_result.ty.clone(),
            body_result.dict_ref_ids,
        )
    }
}
