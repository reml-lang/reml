//! Infers spawn expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    collect_function_bindings, infer_expr_with_state, make_typed, root_value_expr_span,
    task_type, unify_unannotated_returns, validate_propagate_requirements, Expr, ExprKind,
    InferState, Type, TypedExprDraft, TypedExprKindDraft,
};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Spawn { expr: work } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    let body = infer_work(work, state);
    let ty = task_type(body.ty.clone());
    let dicts = body.dict_ref_ids.clone();
    let captures = super::captures::infer(
        work,
        &[],
        state.env,
        &state.stats.local_bindings,
        state.violations,
    );
    let work_ty = Type::arrow(Vec::new(), body.ty.clone());
    let payload = make_typed(
        work,
        TypedExprKindDraft::TaskBody {
            body: Box::new(body),
            captures,
        },
        work_ty,
        dicts.clone(),
    );
    make_typed(
        expr,
        TypedExprKindDraft::Spawn {
            expr: Box::new(payload),
        },
        ty,
        dicts,
    )
}

/// タスクの中の計算を推論する。`return` と `try` は、外側の関数ではなくタスクの値になる。
fn infer_work(work: &Expr, state: &mut InferState<'_, '_>) -> TypedExprDraft {
    let mut bindings = state.stats.local_bindings.clone();
    bindings.extend(collect_function_bindings(&[], work));
    let outer_bindings = std::mem::replace(&mut state.stats.local_bindings, bindings);
    let outer_requirements = std::mem::take(&mut state.stats.propagate_requirements);
    let outer_returns = std::mem::take(&mut state.stats.unannotated_returns);
    let outer_context = state.context;
    let outer_loops = std::mem::take(state.loop_context);
    state.context = outer_context.lambda(None, root_value_expr_span(work));
    state.context.in_task = true;
    let mut body = infer_expr_with_state(work, state);
    *state.loop_context = outer_loops;
    state.context = outer_context;
    let returns = std::mem::replace(&mut state.stats.unannotated_returns, outer_returns);
    unify_unannotated_returns(&mut body, returns, state);
    let requirements =
        std::mem::replace(&mut state.stats.propagate_requirements, outer_requirements);
    validate_propagate_requirements(
        requirements,
        body.ty.clone(),
        state.env,
        state.var_gen,
        state.solver,
        state.violations,
        Some("spawn".to_string()),
    );
    state.stats.local_bindings = outer_bindings;
    body.ty = state.solver.substitution().apply(&body.ty);
    body
}
