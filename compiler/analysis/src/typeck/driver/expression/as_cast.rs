//! Infers cast expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    cast_conversion_supported, cast_source_type_supported, cast_target_canonical_type,
    cast_target_from_annotation, infer_expr_with_state, make_typed, BuiltinType, Expr, ExprKind,
    InferState, Type, TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::AsCast {
        expr: inner,
        target,
    } = &expr.kind
    else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let result = infer_expr_with_state(inner, state);
        let source_ty = state.solver.substitution().apply(&result.ty);
        let Some(cast_target) = cast_target_from_annotation(
            target,
            state.context.type_generics,
            state.env,
            state.violations,
        ) else {
            return make_typed(
                expr,
                TypedExprKindDraft::Unknown,
                Type::builtin(BuiltinType::Unknown),
                result.dict_ref_ids.clone(),
            );
        };
        if !cast_source_type_supported(&source_ty)
            || !cast_conversion_supported(&source_ty, &cast_target)
        {
            state
                .violations
                .push(TypecheckViolation::cast_unsupported_conversion(
                    expr.span,
                    &source_ty,
                    &cast_target,
                ));
            return make_typed(
                expr,
                TypedExprKindDraft::Unknown,
                Type::builtin(BuiltinType::Unknown),
                result.dict_ref_ids.clone(),
            );
        }
        let ty = cast_target_canonical_type(&cast_target);
        make_typed(
            expr,
            TypedExprKindDraft::AsCast {
                expr: Box::new(result.clone()),
                target: cast_target,
            },
            ty,
            result.dict_ref_ids.clone(),
        )
    }
}
