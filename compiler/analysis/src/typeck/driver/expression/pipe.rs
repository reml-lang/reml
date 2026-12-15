//! Infers pipe expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{Expr, ExprKind, InferState, TypedExprDraft};
use super::{call, propagate};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Pipe {
        left,
        right,
        backward_operator,
    } = &expr.kind
    else {
        unreachable!("式dispatchの担当不一致")
    };
    let (incoming, stage) = if backward_operator.is_some() {
        (None, expr)
    } else {
        (Some(left.as_ref()), right.as_ref())
    };
    let (target, backward) = match &stage.kind {
        ExprKind::Pipe {
            left,
            right,
            backward_operator: Some(operator),
        } => (left.as_ref(), Some((right.as_ref(), *operator))),
        _ => (stage, None),
    };
    let (target, propagates) = match &target.kind {
        ExprKind::Propagate { expr: target, .. } if matches!(target.kind, ExprKind::Call { .. }) => {
            (target.as_ref(), true)
        }
        _ => (target, false),
    };
    let (callee, args) = match &target.kind {
        ExprKind::Call { callee, args } => (callee.as_ref(), args.as_slice()),
        _ => (target, &[][..]),
    };
    let args = incoming.into_iter().chain(args).cloned().collect();
    let span = if propagates { target.span } else { expr.span };
    let result = call::infer_with_pipe(
        &Expr::call(callee.clone(), args, span),
        incoming.is_some(),
        backward,
        state,
    );
    if propagates {
        propagate::infer_operand(expr, result, state)
    } else {
        result
    }
}
