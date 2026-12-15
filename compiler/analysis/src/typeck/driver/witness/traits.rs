//! Builds typed trait witnesses from solver proofs of acceptance.
use super::super::{TraitMethodImpl, TraitMethodImplIndex, TraitMethodKey};
use crate::semantics::typed;
use crate::typeck::traits::solve::TraitProof;

/// ログの組込み関数が適用する変換メソッドを、解決済みの実装から取り出す。
pub(in crate::typeck::driver) fn trait_witness_for_call(
    proof: &TraitProof,
    methods: &TraitMethodImplIndex,
) -> typed::TraitWitness {
    let identity = &proof.trait_identity;
    let method = match (
        identity.definition_package.as_str(),
        identity.declaration_id.as_str(),
    ) {
        ("stdlib", "std.observability::LogValue") => Some("to_log_value"),
        ("stdlib", "std.errors::IntoDiagnostic") => Some("into_diagnostic"),
        _ => None,
    }
    .and_then(|method_name| {
        let key = TraitMethodKey {
            trait_identity: identity.clone(),
            method_name: method_name.into(),
        };
        methods
            .get(&key)?
            .values()
            .flatten()
            .find(|candidate| candidate.impl_id == proof.impl_id)
    });
    trait_witness_from_proof(proof, method)
}

pub(in crate::typeck::driver) fn trait_witness_from_proof(
    proof: &TraitProof,
    method: Option<&TraitMethodImpl>,
) -> typed::TraitWitness {
    let item_slots = method
        .map(|method| {
            vec![typed::TraitWitnessSlot {
                id: format!(
                    "{}::{}::{}",
                    proof.trait_identity.canonical_id(),
                    method.item_kind,
                    method.method_name
                ),
                name: method.method_name.clone(),
                implementation: method.function_name.clone(),
            }]
        })
        .unwrap_or_default();
    let method_slots = method
        .filter(|method| method.item_kind == "method")
        .map(|_| item_slots.clone())
        .unwrap_or_default();
    let const_slots = method
        .filter(|method| method.item_kind == "associated_const")
        .map(|_| item_slots)
        .unwrap_or_default();
    let associated_type_slots = method
        .map(|method| {
            method
                .associated_type_slots
                .iter()
                .cloned()
                .map(|mut slot| {
                    substitute_slot(&mut slot, proof);
                    slot
                })
                .collect()
        })
        .unwrap_or_default();
    typed::TraitWitness {
        schema: "reml.trait-witness/1".to_string(),
        trait_definition_package: proof.trait_identity.definition_package.clone(),
        trait_module_path: proof.trait_identity.module_path.clone(),
        trait_declaration_name: proof.trait_identity.declaration_name.clone(),
        trait_declaration_id: proof.trait_identity.declaration_id.clone(),
        trait_schema_version: proof.trait_identity.schema_version,
        trait_identity: proof.trait_identity.canonical_id(),
        impl_identity: proof.impl_id.clone(),
        self_type: proof.self_type.clone(),
        explicit_args: proof.explicit_arguments.clone(),
        substitution: proof
            .substitution
            .iter()
            .map(|(parameter, ty)| typed::TraitWitnessBinding {
                parameter: parameter.clone(),
                ty: ty.clone(),
            })
            .collect(),
        method_slots,
        const_slots,
        associated_type_slots,
        nested_witnesses: proof
            .nested
            .iter()
            .map(|nested| trait_witness_from_proof(nested, None))
            .collect(),
    }
}

fn substitute_slot(slot: &mut typed::TraitWitnessSlot, proof: &TraitProof) {
    let mut substitution = proof.substitution.iter().collect::<Vec<_>>();
    substitution.sort_by_key(|(parameter, _)| std::cmp::Reverse(parameter.len()));
    for (parameter, ty) in substitution {
        slot.implementation = slot.implementation.replace(parameter, ty);
    }
}
