//! Infers yield expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    infer_expr_with_state, make_typed, unify_with_span, BuiltinType, Constraint, ContextKind, Expr,
    ExprKind, InferState, Type, TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Yield { expr: inner } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let inner_result = infer_expr_with_state(inner, state);
        super::super::task_escape::record(
            inner_result.ty.clone(),
            inner.span,
            super::super::task_escape::Route::Effect,
            state,
        );
        if state.context.kind != ContextKind::Function
            || state.context.in_task
            || state.context.handler_return_ty.is_some()
        {
            state
                .violations
                .push(TypecheckViolation::invalid_yield_context(
                    expr.span(),
                    state.context.name.map(|name| name.to_string()),
                ));
        } else if let Some(existing) = state.stats.yield_ty.clone() {
            state.stats.constraints += 1;
            state.metrics.record_constraint("yield.type");
            state
                .constraints
                .push(Constraint::equal(existing.clone(), inner_result.ty.clone()));
            state.metrics.record_unify_call();
            let before_unify = state.violations.len();
            unify_with_span(
                state.env,
                state.solver,
                existing,
                inner_result.ty.clone(),
                inner_result.span,
                state.violations,
            );
            for violation in &mut state.violations[before_unify..] {
                violation.message.push_str(" `yield` ごとに同じ型の値を一つ送出してください。ブロックの場合は最後の値だけが対象です。");
            }
        } else {
            state.stats.yield_ty = Some(inner_result.ty.clone());
        }
        make_typed(
            expr,
            TypedExprKindDraft::Yield {
                expr: Box::new(inner_result.clone()),
            },
            Type::builtin(BuiltinType::Unit),
            inner_result.dict_ref_ids,
        )
    }
}
