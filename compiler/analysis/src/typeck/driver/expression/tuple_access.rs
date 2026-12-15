//! Infers tuple access expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    infer_expr_with_state, make_typed, unify_with_span, Constraint, Expr, ExprKind, InferState,
    Type, TypedExprDraft, TypedExprKindDraft,
};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::TupleAccess { target, index } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let target_result = infer_expr_with_state(target, state);
        let resolved_target_ty = state.solver.substitution().apply(&target_result.ty);
        let (tuple_ty, elem_ty) = match resolved_target_ty {
            Type::App {
                ref constructor,
                ref arguments,
            } if constructor.as_ref() == "Tuple" && (*index as usize) < arguments.len() => {
                let tuple_ty = Type::app("Tuple", arguments.clone());
                let elem_ty = arguments
                    .get(*index as usize)
                    .cloned()
                    .unwrap_or_else(|| state.var_gen.fresh_type());
                (tuple_ty, elem_ty)
            }
            _ => {
                let mut elements = Vec::new();
                for _ in 0..=*index {
                    elements.push(state.var_gen.fresh_type());
                }
                let tuple_ty = Type::app("Tuple", elements.clone());
                let elem_ty = elements
                    .get(*index as usize)
                    .cloned()
                    .unwrap_or_else(|| state.var_gen.fresh_type());
                (tuple_ty, elem_ty)
            }
        };
        state.stats.constraints += 1;
        state.metrics.record_constraint("tuple.access");
        state.constraints.push(Constraint::equal(
            target_result.ty.clone(),
            tuple_ty.clone(),
        ));
        state.metrics.record_unify_call();
        unify_with_span(
            state.env,
            state.solver,
            tuple_ty.clone(),
            target_result.ty.clone(),
            target_result.span,
            state.violations,
        );
        make_typed(
            expr,
            TypedExprKindDraft::TupleAccess {
                target: Box::new(target_result),
                index: *index,
            },
            state.solver.substitution().apply(&elem_ty),
            Vec::new(),
        )
    }
}
