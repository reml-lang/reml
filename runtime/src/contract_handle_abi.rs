//! Raw Rust handles and seed descriptors for the opaque contract ABI.
//! List items borrow pointers. The requirement set handle owns its data. Both handles are Rust boxes.
use std::ffi::c_void;

fn contract_abi_requirement_set_from_seed(
    seed: i64,
) -> crate::capability::CapabilityRequirementSet {
    let capability_id = if seed % 2 == 0 {
        "runtime.async"
    } else {
        "memory.buffered_io"
    };
    let stage = seed_requirement_stage(seed);
    let effects = if capability_id == "runtime.async" {
        ["io.async", "runtime", "async"]
    } else {
        ["io.buffered", "runtime", "memory"]
    };
    crate::capability::CapabilityRequirementSet::new(vec![
        crate::capability::CapabilityRequirement::new(
            capability_id,
            stage,
            effects,
            Some(crate::capability::CapabilityContractSpan::new(1, 16)),
        ),
    ])
}

#[unsafe(no_mangle)]
pub extern "C" fn reml_runtime_list_singleton(item: *mut c_void) -> *mut c_void {
    Box::into_raw(Box::new(ContractAbiListHandle { item })) as *mut c_void
}

#[unsafe(no_mangle)]
pub extern "C" fn reml_rt_test_requirement_set_sample_v1(seed: i64) -> *mut c_void {
    Box::into_raw(Box::new(ContractAbiRequirementSetHandle {
        seed,
        contract: contract_abi_requirement_set_from_seed(seed),
    })) as *mut c_void
}

#[repr(C)]
#[derive(Debug)]
pub(crate) struct ContractAbiListHandle {
    pub(crate) item: *mut c_void,
}

#[repr(C)]
#[derive(Debug)]
pub(crate) struct ContractAbiRequirementSetHandle {
    pub(crate) seed: i64,
    pub(crate) contract: crate::capability::CapabilityRequirementSet,
}
fn seed_requirement_stage(seed: i64) -> crate::stage::StageRequirement {
    if seed % 3 == 0 {
        crate::stage::StageRequirement::AtLeast(crate::stage::StageId::Stable)
    } else {
        crate::stage::StageRequirement::AtLeast(crate::stage::StageId::Beta)
    }
}

#[cfg(test)]
mod contract_handle_boundary_tests {
    use super::*;
    use crate::{dec_ref, reml_box_i64, reml_unbox_i64};

    #[test]
    fn seeded_contract_preserves_negative_remainder_profiles_and_effect_order() {
        use crate::stage::{StageId, StageRequirement};
        for (seed, id, stage) in [
            (-3, "memory.buffered_io", StageId::Stable),
            (-2, "runtime.async", StageId::Beta),
            (-1, "memory.buffered_io", StageId::Beta),
            (0, "runtime.async", StageId::Stable),
            (1, "memory.buffered_io", StageId::Beta),
            (2, "runtime.async", StageId::Beta),
            (3, "memory.buffered_io", StageId::Stable),
            (10, "runtime.async", StageId::Beta),
        ] {
            let raw = reml_rt_test_requirement_set_sample_v1(seed);
            assert!(!raw.is_null());
            let handle = unsafe { Box::from_raw(raw.cast::<ContractAbiRequirementSetHandle>()) };
            assert_eq!(handle.seed, seed);
            assert_eq!(handle.contract.requirements.len(), 1);
            let requirement = &handle.contract.requirements[0];
            assert_eq!(requirement.id, id);
            assert_eq!(requirement.stage, StageRequirement::AtLeast(stage));
            let expected = if id == "runtime.async" {
                ["io.async", "runtime", "async"]
            } else {
                ["io.buffered", "runtime", "memory"]
            };
            assert_eq!(requirement.declared_effects, expected);
            let span = requirement.source_span.as_ref().unwrap();
            assert_eq!((span.start, span.end), (1, 16));
            assert!(handle.contract.manifest_path.is_none());
        }
    }

    #[test]
    fn raw_list_handle_borrows_marker_and_null_is_a_valid_field() {
        unsafe {
            let marker = reml_box_i64(9);
            let raw = reml_runtime_list_singleton(marker);
            let handle = Box::from_raw(raw.cast::<ContractAbiListHandle>());
            assert_eq!(handle.item, marker);
            drop(handle);
            assert_eq!(reml_unbox_i64(marker), 9);
            dec_ref(marker);
            let raw = reml_runtime_list_singleton(std::ptr::null_mut());
            let handle = Box::from_raw(raw.cast::<ContractAbiListHandle>());
            assert!(handle.item.is_null());
        }
    }
}
