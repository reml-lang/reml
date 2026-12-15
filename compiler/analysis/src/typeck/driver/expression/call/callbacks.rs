//! Builds hidden callbacks from selected proofs. The call entry point controls registration and argument order.
use super::super::super::{
    apply_substitution_fully, int_literal, is_std_collect_error, normalize_impl_target_for_match,
    result_inner_types, trait_callback_expr, trait_callback_method, unify_with_span, BuiltinType,
    Constraint, FunctionContext, InferState, Span, StdApiId, TraitObligation, TraitProof, Type,
    TypeEnv, TypeVarGen, TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
};

const COLLECT: StdApiId = StdApiId::from_canonical_path("std.collections.iter.collect");
pub(super) const TRY_COLLECT: StdApiId =
    StdApiId::from_canonical_path("std.collections.iter.try_collect");

/// 呼び出しの引数と一致する Collector 制約から、まだ特定していない収集結果型を得る。
pub(super) fn bind_collector_output(
    span: Span,
    std_api_id: Option<StdApiId>,
    obligations: &[TraitObligation],
    state: &mut InferState<'_, '_>,
) {
    if !matches!(std_api_id, Some(COLLECT | TRY_COLLECT)) {
        return;
    }
    let [obligation] = obligations else { return };
    let resolve = |ty| apply_substitution_fully(state.solver.substitution(), ty);
    let target = resolve(&obligation.target_ty);
    if target.free_type_variables().is_empty() {
        return;
    }
    let [item, outcome] = obligation.arguments.as_slice() else {
        return;
    };
    let item = resolve(item);
    let outcome = resolve(outcome);
    let mut declared_outcomes = state
        .context
        .where_trait_obligations
        .iter()
        .filter_map(|bound| {
            let [bound_item, bound_outcome] = bound.arguments.as_slice() else {
                return None;
            };
            (bound.trait_identity == obligation.trait_identity
                && resolve(&bound.target_ty) == target
                && resolve(bound_item) == item)
                .then(|| resolve(bound_outcome))
        });
    if let Some(declared) = declared_outcomes
        .next()
        .filter(|_| declared_outcomes.next().is_none())
    {
        state
            .constraints
            .push(Constraint::equal(outcome.clone(), declared.clone()));
        state.stats.constraints += 1;
        state.metrics.record_constraint("call.collector_witness");
        state.metrics.record_unify_call();
        unify_with_span(
            state.env,
            state.solver,
            outcome,
            declared,
            span,
            state.violations,
        );
    }
}

pub(super) struct CallbackState<'a, 'ctx> {
    pub(super) env: &'a TypeEnv,
    pub(super) var_gen: &'a mut TypeVarGen,
    pub(super) violations: &'a mut Vec<TypecheckViolation>,
    pub(super) context: FunctionContext<'ctx>,
}
pub(super) fn iter_collect(
    span: Span,
    std_api_id: Option<StdApiId>,
    proofs: &[(usize, TraitProof)],
    state: CallbackState<'_, '_>,
) -> Option<([TypedExprDraft; 2], bool)> {
    let CallbackState {
        env,
        var_gen,
        violations,
        context,
    } = state;
    // `Iter.collect` and `try_collect` keep trait objects and module-local numeric tags out of the ABI.
    // For a concrete call, pass the push and finish methods selected by the canonical proof as closure arguments.
    let callbacks = if matches!(std_api_id, Some(COLLECT | TRY_COLLECT)) {
        proofs.first().and_then(|(_, proof)| {
            let push_method = trait_callback_method(context.trait_method_impls, proof, "push")?;
            let error_type = push_method
                .associated_type_slots
                .iter()
                .find(|slot| slot.name == "Error")
                .map(|slot| normalize_impl_target_for_match(&slot.implementation));
            if std_api_id == Some(COLLECT) && error_type.as_deref() != Some("CollectError") {
                violations.push(TypecheckViolation::type_mismatch(
                    span,
                    Type::app("CollectError", Vec::new()),
                    Type::app(
                        error_type.unwrap_or_else(|| "<missing Collector::Error>".into()),
                        Vec::new(),
                    ),
                    Some("Iter.collect requires Collector::Error = CollectError".into()),
                ));
                return None;
            }
            let callbacks = [
                trait_callback_expr(
                    span,
                    context.trait_method_impls,
                    proof,
                    "push",
                    env,
                    var_gen,
                )?,
                trait_callback_expr(
                    span,
                    context.trait_method_impls,
                    proof,
                    "finish",
                    env,
                    var_gen,
                )?,
            ];
            let collect_error_audit =
                is_std_collect_error(proof.associated_types.get("Error"), env);
            Some((callbacks, collect_error_audit))
        })
    } else {
        None
    };

    callbacks
}

