//! Infers perform calls. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    effect_operation_argument_type, effect_operation_scheme_key, effect_owner_operation,
    infer_expr_with_state, make_typed, register_dict_ref, unify_with_span, Constraint, ContextKind,
    Expr, ExprKind, InferState, Type, TypecheckViolation, TypedEffectCallDraft, TypedExprDraft,
    TypedExprKindDraft,
};
use reml_contracts::stdlib_api::STANDARD_IO_EFFECT_OWNER;

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::PerformCall { call } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let argument_result = infer_expr_with_state(&call.argument, state);
        super::super::task_escape::record(
            argument_result.ty.clone(),
            call.argument.span,
            super::super::task_escape::Route::Effect,
            state,
        );
        if let Some(violation) = TypecheckViolation::cfg_excluded_reference(
            call.effect.span,
            &call.effect.name.replace("::", "."),
            state
                .env
                .cfg_excluded_effects(call.effect.span, &call.effect.name),
        ) {
            state.violations.push(violation);
            return make_typed(
                expr,
                TypedExprKindDraft::Unknown,
                state.var_gen.fresh_type(),
                argument_result.dict_ref_ids,
            );
        }
        let (mut effect_owner, effect_operation) = effect_owner_operation(&call.effect.name);
        let standard_io = (effect_owner.as_deref() == Some("Io"))
            .then(|| {
                state.env.lookup(&effect_operation_scheme_key(
                    STANDARD_IO_EFFECT_OWNER,
                    &effect_operation,
                ))
            })
            .flatten();
        let binding = if standard_io.is_some() {
            effect_owner = Some(STANDARD_IO_EFFECT_OWNER.into());
            standard_io
        } else if reml_contracts::stdlib_api::is_time_sleep_effect(&call.effect.name) {
            state.env.lookup("std.time.sleep")
        } else {
            effect_owner.as_deref().and_then(|owner| {
                state
                    .env
                    .lookup(&effect_operation_scheme_key(owner, &effect_operation))
            })
        };
        let declared_operation_ty = binding.map(|entry| entry.scheme.instantiate(state.var_gen));
        let result_ty = if let Some(Type::Arrow {
            parameters, result, ..
        }) = declared_operation_ty
        {
            let expected_argument = effect_operation_argument_type(&parameters);
            state.stats.constraints += 1;
            state.metrics.record_constraint("effect.operation.argument");
            state.constraints.push(Constraint::equal(
                argument_result.ty.clone(),
                expected_argument.clone(),
            ));
            unify_with_span(
                state.env,
                state.solver,
                expected_argument,
                argument_result.ty.clone(),
                call.argument.span(),
                state.violations,
            );
            *result
        } else {
            state.var_gen.fresh_type()
        };
        state.constraints.push(Constraint::has_capability(
            result_ty.clone(),
            call.effect.name.clone(),
        ));
        let dict_ref_id = register_dict_ref(
            state.dict_refs,
            expr.span,
            call.effect.name.clone(),
            &argument_result.ty,
            Vec::new(),
            None,
        );
        if state.context.is_pure && state.context.kind != ContextKind::Function {
            state.violations.push(
                state
                    .context
                    .purity_violation(expr.span(), call.effect.name.clone()),
            );
        }
        make_typed(
            expr,
            TypedExprKindDraft::PerformCall {
                call: TypedEffectCallDraft {
                    effect: call.effect.clone(),
                    owner: effect_owner,
                    operation: effect_operation,
                    handler_identity: None,
                    argument: Box::new(argument_result),
                },
            },
            result_ty,
            vec![dict_ref_id],
        )
    }
}
