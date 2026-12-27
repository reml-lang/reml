//! Collects dictionary references from proofs and arguments, preserving generation and impl-bound order.
use super::super::super::{
    dict_slots, normalize_impl_target_for_match, register_dict_ref, requirement_label,
    trait_witness_for_call, trait_witness_from_proof, typed, Constraint, ConstraintSolver,
    DictRefDrafts, Span, TraitMethodImpl, TraitMethodImplIndex, TraitObligation, TraitProof, Type,
    TypedExprDraft,
};
pub(super) struct DictionaryInputs<'a> {
    pub(super) callee_result: &'a TypedExprDraft,
    pub(super) obligations: &'a [TraitObligation],
    pub(super) result_type: &'a Type,
    pub(super) resolved_impl: Option<&'a TraitMethodImpl>,
    pub(super) resolved_receiver_ty: Option<&'a Type>,
}
pub(super) struct DictionaryState<'a> {
    pub(super) solver: &'a ConstraintSolver,
    pub(super) dict_refs: &'a mut DictRefDrafts,
    pub(super) constraints: &'a mut Vec<Constraint>,
    pub(super) trait_method_impls: &'a TraitMethodImplIndex,
}
pub(super) fn collect(
    span: Span,
    typed_args: &mut [Box<TypedExprDraft>],
    proofs: Vec<(usize, TraitProof)>,
    inputs: DictionaryInputs<'_>,
    state: DictionaryState<'_>,
) -> Vec<typed::DictRefId> {
    let DictionaryInputs {
        callee_result,
        obligations,
        result_type,
        resolved_impl,
        resolved_receiver_ty,
    } = inputs;
    let DictionaryState {
        solver,
        dict_refs,
        constraints,
        trait_method_impls,
    } = state;
    // Collect dictionary references.
    let mut dict_ids = callee_result.dict_ref_ids.clone();
    for arg in typed_args.iter() {
        dict_ids.extend(arg.dict_ref_ids.clone());
    }
    let slots = dict_slots(obligations);
    dict_refs.forward_bounds(span, &slots, obligations, &proofs, solver.substitution());
    for (obligation_index, proof) in proofs {
        let proof_ty = obligations
            .get(obligation_index)
            .map(|obligation| solver.substitution().apply(&obligation.target_ty))
            .unwrap_or_else(|| result_type.clone());
        // A sealed resource marker requires a solver proof but carries no runtime methods.
        if is_builtin_db_resource_proof(&proof)
            || obligations.get(obligation_index).is_some_and(|obligation| {
                obligation.trait_identity.declaration_name == "SocketResource"
            })
        {
            continue;
        }
        let dict_ref_id = register_dict_ref(
            dict_refs,
            span,
            proof.impl_id.clone(),
            &proof_ty,
            Vec::new(),
            Some(trait_witness_for_call(&proof, trait_method_impls)),
        );
        dict_refs[dict_ref_id].slot = slots.get(obligation_index).cloned();
        if let Some(argument) = typed_args.iter_mut().find(|argument| {
            normalize_impl_target_for_match(&argument.ty.label())
                == normalize_impl_target_for_match(&proof.self_type)
        }) {
            argument.dict_ref_ids.push(dict_ref_id);
        }
        dict_ids.push(dict_ref_id);
    }
    if let (Some(impl_spec), Some(receiver_ty)) = (resolved_impl, resolved_receiver_ty) {
        let requirements = impl_spec
            .requirements
            .iter()
            .map(requirement_label)
            .collect::<Vec<_>>();
        let dict_ref_id = register_dict_ref(
            dict_refs,
            span,
            impl_spec.impl_id.clone(),
            receiver_ty,
            requirements,
            impl_spec
                .proof
                .as_ref()
                .map(|proof| trait_witness_from_proof(proof, Some(impl_spec))),
        );
        constraints.push(Constraint::impl_bound(
            receiver_ty.clone(),
            impl_spec.impl_id.clone(),
        ));
        dict_ids.push(dict_ref_id);
    }

    dict_ids
}

pub(super) fn is_builtin_db_resource_proof(proof: &TraitProof) -> bool {
    proof.impl_id.starts_with("reml-official-db::DbResource<")
}
