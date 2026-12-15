//! Tests capability results, rejection behavior, and ownership.
use super::*;

pub(super) fn capability_abi_verify_capability_shims_return_guard_handles() {
    unsafe extern "C" {
        fn reml_box_string(value: crate::parse::ffi::reml_string_t) -> *mut c_void;
    }

    fn boxed_capability_abi_string(text: &str) -> *mut c_void {
        unsafe {
            reml_box_string(crate::parse::ffi::reml_string_t {
                data: text.as_ptr(),
                length: text.len() as i64,
            })
        }
    }

    let capability = boxed_capability_abi_string("memory.buffered_io");
    let requirement = boxed_capability_abi_string("at_least:beta");

    let verified = reml_runtime_verify_capability(capability);
    assert!(!verified.is_null());
    let verified = unsafe { Box::from_raw(verified as *mut CapabilityAbiCapabilityGuardHandle) };
    assert!(verified.ok());
    assert_eq!(verified.capability(), "memory.buffered_io");
    assert_eq!(
        verified.requirement(),
        crate::stage::StageRequirement::AtLeast(crate::stage::StageId::Beta)
    );
    assert!(verified.error().is_none());

    let verified_stage = reml_runtime_verify_capability_stage(capability, requirement);
    assert!(!verified_stage.is_null());
    let verified_stage =
        unsafe { Box::from_raw(verified_stage as *mut CapabilityAbiCapabilityGuardHandle) };
    assert!(verified_stage.ok());
    assert_eq!(verified_stage.capability(), "memory.buffered_io");
    assert_eq!(
        verified_stage.requirement(),
        crate::stage::StageRequirement::AtLeast(crate::stage::StageId::Beta)
    );
    assert!(verified_stage.error().is_none());
}

pub(super) fn contract_abi_verify_requirement_set_shim_succeeds_for_sample_contract() {
    let contract = reml_rt_test_requirement_set_sample_v1(10);
    let verified = reml_runtime_verify_requirement_set(contract);
    assert!(!verified.is_null());
    let verified = unsafe { Box::from_raw(verified as *mut BridgeAbiUnitResultHandle) };
    assert!(verified.ok());
    assert!(verified.error().is_none());
}

pub(super) fn contract_abi_list_singleton_returns_non_null_list_handle() {
    let marker = &mut 0_i32 as *mut i32 as *mut c_void;
    let list = reml_runtime_list_singleton(marker);
    assert!(!list.is_null());
    let list = unsafe { Box::from_raw(list as *mut ContractAbiListHandle) };
    assert_eq!(list.item, marker);
}

pub(super) fn contract_abi_contract_sample_returns_non_null_handle() {
    let contract = reml_rt_test_requirement_set_sample_v1(10);
    assert!(!contract.is_null());
    let contract = unsafe { Box::from_raw(contract as *mut ContractAbiRequirementSetHandle) };
    assert_eq!(contract.seed, 10);
    assert_eq!(contract.contract.requirements.len(), 1);
    assert_eq!(contract.contract.requirements[0].id, "runtime.async");
    assert_eq!(
        contract.contract.requirements[0].stage,
        crate::stage::StageRequirement::AtLeast(crate::stage::StageId::Beta)
    );
}

pub(super) fn contract_abi_verify_requirement_set_shim_reflects_input_contract() {
    let contract = Box::into_raw(Box::new(ContractAbiRequirementSetHandle {
        seed: 11,
        contract: crate::capability::CapabilityRequirementSet::new(vec![
            crate::capability::CapabilityRequirement::new(
                "unknown.capability",
                crate::stage::StageRequirement::AtLeast(crate::stage::StageId::Stable),
                ["runtime"],
                Some(crate::capability::CapabilityContractSpan::new(10, 20)),
            ),
        ]),
    })) as *mut c_void;
    let verified = reml_runtime_verify_requirement_set(contract);
    assert!(!verified.is_null());
    let verified = unsafe { Box::from_raw(verified as *mut BridgeAbiUnitResultHandle) };
    assert!(!verified.ok());
    assert!(verified.error().is_some());
}
