//! Infers return expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    check_quantified_function, coerce_expected_literal, expand_type_aliases,
    infer_expr_with_expected, make_typed, task_escape, unify_with_span, BuiltinType, Expr, ExprKind, InferState,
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
    if state.context.handler_return_ty.is_some() {
        // 節の値は末尾の式で決まる。関数の戻り値の型で検査した値を節の値にはできない。
        state
            .violations
            .push(TypecheckViolation::handler_return_in_clause(
                expr.span(),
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
            task_escape::leaving(&ty, inner.span, task_escape::Route::Return, state);
            (Some(Box::new(result)), dicts, ty)
        } else {
            (None, Vec::new(), Type::builtin(BuiltinType::Unit))
        };
        // 分岐やブロックの途中にある `return` は、周りの式の型検査では調べられない。
        // ここで関数の戻り値の型と照合する。
        let mut ty = ty;
        if let Some(expected) = state.context.root_return_ty {
            let span = value.as_ref().map_or(expr.span(), |value| value.span());
            let expected = state.solver.substitution().apply(expected);
            let expected = expand_type_aliases(&expected, state.env, state.violations);
            let actual = state.solver.substitution().apply(&ty);
            let actual = expand_type_aliases(&actual, state.env, state.violations);
            let reported = state.violations.len();
            if expected.is_never() {
                if !actual.is_never() {
                    state.violations.push(TypecheckViolation::type_mismatch(
                        span,
                        expected.clone(),
                        actual,
                        None,
                    ));
                }
            } else if !actual.is_never() && !matches!(actual, Type::Builtin(BuiltinType::Unknown)) {
                unify_with_span(
                    state.env,
                    state.solver,
                    expected.clone(),
                    ty.clone(),
                    span,
                    state.violations,
                );
            }
            if state.violations.len() > reported {
                // 同じ誤りを関数の本体の検査で繰り返し報告しない。
                ty = expected;
            }
        } else {
            let span = value.as_ref().map_or(expr.span(), |value| value.span());
            state.stats.unannotated_returns.push((ty.clone(), span));
        }
        make_typed(
            expr,
            TypedExprKindDraft::Return { value: typed_value },
            ty,
            dicts,
        )
    }
}
