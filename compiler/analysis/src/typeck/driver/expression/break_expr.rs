//! ループ制御の対象とオペランドを検査する。
use super::super::{
    coerce_expected_literal, expand_type_aliases, expr_exits_control_flow, infer_expr_with_state,
    make_typed, task_escape, unify_with_span, BuiltinType, Expr, ExprKind, InferState, LoopContext, Type,
    TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
};
use reml_mir::MirLoopAction;

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let (action, keyword, operand) = match &expr.kind {
        ExprKind::Continue => (MirLoopAction::Continue, "continue", None),
        ExprKind::Break { value } => (MirLoopAction::Break, "break", value.as_deref()),
        _ => unreachable!("式dispatchの担当不一致"),
    };
    let value = match (state.loop_context.targets.last(), action) {
        (None, _) => {
            state.violations.push(TypecheckViolation::loop_control(
                expr.span,
                "language.control_flow.loop_required",
                format!("`{keyword}` は同じ実行境界のループ本体で使用してください"),
            ));
            None
        }
        (Some(LoopContext::Unit), MirLoopAction::Break) => {
            if let Some(operand) = operand {
                state.violations.push(TypecheckViolation::loop_control(
                    operand.span,
                    "language.control_flow.break_operand",
                    "値付きの `break` を使えるのは `loop` の本体です",
                ));
            }
            None
        }
        (Some(LoopContext::Value { result, .. }), MirLoopAction::Break) => infer_break_value(
            state.solver.substitution().apply(result),
            operand,
            expr,
            state,
        ),
        (_, MirLoopAction::Continue) => None,
    };
    let dicts = value
        .as_ref()
        .map_or_else(Vec::new, |value| value.dict_ref_ids.clone());
    make_typed(
        expr,
        TypedExprKindDraft::LoopControl { action, value },
        Type::app("Never", Vec::new()),
        dicts,
    )
}

fn infer_break_value(
    expected: Type,
    operand: Option<&Expr>,
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> Option<Box<TypedExprDraft>> {
    let mut value = operand.map(|operand| infer_expr_with_state(operand, state));
    if let Some(value) = &mut value {
        coerce_expected_literal(value, &expected, state);
    }
    let actual = value.as_ref().map_or_else(
        || Type::builtin(BuiltinType::Unit),
        |value| state.solver.substitution().apply(&value.ty),
    );
    let reachable = state
        .loop_context
        .unreachable_at
        .is_none_or(|depth| depth < state.loop_context.targets.len());
    if reachable
        && !operand.is_some_and(expr_exits_control_flow)
        && !expand_type_aliases(&actual, state.env, state.violations).is_never()
    {
        unify_with_span(
            state.env,
            state.solver,
            expected,
            actual,
            operand.map_or(expr.span, |operand| operand.span),
            state.violations,
        );
        if let Some(LoopContext::Value { has_exit, .. }) = state.loop_context.targets.last_mut() {
            *has_exit = true;
        }
    }
    // 内側のループを抜けるだけの `break` は、`scope` の外へ出ない。
    let leaves = state
        .loop_context
        .scopes
        .last()
        .is_some_and(|depth| state.loop_context.targets.len() <= *depth);
    if let Some(value) = value.as_ref().filter(|_| leaves) {
        task_escape::record(value.ty.clone(), value.span, task_escape::Route::Break, state);
    }
    value.map(Box::new)
}
