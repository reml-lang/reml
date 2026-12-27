//! Structured identities shared by the dictionary ABI and tag selection from proofs.

use crate::semantics::typed;

pub(crate) fn forwarded_dictionary<'a>(
    required: &typed::DictParam,
    actual_target: Option<&str>,
    available: &'a [typed::DictParam],
) -> Option<&'a typed::DictParam> {
    // `float: Mul<T>` では対象が決まっていて、`actual_target` は制約の引数の型を表す。
    let fixed_target = !required.target_ty.contains('\'');
    let mut matches = available.iter().filter(|candidate| {
        candidate.schema_version == required.schema_version
            && required
                .trait_package
                .as_ref()
                .zip(candidate.trait_package.as_ref())
                .is_none_or(|(required, candidate)| required == candidate)
            && candidate.trait_module == required.trait_module
            && candidate.trait_name == required.trait_name
            && if fixed_target {
                candidate.target_ty == required.target_ty
            } else {
                actual_target.is_none_or(|target| candidate.target_ty == target)
            }
            && candidate.trait_arguments.len() == required.trait_arguments.len()
            && candidate
                .trait_arguments
                .iter()
                .zip(&required.trait_arguments)
                .all(|(provided, expected)| {
                    provided == expected
                        || (fixed_target
                            && expected.contains('\'')
                            && actual_target.is_none_or(|target| provided == target))
                        || (actual_target.is_some()
                            && provided == &candidate.target_ty
                            && expected == &required.target_ty)
                })
    });
    let found = matches.next()?;
    matches.next().is_none().then_some(found)
}

pub(crate) fn dictionary_candidate<'a>(
    dict_param: &'a typed::DictParam,
    impl_identity: Option<&str>,
) -> Option<&'a typed::DictImplCandidate> {
    let impl_identity = impl_identity?;
    dict_param
        .impl_candidates
        .iter()
        .find(|candidate| candidate.impl_identity == impl_identity)
}
