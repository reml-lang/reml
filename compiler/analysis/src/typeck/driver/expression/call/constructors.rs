//! Resolves constructors, checks arity, and checks newtype calls early.
use super::super::super::{
    constructor_expected_arity, constructor_type_from_binding, core_constructors,
    infer_expr_with_state, is_value_member, lookup_qualified_type_constructor, make_typed,
    module_path_last_segment, render_qualified_access, unify_with_span, warn_deprecated_alias,
    Constraint, Expr, ExprKind, InferState, SurfaceRole, Type, TypeDeclKind, TypecheckViolation,
    TypedExprDraft,
};
use std::ops::ControlFlow;
pub(super) fn check(
    expr: &Expr,
    callee: &Expr,
    expanded_args: &mut [Expr],
    state: &mut InferState<'_, '_>,
) -> ControlFlow<TypedExprDraft, Option<(String, Type)>> {
    if is_value_member(callee, state.env) {
        return ControlFlow::Continue(None);
    }
    let ctor_expr = callee;
    let mut ctor_name = render_qualified_access(ctor_expr);
    if ctor_name.as_deref().is_some_and(|name| {
        state.env.is_package_type_symbol(name)
            || name
                .rsplit_once('.')
                .is_some_and(|(owner, _)| state.env.is_package_type_symbol(owner))
    }) {
        return ControlFlow::Continue(None);
    }
    let mut display_name = ctor_name.as_deref();
    let static_access = matches!(
        callee.kind,
        ExprKind::FieldAccess {
            static_access: true,
            ..
        }
    );
    let mut binding = ctor_name.as_deref().and_then(|name| {
        if matches!(callee.kind, ExprKind::FieldAccess { .. }) {
            lookup_qualified_type_constructor(state.env, name, static_access)
        } else {
            state.env.lookup_source_type_constructor(name)
        }
    });
    if let Some(name) = ctor_name.as_deref().filter(|_| binding.is_some()) {
        let metadata = state.env.lookup_type_constructor_surface(name);
        if metadata.is_some_and(|metadata| metadata.role == SurfaceRole::CompatibilityAlias)
            && state.env.lookup_source(name).is_some()
        {
            return ControlFlow::Continue(None);
        }
        if !static_access {
            warn_deprecated_alias(state.violations, callee.span, name, metadata);
        }
    }
    if binding.is_none() {
        if let Some((owner, variant)) = ctor_name.as_deref().and_then(|name| name.rsplit_once('.'))
        {
            let owner = owner.rsplit('.').next().unwrap_or(owner);
            let canonical = format!("{owner}::{variant}");
            binding = state.env.lookup_type_constructor(&canonical);
            if binding.is_some() {
                ctor_name = Some(canonical);
                display_name = ctor_name.as_deref();
            }
        }
    }
    if binding.is_none() {
        if let ExprKind::ModulePath(path) = &ctor_expr.kind {
            if let Some(tail) = module_path_last_segment(path) {
                binding = state.env.lookup_type_constructor(tail.name.as_str());
                if binding.is_some() {
                    ctor_name = Some(tail.name.clone());
                    display_name = ctor_name.as_deref();
                }
            }
        }
    }
    if binding.is_none() {
        binding = ctor_name
            .as_deref()
            .filter(|name| state.env.lookup_source(name).is_none())
            .and_then(core_constructors::bare);
    }
    if let (Some(binding), Some(display_name)) = (binding, display_name) {
        super::super::variants::complete_constructor_record(binding, expanded_args, state.env);
        if state.env.has_editor_type_references() {
            if let Some(spelling) = render_qualified_access(callee) {
                state
                    .env
                    .record_editor_constructor_reference(callee.span(), &spelling, binding);
            }
        }
        let expected = constructor_expected_arity(binding.payload.as_ref());
        if expanded_args.len() != expected {
            state
                .violations
                .push(TypecheckViolation::constructor_arity_mismatch(
                    expr.span(),
                    display_name,
                    expected,
                    expanded_args.len(),
                ));
        }
        if expected == 1 && expanded_args.len() == 1 {
            if let Some(type_decl) = state.env.lookup_type_decl(binding.parent.as_str()) {
                if matches!(type_decl.kind, TypeDeclKind::Newtype) {
                    let ctor_type = constructor_type_from_binding(
                        binding,
                        state.var_gen,
                        state.env,
                        state.violations,
                    );
                    if let Type::Arrow {
                        parameters, result, ..
                    } = ctor_type
                    {
                        if let Some(parameter) = parameters.first() {
                            let arg_result = infer_expr_with_state(&expanded_args[0], state);
                            state.stats.constraints += 1;
                            state.metrics.record_constraint("newtype.constructor");
                            state
                                .constraints
                                .push(Constraint::equal(arg_result.ty.clone(), parameter.clone()));
                            state.metrics.record_unify_call();
                            unify_with_span(
                                state.env,
                                state.solver,
                                parameter.clone(),
                                arg_result.ty.clone(),
                                arg_result.span,
                                state.violations,
                            );
                            return ControlFlow::Break(make_typed(
                                expr,
                                arg_result.kind,
                                *result,
                                arg_result.dict_ref_ids,
                            ));
                        }
                    }
                }
            }
        }
    }
    // Standard library contract payload constructors exist in the type-constructor environment only.
    // For a call such as `FixIt::Insert(...)`, build the callee type directly from
    // the constructor declaration. Desugaring as a type method would try to resolve
    // the absent value binding `FixIt__Insert`.
    let constructor_call = binding.map(|binding| {
        (
            binding.name.clone(),
            constructor_type_from_binding(binding, state.var_gen, state.env, state.violations),
        )
    });
    ControlFlow::Continue(constructor_call)
}
