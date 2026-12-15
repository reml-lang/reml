//! 型付きコレクションキーと同じ順序で比較する組み込み関数。
use super::super::{
    expand_type_aliases, immutable, infer_expr_with_expected, infer_expr_with_state, make_typed,
    unify_with_span, Expr, InferState, Type, TypecheckViolation, TypedExprDraft,
    TypedExprKindDraft,
};

pub(super) fn infer(expr: &Expr, args: &[Expr], state: &mut InferState<'_, '_>) -> TypedExprDraft {
    let result = Type::app("Ordering", Vec::new());
    let [left, right] = args else {
        state
            .violations
            .push(TypecheckViolation::record_field_error(
                expr.span,
                "type.compare.arity",
                "compare の引数は二つです。".into(),
            ));
        return make_typed(expr, TypedExprKindDraft::Unknown, result, Vec::new());
    };

    let mut left = infer_expr_with_state(left, state);
    let expected = state.solver.substitution().apply(&left.ty);
    let mut right = infer_expr_with_expected(right, Some(&expected), state);
    unify_with_span(
        state.env,
        state.solver,
        expected.clone(),
        right.ty.clone(),
        right.span,
        state.violations,
    );
    let ty = state.solver.substitution().apply(&expected);
    let ty = expand_type_aliases(&ty, state.env, state.violations);
    let proof = immutable::requirement_proof(
        state.env,
        state.context.where_trait_obligations,
        state.solver.substitution(),
    );
    if proof(&immutable::collection_key_identity(), &ty) != Some(true) {
        state
            .violations
            .push(TypecheckViolation::record_field_error(
                expr.span,
                "type.compare.key",
                format!("compare には CollectionKey 型の値が必要です。実際の型は `{ty}` です。"),
            ));
        return make_typed(expr, TypedExprKindDraft::Unknown, result, Vec::new());
    }
    left.ty = ty.clone();
    right.ty = ty;
    let dicts = left
        .dict_ref_ids
        .iter()
        .chain(&right.dict_ref_ids)
        .copied()
        .collect();
    make_typed(
        expr,
        TypedExprKindDraft::Binary {
            operator: "__reml_compare_order".into(),
            left: Box::new(left),
            right: Box::new(right),
        },
        result,
        dicts,
    )
}