pub(super) fn collector_audit_argument(span: Span, mode: bool) -> TypedExprDraft {
    TypedExprDraft {
        span,
        kind: TypedExprKindDraft::Literal(int_literal(i64::from(mode))),
        ty: Type::builtin(BuiltinType::Int),
        std_api_id: None,
        runtime_call_id: None,
        factory_layout: None,
        pending_assertion: None,
        dict_ref_ids: Vec::new(),
    }
}

/// Maps the selected Collector's actual associated Error and success type to the public result.
pub(super) fn bind_try_collect_result(
    span: Span,
    params: &[Type],
    result: &Type,
    callbacks: &[TypedExprDraft; 2],
    state: &mut InferState<'_, '_>,
) {
    let [iter, builder] = params else { return };
    let iter = state.solver.substitution().apply(iter);
    let Type::App {
        constructor,
        arguments,
    } = iter
    else {
        return;
    };
    if constructor != "Iter" {
        return;
    }
    let [input] = arguments.as_slice() else {
        return;
    };
    let Some((item, _)) = result_inner_types(input) else {
        return;
    };
    let result = state.solver.substitution().apply(result);
    let Some((outcome, failure)) = result_inner_types(&result) else {
        return;
    };
    let Type::App {
        constructor,
        arguments,
    } = failure
    else {
        return;
    };
    let [Type::App {
        constructor: error_type,
        arguments: errors,
    }] = arguments.as_slice()
    else {
        return;
    };
    let [_, error] = errors.as_slice() else {
        return;
    };
    if constructor != "CollectFailure" || error_type != "TryCollectError" {
        return;
    }
    let expected = [
        Type::arrow(
            vec![builder.clone(), item],
            Type::app(
                "Result",
                vec![Type::builtin(BuiltinType::Unit), error.clone()],
            ),
        ),
        Type::arrow(vec![builder.clone()], outcome),
    ];
    for (expected, callback) in expected.into_iter().zip(callbacks) {
        state.stats.constraints += 1;
        state.metrics.record_constraint("call.collector_witness");
        state
            .constraints
            .push(Constraint::equal(expected.clone(), callback.ty.clone()));
        state.metrics.record_unify_call();
        unify_with_span(
            state.env,
            state.solver,
            expected,
            callback.ty.clone(),
            span,
            state.violations,
        );
    }
}

pub(super) fn io_stream(
    span: Span,
    std_api_id: Option<StdApiId>,
    proofs: &[(usize, TraitProof)],
    env: &TypeEnv,
    var_gen: &mut TypeVarGen,
    context: FunctionContext<'_>,
) -> Option<TypedExprDraft> {
    // Pass the methods from the selected Reader or Writer proof to LLVM as hidden callbacks for generic std.io.stream operations.
    // Keep the resource itself mutably borrowed.
    let callback = std_api_id.and_then(|id| {
        let method = if id == StdApiId::from_canonical_path("std.io.stream.flush") {
            Some("flush")
        } else if id == StdApiId::from_canonical_path("std.io.stream.write")
            || id == StdApiId::from_canonical_path("std.io.stream.write_all")
        {
            Some("write")
        } else {
            None
        }?;
        proofs.first().and_then(|(_, proof)| {
            trait_callback_expr(
                span,
                context.trait_method_impls,
                proof,
                method,
                env,
                var_gen,
            )
        })
    });

    callback
}
