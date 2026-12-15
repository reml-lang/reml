//! while の条件と本体を検査し、while let の束縛を一致時の本体に限定する。
use super::super::{
    check_bool_condition, constrain_unresolved_target_from_pattern, infer_expr_with_state,
    lower_typed_pattern, make_typed, BuiltinType, Expr, ExprKind, InferState, LoopContext, Type,
    TypedExprDraft, TypedExprKindDraft,
};
use super::match_expr;

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::While {
        pattern,
        condition,
        body,
    } = &expr.kind
    else {
        unreachable!("式dispatchの担当不一致")
    };
    let condition_result = infer_expr_with_state(condition, state);
    let (pattern, body_result) = if let Some(pattern) = pattern {
        constrain_unresolved_target_from_pattern(
            pattern,
            &condition_result.ty,
            state.env,
            state.var_gen,
            state.solver,
            state.violations,
        );
        let target_type = state.solver.substitution().apply(&condition_result.ty);
        super::propagate::warn_lost_error(pattern, condition, &target_type, state);
        let (mut body_env, _) = match_expr::pattern_scope(pattern, &target_type, state);
        let mut body_state = InferState {
            env: &mut body_env,
            var_gen: state.var_gen,
            solver: state.solver,
            constraints: state.constraints,
            stats: state.stats,
            metrics: state.metrics,
            violations: state.violations,
            dict_refs: state.dict_refs,
            context: state.context,
            loop_context: state.loop_context,
        };
        let result = infer_body(body, &mut body_state);
        let target_type = body_state.solver.substitution().apply(&target_type);
        (
            Some(lower_typed_pattern(
                pattern,
                body_state.env,
                Some(&target_type),
            )),
            result,
        )
    } else {
        check_bool_condition(
            condition.span(),
            &condition_result.ty,
            state.violations,
            state.context,
        );
        (None, infer_body(body, state))
    };
    let mut dicts = condition_result.dict_ref_ids.clone();
    dicts.extend(body_result.dict_ref_ids.iter().copied());
    make_typed(
        expr,
        TypedExprKindDraft::While {
            pattern,
            condition: Box::new(condition_result),
            body: Box::new(body_result),
        },
        Type::builtin(BuiltinType::Unit),
        dicts,
    )
}

fn infer_body(body: &Expr, state: &mut InferState<'_, '_>) -> TypedExprDraft {
    state.loop_context.targets.push(LoopContext::Unit);
    let result = super::propagate::statement(body, state, false);
    state.loop_context.targets.pop();
    result
}
