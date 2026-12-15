//! Infers return expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    check_quantified_function, coerce_expected_literal, expand_type_aliases,
    infer_expr_with_expected, make_typed, unify_with_span, BuiltinType, Expr, ExprKind, InferState,
    Type, TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Return { value } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    if state.context.in_defer {
        state
            .violations
            .push(TypecheckViolation::defer_control_escape(
                expr.span(),
                "return",
                state.context.name,
            ));
    }
    {
        let (typed_value, dicts, ty) = if let Some(inner) = value {
            let mut result = infer_expr_with_expected(inner, state.context.root_return_ty, state);
            if let Some(expected) = state.context.root_return_ty {
                let expected = state.solver.substitution().apply(expected);
                coerce_expected_literal(&mut result, &expected, state);
                check_quantified_function(&mut result, &expected, state);
                super::comparison::prepare_reference(
                    &mut result,
                    &expected,
                    expr.span.start as usize,
                    0,
                    state,
                );
            }
            let dicts = result.dict_ref_ids.clone();
            let ty = result.ty.clone();
            (Some(Box::new(result)), dicts, ty)
        } else {
            (None, Vec::new(), Type::builtin(BuiltinType::Unit))
        };
        // The body annotation checks the root return. Exits nested in branches must also be checked.
        if state.context.root_expr_span != Some(expr.span()) {
            if let Some(expected) = state.context.root_return_ty {
                let expected = state.solver.substitution().apply(expected);
                let expected = expand_type_aliases(&expected, state.env, state.violations);
                if matches!(expected, Type::Forall { .. }) {
                    unify_with_span(
                        state.env,
                        state.solver,
                        expected,
                        ty.clone(),
                        value.as_ref().map_or(expr.span(), |value| value.span()),
                        state.violations,
                    );
                } else if expected.is_never() {
                    let actual = state.solver.substitution().apply(&ty);
                    let actual = expand_type_aliases(&actual, state.env, state.violations);
                    if !actual.is_never() {
                        state.violations.push(TypecheckViolation::type_mismatch(
                            value.as_ref().map_or(expr.span(), |value| value.span()),
                            expected,
                            actual,
                            None,
                        ));
                    }
                }
            }
        }
        make_typed(
            expr,
            TypedExprKindDraft::Return { value: typed_value },
            ty,
            dicts,
        )
    }
}
