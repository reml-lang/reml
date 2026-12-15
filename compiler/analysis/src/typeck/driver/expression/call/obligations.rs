//! Instantiates scheme obligations on function-valued arguments and proves them using the existing solver.
use super::super::super::{
    apply_substitution_fully, function_parameter_index, register_dict_ref, render_qualified_access,
    trait_witness_for_call, validate_call_trait_obligations, ConstraintSolver, DictRefDraft, Expr,
    FunctionContext, TraitObligation, Type, TypeEnv, TypeVarGen, TypecheckViolation,
    TypedExprDraft,
};
use reml_api_ids::StdApiId;

pub(super) struct ObligationState<'a, 'ctx> {
    pub(super) env: &'a TypeEnv,
    pub(super) var_gen: &'a mut TypeVarGen,
    pub(super) solver: &'a ConstraintSolver,
    pub(super) dict_refs: &'a mut Vec<DictRefDraft>,
    pub(super) violations: &'a mut Vec<TypecheckViolation>,
    pub(super) context: FunctionContext<'ctx>,
}
pub(super) fn attach(
    expanded_args: &[Expr],
    typed_args: &mut [Box<TypedExprDraft>],
    param_types: &[Type],
    state: ObligationState<'_, '_>,
) {
    let ObligationState {
        env,
        var_gen,
        solver,
        dict_refs,
        violations,
        context,
    } = state;
    // For a callee passed as a function value, rebind its scheme obligations to the
    // function type instantiated by the outer call before proving them.
    for (index, arg_expr) in expanded_args.iter().enumerate() {
        let arg_result = typed_args[index].clone();
        let name = ["std.observability.log.field", "std.observability.log.error"]
            .into_iter()
            .find(|path| arg_result.std_api_id == Some(StdApiId::from_canonical_path(path)))
            .map(str::to_owned)
            .or_else(|| render_qualified_access(arg_expr));
        let Some(name) = name else {
            continue;
        };
        let Some(scheme) = env
            .lookup_source(name.as_str())
            .map(|binding| binding.scheme.clone())
        else {
            continue;
        };
        if scheme.trait_obligations.is_empty() {
            continue;
        }
        let (function_ty, obligations) = scheme.instantiate_with_trait_obligations(var_gen);
        let function_ty_for_mapping = function_ty.clone();
        let expected_function_ty = param_types
            .get(index)
            .map(|ty| apply_substitution_fully(solver.substitution(), ty))
            .unwrap_or_else(|| apply_substitution_fully(solver.substitution(), &arg_result.ty));
        let mut obligation_instantiation_solver = ConstraintSolver::new();
        let _ = obligation_instantiation_solver.unify(function_ty, expected_function_ty);
        let obligations = obligations
            .into_iter()
            .map(|obligation| {
                let mut target = apply_substitution_fully(
                    obligation_instantiation_solver.substitution(),
                    &obligation.target_ty,
                );
                if !target.free_type_variables().is_empty() {
                    if let Some(parameter_index) =
                        function_parameter_index(&function_ty_for_mapping, &obligation.target_ty)
                    {
                        if let Some(outer_value) = typed_args.get(index + 1 + parameter_index) {
                            target =
                                apply_substitution_fully(solver.substitution(), &outer_value.ty);
                        }
                    }
                }
                let arguments = obligation
                    .arguments
                    .iter()
                    .map(|argument| {
                        if argument == &obligation.target_ty {
                            target.clone()
                        } else {
                            apply_substitution_fully(
                                obligation_instantiation_solver.substitution(),
                                argument,
                            )
                        }
                    })
                    .collect();
                TraitObligation {
                    trait_identity: obligation.trait_identity,
                    target_ty: target,
                    arguments,
                    associated_types: obligation
                        .associated_types
                        .into_iter()
                        .map(|(item, ty)| {
                            (
                                item,
                                apply_substitution_fully(
                                    obligation_instantiation_solver.substitution(),
                                    &ty,
                                ),
                            )
                        })
                        .collect(),
                    span: obligation.span,
                }
            })
            .collect::<Vec<_>>();
        let argument_proofs = validate_call_trait_obligations(
            &obligations,
            obligation_instantiation_solver.substitution(),
            env,
            context,
            arg_expr.span(),
            violations,
        );
        for (obligation_index, proof) in argument_proofs {
            if super::dictionary::is_builtin_db_resource_proof(&proof) {
                continue;
            }
            let proof_ty = obligations
                .get(obligation_index)
                .map(|obligation| obligation.target_ty.clone())
                .unwrap_or_else(|| arg_result.ty.clone());
            let dict_ref_id = register_dict_ref(
                dict_refs,
                arg_expr.span(),
                proof.impl_id.clone(),
                &proof_ty,
                Vec::new(),
                Some(trait_witness_for_call(&proof, context.trait_method_impls)),
            );
            typed_args[index].dict_ref_ids.push(dict_ref_id);
        }
    }
}
