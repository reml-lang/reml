//! Infers interpolated strings. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    infer_expr_with_state, make_typed, read_borrowed_string, type_is_stringifiable, BuiltinType, Expr, ExprKind,
    InferState, InterpolatedStringSegment, Type, TypecheckViolation, TypedExprDraft,
    TypedExprKindDraft, TypedInterpolatedStringSegmentDraft,
};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::InterpolatedString { segments, .. } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let mut typed_segments = Vec::new();
        let mut dicts = Vec::new();
        for segment in segments {
            match segment {
                InterpolatedStringSegment::Text { value } => {
                    typed_segments.push(TypedInterpolatedStringSegmentDraft::Text(value.clone()));
                }
                InterpolatedStringSegment::Expr { expr: inner } => {
                    let mut result = infer_expr_with_state(inner, state);
                    read_borrowed_string(&mut result, state.solver);
                    let resolved_ty = state.solver.substitution().apply(&result.ty);
                    if !type_is_stringifiable(&resolved_ty) {
                        state.violations.push(
                            TypecheckViolation::string_interpolation_not_stringifiable(
                                inner.span(),
                                &resolved_ty,
                            ),
                        );
                    }
                    dicts.extend(result.dict_ref_ids.clone());
                    typed_segments
                        .push(TypedInterpolatedStringSegmentDraft::Expr(Box::new(result)));
                }
            }
        }
        make_typed(
            expr,
            TypedExprKindDraft::InterpolatedString {
                segments: typed_segments,
            },
            Type::builtin(BuiltinType::Str),
            dicts,
        )
    }
}
