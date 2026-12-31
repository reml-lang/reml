//! Infers lambda expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    bind_callable_parameter, canonical_type_annotation, coerce_expected_literal,
    expand_type_aliases, untuple_arrow_parameters,
    collect_function_bindings, generator_body, generator_type, infer_expr_with_state, lambda_parameter_type,
    make_typed, root_value_expr_span, type_from_annotation, unify_unannotated_returns, unify_with_span,
    validate_propagate_requirements, Constraint, Expr, ExprKind, InferState, Type, TypedExprDraft,
    TypedExprKindDraft,
};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Lambda {
        params,
        ret_type,
        body,
        arrow,
    } = &expr.kind
    else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let expected = expected
            .map(|ty| state.solver.substitution().apply(ty))
            .map(|ty| expand_type_aliases(&ty, state.env, state.violations));
        let expected_count = match &expected {
            Some(Type::Arrow { parameters, .. }) => Some(parameters.len()),
            _ => None,
        };
        let params = &*untuple_arrow_parameters(params, *arrow, expected_count);
        let captures = super::captures::infer(
            body,
            params,
            state.env,
            &state.stats.local_bindings,
            state.violations,
        );
        super::super::task_escape::captured(&captures, state);
        let mut lambda_env = state.env.enter_scope();
        let mut param_types = Vec::new();
        let mut param_bindings = Vec::new();
        let expected_parameters = match &expected {
            Some(Type::Arrow { parameters, .. }) if parameters.len() == params.len() => {
                parameters.as_slice()
            }
            _ => &[],
        };
        for (index, param) in params.iter().enumerate() {
            let ty = lambda_parameter_type(
                param,
                expected_parameters.get(index),
                state.context.type_generics,
                state.env,
                state.var_gen,
                state.violations,
            );
            param_types.push(ty.clone());
            param_bindings.push(bind_callable_parameter(
                param,
                ty,
                &mut lambda_env,
                state.var_gen,
                state.violations,
            ));
        }
        let mut nested_local_bindings = state.stats.local_bindings.clone();
        nested_local_bindings.extend(collect_function_bindings(params, body));
        let previous_local_bindings =
            std::mem::replace(&mut state.stats.local_bindings, nested_local_bindings);
        let previous_propagate_requirements =
            std::mem::take(&mut state.stats.propagate_requirements);
        let outer_yield_ty = state.stats.yield_ty.take();
        let outer_returns = std::mem::take(&mut state.stats.unannotated_returns);
        let lambda_return_ty = ret_type
            .as_ref()
            .and_then(|annot| type_from_annotation(annot, state.context.type_generics, &lambda_env, state.violations));
        let lambda_context = state
            .context
            .lambda(lambda_return_ty.as_ref(), root_value_expr_span(body));
        let mut body_result = {
            let mut lambda_state = InferState {
                env: &mut lambda_env,
                var_gen: state.var_gen,
                solver: state.solver,
                constraints: state.constraints,
                stats: state.stats,
                metrics: state.metrics,
                violations: state.violations,
                dict_refs: state.dict_refs,
                context: lambda_context,
                loop_context: &mut Default::default(),
            };
            infer_expr_with_state(body, &mut lambda_state)
        };
        let returns = std::mem::replace(&mut state.stats.unannotated_returns, outer_returns);
        if let Some(yield_ty) = std::mem::replace(&mut state.stats.yield_ty, outer_yield_ty) {
            let ty = generator_type(state.solver.substitution().apply(&yield_ty));
            body_result = generator_body(body, body_result, ty, state.solver);
        } else if lambda_return_ty.is_none() {
            unify_unannotated_returns(&mut body_result, returns, state);
        }
        let lambda_propagate_requirements = std::mem::take(&mut state.stats.propagate_requirements);
        validate_propagate_requirements(
            lambda_propagate_requirements,
            lambda_return_ty
                .clone()
                .unwrap_or_else(|| body_result.ty.clone()),
            &lambda_env,
            state.var_gen,
            state.solver,
            state.violations,
            Some(state.context.name.unwrap_or("<lambda>").to_string()),
        );
        state.stats.propagate_requirements = previous_propagate_requirements;
        state.stats.local_bindings = previous_local_bindings;
        let mut result_ty = body_result.ty.clone();
        if let Some(return_ty) = lambda_return_ty {
            coerce_expected_literal(&mut body_result, &return_ty, state);
            state.stats.constraints += 1;
            state.metrics.record_constraint("lambda.return.annotation");
            state
                .constraints
                .push(Constraint::equal(body_result.ty.clone(), return_ty.clone()));
            state.metrics.record_unify_call();
            unify_with_span(
                &lambda_env,
                state.solver,
                return_ty.clone(),
                body_result.ty.clone(),
                body.span(),
                state.violations,
            );
            if state.solver.substitution().apply(&result_ty).is_never() {
                result_ty = return_ty;
            }
        }
        let lambda_ty = Type::arrow(param_types, result_ty);
        let dicts = body_result.dict_ref_ids.clone();
        make_typed(
            expr,
            TypedExprKindDraft::Lambda {
                layout_parameters: Vec::new(),
                params: param_bindings,
                return_annotation: ret_type.as_ref().map(canonical_type_annotation),
                body: Box::new(body_result),
                captures,
            },
            lambda_ty,
            dicts,
        )
    }
}
