//! 無条件ループの結果を、同じループを抜ける break から推論する。
use super::super::{
    make_typed, Expr, ExprKind, InferState, LoopContext, Type, TypedExprDraft, TypedExprKindDraft,
};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Loop { body } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    state.loop_context.targets.push(LoopContext::Value {
        result: state.var_gen.fresh_type(),
        has_exit: false,
    });
    let body = super::propagate::statement(body, state, false);
    let Some(LoopContext::Value { result, has_exit }) = state.loop_context.targets.pop() else {
        unreachable!("無条件ループの型検査には結果型が必要です");
    };
    let ty = if has_exit {
        state.solver.substitution().apply(&result)
    } else {
        Type::app("Never", Vec::new())
    };
    let dicts = body.dict_ref_ids.clone();
    make_typed(
        expr,
        TypedExprKindDraft::Loop {
            body: Box::new(body),
        },
        ty,
        dicts,
    )
}
