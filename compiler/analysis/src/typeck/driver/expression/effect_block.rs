//! Infers effect block expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    infer_expr_with_state, make_typed, normalize_effect_tag_name, Expr, ExprKind, InferState,
    TypedExprDraft, TypedExprKindDraft,
};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::EffectBlock { tags, body } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let body_result = infer_expr_with_state(body, state);
        let mut bound: Vec<String> = tags
            .iter()
            .map(|tag| normalize_effect_tag_name(&tag.name))
            .collect();
        reml_analysis_model::effect_row::canonicalize_effect_row(&mut bound);
        make_typed(
            expr,
            TypedExprKindDraft::EffectBlock {
                body: Box::new(body_result.clone()),
                bound,
            },
            body_result.ty.clone(),
            body_result.dict_ref_ids,
        )
    }
}
