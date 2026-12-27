//! Infers handle expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    attach_handler_identity, bind_pattern_to_env, canonical_type_annotation,
    effect_operation_scheme_key, infer_expr_with_state, make_typed, type_from_annotation, typed,
    unify_with_span, BuiltinType, Constraint, Expr, ExprKind, HandlerEntry, InferState,
    ParamBinding, Scheme, Type, TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
    TypedHandlerDeclDraft, TypedHandlerEntryDraft,
};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Handle { handle } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let standard_owner = reml_contracts::stdlib_api::STANDARD_IO_EFFECT_OWNER;
        let owner = (handle.handler.name.name == "Io"
            && state
                .env
                .lookup(&effect_operation_scheme_key(standard_owner, "open"))
                .is_some())
        .then(|| standard_owner.to_owned());
        let mut target_result = infer_expr_with_state(&handle.target, state);
        attach_handler_identity(&mut target_result, &handle.handler);
        let target_ty = target_result.ty.clone();
        let handler_return_ty = state.var_gen.fresh_type();
        let mut dicts = target_result.dict_ref_ids.clone();
        let mut typed_entries = Vec::new();
        for entry in &handle.handler.entries {
            let (typed_entry, entry_dicts) = match entry {
                HandlerEntry::Operation { .. } => {
                    infer_operation(entry, &handle.handler.name.name, &handler_return_ty, state)
                }
                HandlerEntry::Return { .. } => {
                    infer_return(entry, &target_ty, &handler_return_ty, state)
                }
            };
            dicts.extend(entry_dicts);
            typed_entries.push(typed_entry);
        }
        make_typed(
            expr,
            TypedExprKindDraft::Handle {
                target: Box::new(target_result),
                handler: TypedHandlerDeclDraft {
                    name: handle.handler.name.clone(),
                    owner,
                    entries: typed_entries,
                    span: handle.handler.span,
                    effect_meta: None,
                },
            },
            handler_return_ty,
            dicts,
        )
    }
}

