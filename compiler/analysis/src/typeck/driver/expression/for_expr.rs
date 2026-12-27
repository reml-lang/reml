//! Infers for expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    bind_pattern_to_env, binding_patterns, expand_type_aliases, infer_expr_with_state,
    lower_typed_pattern, make_typed, trait_method_identity_and_targets,
    validate_call_trait_obligations, validate_pattern_binding_conflicts, BuiltinType, Constraint,
    ConstraintSolver, Expr, ExprKind, ForSource, InferState, LoopContext, Scheme,
    TraitIdentity, TraitObligation, Type, TypecheckViolation,
    TypedExprDraft, TypedExprKindDraft,
};

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::For {
        pattern,
        start,
        end,
    } = &expr.kind
    else {
        unreachable!("式dispatchの担当不一致")
    };
    {
        let mut start_result = infer_expr_with_state(start, state);
        let element_ty = state.var_gen.fresh_type();
        let position_type = state.solver.substitution().apply(&start_result.ty);
        let mut position_type = expand_type_aliases(&position_type, state.env, state.violations);
        if uses_into_iter(&position_type, state) {
            start_result = super::call::infer_into_iter_call(start, start_result, state);
            let converted = state.solver.substitution().apply(&start_result.ty);
            position_type = expand_type_aliases(&converted, state.env, state.violations);
        }
        let borrowed_slice = matches!(&position_type, Type::Ref { target, .. } if matches!(target.as_ref(), Type::Slice { .. }));
        let (sequence_type, source_kind) = match &position_type {
            Type::FixedArray { length, .. } => (
                Type::fixed_array(element_ty.clone(), *length),
                ForSource::Sequence,
            ),
            Type::Slice { .. } => (Type::slice(element_ty.clone()), ForSource::Sequence),
            Type::Ref { mutable, .. } if borrowed_slice => (
                Type::reference(Type::slice(element_ty.clone()), *mutable),
                ForSource::Sequence,
            ),
            Type::App { constructor, .. } if constructor == "Range" => (
                Type::app("Range", vec![element_ty.clone()]),
                ForSource::IntegerRange,
            ),
            Type::App { constructor, .. } if constructor == "RangeInclusive" => (
                Type::app("RangeInclusive", vec![element_ty.clone()]),
                ForSource::InclusiveIntegerRange,
            ),
            Type::App { constructor, .. } if constructor == "Iter" => (
                Type::app("Iter", vec![element_ty.clone()]),
                ForSource::Iterator,
            ),
            Type::App { constructor, .. } if constructor == "Buffer" => (
                Type::app("Buffer", vec![element_ty.clone()]),
                ForSource::Buffer,
            ),
            Type::Ref { target, mutable } if matches!(&**target, Type::App { constructor, .. } if constructor == "Buffer") => {
                (
                    Type::reference(Type::app("Buffer", vec![element_ty.clone()]), *mutable),
                    ForSource::Buffer,
                )
            }
            // 要素は 0〜255 の整数。
            ty if matches!(
                super::super::pattern_referent(ty),
                Type::Builtin(BuiltinType::Bytes)
            ) =>
            {
                start_result.ty = Type::builtin(BuiltinType::Bytes);
                let _ = state
                    .solver
                    .unify(element_ty.clone(), Type::builtin(BuiltinType::Int));
                (ty.clone(), ForSource::Bytes)
            }
            _ => (
                Type::app("List", vec![element_ty.clone()]),
                ForSource::Sequence,
            ),
        };
        state.stats.constraints += 1;
        state.metrics.record_constraint("for.iterator");
        state.constraints.push(Constraint::equal(
            position_type.clone(),
            sequence_type.clone(),
        ));
        state.metrics.record_unify_call();
        let unified = state.solver.unify(position_type, sequence_type).is_ok();
        let resolved_element = state.solver.substitution().apply(&element_ty);
        let resolved_element = expand_type_aliases(&resolved_element, state.env, state.violations);
        if !unified
            || (matches!(source_kind, ForSource::IntegerRange | ForSource::InclusiveIntegerRange)
                && !matches!(resolved_element, Type::Builtin(builtin) if builtin.is_integer()))
        {
            state
                .violations
                .push(TypecheckViolation::for_iterator_expected(
                    start.span(),
                    start_result.ty.clone(),
                ));
        } else {
            if source_kind == ForSource::Buffer || borrowed_slice {
                validate_call_trait_obligations(
                    &[TraitObligation {
                        trait_identity: TraitIdentity::local("language.prelude", "Copy"),
                        target_ty: resolved_element.clone(),
                        arguments: Vec::new(),
                        associated_types: Default::default(),
                        span: start.span(),
                    }],
                    state.solver.substitution(),
                    state.env,
                    state.context,
                    start.span(),
                    state.violations,
                );
            }
            binding_patterns::validate(pattern, &resolved_element, state);
            validate_pattern_binding_conflicts(pattern, state.env, state.violations);
        }
        let mut loop_env = state.env.enter_scope();
        let element_scheme = Scheme::simple(resolved_element.clone());
        bind_pattern_to_env(
            pattern,
            &element_scheme,
            &mut loop_env,
            state.var_gen,
            false,
        );
        let mut loop_state = InferState {
            env: &mut loop_env,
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
        loop_state.loop_context.targets.push(LoopContext::Unit);
        let body_result = super::propagate::statement(end, &mut loop_state, false);
        loop_state.loop_context.targets.pop();
        let typed_pattern = lower_typed_pattern(
            pattern,
            loop_state.env,
            (source_kind == ForSource::Iterator).then_some(&resolved_element),
        );
        let mut dicts = start_result.dict_ref_ids.clone();
        dicts.extend(body_result.dict_ref_ids.iter().copied());
        make_typed(
            expr,
            TypedExprKindDraft::For {
                pattern: typed_pattern,
                iterator: Box::new(start_result),
                body: Box::new(body_result),
                element_type: resolved_element,
                source_kind,
            },
            Type::builtin(BuiltinType::Unit),
            dicts,
        )
    }
}

fn uses_into_iter(ty: &Type, state: &InferState<'_, '_>) -> bool {
    use reml_contracts::stdlib::v3::INTO_ITER;

    // 既存の組み込み走査は型と所有権の規則を持つ。
    match ty {
        Type::FixedArray { .. } | Type::Slice { .. } => return false,
        Type::App { constructor, .. }
            if matches!(constructor.as_str(), "List" | "Iter" | "Range" | "RangeInclusive" | "Buffer") =>
        {
            return false;
        }
        Type::Ref { target, .. }
            if matches!(target.as_ref(), Type::Slice { .. })
                || matches!(target.as_ref(), Type::App { constructor, .. } if constructor == "Buffer") =>
        {
            return false;
        }
        _ => {}
    }
    if let Some(identity) = state.env.trait_identity(INTO_ITER) {
        let substitution = state.solver.substitution();
        if state.context.where_trait_obligations.iter().any(|bound| {
            bound.trait_identity == *identity && substitution.apply(&bound.target_ty) == *ty
        }) {
            return true;
        }
    }
    // 型が未確定の既存の for は、従来通り List の型制約で推論する。
    if matches!(ty, Type::Var(_)) {
        return false;
    }
    trait_method_identity_and_targets(
        state.context.trait_method_impls,
        INTO_ITER,
        "into_iter",
        state.env,
    )
    .is_some_and(|(_, targets)| {
        targets.values().flatten().any(|candidate| {
            candidate.has_receiver
                && ConstraintSolver::new()
                    .unify(candidate.head_target.clone(), ty.clone())
                    .is_ok()
        })
    })
}
