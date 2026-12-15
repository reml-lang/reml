//! Infers rec expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    infer_expr_with_state, make_typed, Expr, ExprKind, InferState, TypecheckViolation,
    TypedExprDraft, TypedExprKindDraft,
};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Rec { expr: inner } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let ident = if let ExprKind::Identifier(ident) = &inner.kind {
            if state.env.lookup(ident.name.as_str()).is_none() {
                state
                    .violations
                    .push(TypecheckViolation::rec_unresolved_ident(
                        ident.span,
                        ident.name.as_str(),
                    ));
            }
            Some(ident.clone())
        } else {
            None
        };
        let result = infer_expr_with_state(inner, state);
        let dicts = result.dict_ref_ids.clone();
        let ty = result.ty.clone();
        make_typed(
            expr,
            TypedExprKindDraft::Rec {
                target: Box::new(result),
                ident,
            },
            ty,
            dicts,
        )
    }
}
