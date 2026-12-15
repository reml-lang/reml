//! Infers indexing expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    expand_type_aliases, infer_expr_with_state, make_typed, unify_with_span, BuiltinType,
    Constraint, Expr, ExprKind, InferState, Type, TypedExprDraft, TypedExprKindDraft,
};
use reml_contracts::stdlib::v3::{BUFFER_GET, READ_VIEW_GET};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    infer_with_receiver(expr, None, state)
}

pub(super) fn infer_with_receiver(
    expr: &Expr,
    receiver: Option<TypedExprDraft>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Index { target, index } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let target_result = receiver.unwrap_or_else(|| infer_expr_with_state(target, state));
        let operation = if super::assign::storage_receiver(&target_result, "Buffer", state) {
            Some(BUFFER_GET)
        } else if super::assign::storage_receiver(&target_result, "ReadView", state) {
            Some(READ_VIEW_GET)
        } else {
            None
        };
        if let Some(operation) = operation {
            return super::call::infer_storage_call(
                operation,
                expr.span,
                vec![(**target).clone(), (**index).clone()],
                target_result,
                state,
            );
        }
        let index_result = infer_expr_with_state(index, state);
        let element_ty = state.var_gen.fresh_type();
        let target_ty = state.solver.substitution().apply(&target_result.ty);
        let array_ty = match expand_type_aliases(&target_ty, state.env, state.violations) {
            Type::FixedArray { length, .. } => Type::fixed_array(element_ty.clone(), length),
            Type::Slice { .. } => Type::slice(element_ty.clone()),
            Type::Ref { target, mutable } => match *target {
                Type::FixedArray { length, .. } => {
                    Type::reference(Type::fixed_array(element_ty.clone(), length), mutable)
                }
                Type::Slice { .. } => Type::reference(Type::slice(element_ty.clone()), mutable),
                _ => Type::app("List", vec![element_ty.clone()]),
            },
            _ => Type::app("List", vec![element_ty.clone()]),
        };
        state.stats.constraints += 1;
        state.metrics.record_constraint("index.target");
        state.constraints.push(Constraint::equal(
            target_result.ty.clone(),
            array_ty.clone(),
        ));
        state.metrics.record_unify_call();
        unify_with_span(
            state.env,
            state.solver,
            array_ty.clone(),
            target_result.ty.clone(),
            target_result.span,
            state.violations,
        );
        let int_ty = Type::builtin(BuiltinType::Int);
        state.stats.constraints += 1;
        state.metrics.record_constraint("index.type");
        state
            .constraints
            .push(Constraint::equal(index_result.ty.clone(), int_ty.clone()));
        state.metrics.record_unify_call();
        unify_with_span(
            state.env,
            state.solver,
            int_ty,
            index_result.ty.clone(),
            index_result.span,
            state.violations,
        );
        let mut dicts = target_result.dict_ref_ids.clone();
        dicts.extend(index_result.dict_ref_ids.clone());
        make_typed(
            expr,
            TypedExprKindDraft::Index {
                target: Box::new(target_result),
                index: Box::new(index_result),
            },
            state.solver.substitution().apply(&element_ty),
            dicts,
        )
    }
}