// Use the declared operation signature and local scope to constrain payload and resume types.
fn infer_operation(
    entry: &HandlerEntry,
    handler_name: &str,
    handler_return_ty: &Type,
    state: &mut InferState<'_, '_>,
) -> (TypedHandlerEntryDraft, Vec<typed::DictRefId>) {
    let HandlerEntry::Operation {
        name,
        params,
        body,
        span,
        ..
    } = entry
    else {
        unreachable!("operation担当のentry種別不一致")
    };
    let handler_context = state
        .context
        .with_handler_return_ty(Some(handler_return_ty));
    let declared_operation_ty = state
        .env
        .lookup(&effect_operation_scheme_key(handler_name, &name.name))
        .map(|binding| binding.scheme.instantiate(state.var_gen));
    let (declared_payload_types, resume_arg_ty) = match declared_operation_ty {
        Some(Type::Arrow {
            parameters, result, ..
        }) => {
            let payload =
                if parameters.len() == 1 && parameters[0] == Type::builtin(BuiltinType::Unit) {
                    Vec::new()
                } else {
                    parameters
                };
            (payload, *result)
        }
        _ => (Vec::new(), state.var_gen.fresh_type()),
    };
    let expected_parameter_count = declared_payload_types.len() + 1;
    if params.len() != expected_parameter_count {
        state
            .violations
            .push(TypecheckViolation::handler_operation_signature_mismatch(
                *span,
                handler_name,
                &name.name,
                expected_parameter_count,
                params.len(),
            ));
    }
    let mut handler_env = state.env.enter_scope();
    let mut param_bindings = Vec::new();
    let entry_context = handler_context
        .with_handler_resume_arg_ty(Some(&resume_arg_ty))
        .with_in_return_handler(false);
    for (index, param) in params.iter().enumerate() {
        let declared_ty = if index < declared_payload_types.len() {
            declared_payload_types.get(index).cloned()
        } else if index == declared_payload_types.len() {
            Some(Type::arrow(
                vec![resume_arg_ty.clone()],
                handler_return_ty.clone(),
            ))
        } else {
            None
        };
        let annotated_ty = param
            .type_annotation
            .as_ref()
            .and_then(|annot| type_from_annotation(annot, state.context.type_generics, state.env, state.violations));
        let ty = annotated_ty
            .clone()
            .or_else(|| declared_ty.clone())
            .unwrap_or_else(|| state.var_gen.fresh_type());
        if let (Some(declared), Some(annotated)) = (declared_ty, annotated_ty) {
            state.stats.constraints += 1;
            state
                .metrics
                .record_constraint("handler.operation.parameter");
            state
                .constraints
                .push(Constraint::equal(declared.clone(), annotated.clone()));
            unify_with_span(
                state.env,
                state.solver,
                declared,
                annotated,
                param.span,
                state.violations,
            );
        }
        let scheme = Scheme::simple(ty.clone());
        bind_pattern_to_env(
            &param.pattern,
            &scheme,
            &mut handler_env,
            state.var_gen,
            false,
        );
        param_bindings.push(ParamBinding {
            display: param.pattern.render(),
            pattern: None,
            span: param.span,
            ty,
            annotation: param
                .type_annotation
                .as_ref()
                .map(canonical_type_annotation),
        });
    }
    let mut handler_state = InferState {
        env: &mut handler_env,
        var_gen: state.var_gen,
        solver: state.solver,
        constraints: state.constraints,
        stats: state.stats,
        metrics: state.metrics,
        violations: state.violations,
        dict_refs: state.dict_refs,
        context: entry_context,
        loop_context: &mut Default::default(),
    };
    let body_result = infer_expr_with_state(body, &mut handler_state);
    state.stats.constraints += 1;
    state.metrics.record_constraint("handle.operation");
    state.constraints.push(Constraint::equal(
        body_result.ty.clone(),
        handler_return_ty.clone(),
    ));
    unify_with_span(
        state.env,
        state.solver,
        handler_return_ty.clone(),
        body_result.ty.clone(),
        *span,
        state.violations,
    );
    let dicts = body_result.dict_ref_ids.clone();
    let typed_entry = TypedHandlerEntryDraft::Operation {
        name: name.clone(),
        params: param_bindings,
        body: body_result,
        span: *span,
    };
    (typed_entry, dicts)
}
// Keep the return binding and the context that prohibits resume separate from the operation context.
fn infer_return(
    entry: &HandlerEntry,
    target_ty: &Type,
    handler_return_ty: &Type,
    state: &mut InferState<'_, '_>,
) -> (TypedHandlerEntryDraft, Vec<typed::DictRefId>) {
    let HandlerEntry::Return {
        value_ident,
        body,
        span,
    } = entry
    else {
        unreachable!("return担当のentry種別不一致")
    };
    let handler_context = state
        .context
        .with_handler_return_ty(Some(handler_return_ty));
    let mut handler_env = state.env.enter_scope();
    handler_env.insert(value_ident.name.clone(), Scheme::simple(target_ty.clone()));
    handler_env.record_editor_binding(value_ident, value_ident.span, false);
    let return_context = handler_context
        .with_handler_resume_arg_ty(None)
        .with_in_return_handler(true);
    let mut handler_state = InferState {
        env: &mut handler_env,
        var_gen: state.var_gen,
        solver: state.solver,
        constraints: state.constraints,
        stats: state.stats,
        metrics: state.metrics,
        violations: state.violations,
        dict_refs: state.dict_refs,
        context: return_context,
        loop_context: &mut Default::default(),
    };
    let body_result = infer_expr_with_state(body, &mut handler_state);
    state.stats.constraints += 1;
    state.metrics.record_constraint("handle.return");
    state.constraints.push(Constraint::equal(
        body_result.ty.clone(),
        handler_return_ty.clone(),
    ));
    unify_with_span(
        state.env,
        state.solver,
        handler_return_ty.clone(),
        body_result.ty.clone(),
        *span,
        state.violations,
    );
    let dicts = body_result.dict_ref_ids.clone();
    let typed_entry = TypedHandlerEntryDraft::Return {
        value_ident: value_ident.clone(),
        body: body_result,
        span: *span,
    };
    (typed_entry, dicts)
}
