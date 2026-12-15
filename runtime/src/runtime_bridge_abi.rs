//! Bridge and capability C ABI for `std.system.runtime`.
//!
//! The crate root re-exports the API. This module decodes handles, calls
//! runtime contracts, and builds result handles.

use std::ffi::c_void;

use crate::capability_abi_decode::{
    capability_abi_capability_from_ptr, capability_abi_requirement_from_ptr,
    capability_abi_string_from_ptr,
};
use crate::contract_handle_abi::ContractAbiRequirementSetHandle;
use crate::{
    collections_set_into_ptr, reml_adt_new, reml_box_bool, runtime_box_string, runtime_owned_list,
    runtime_owned_record,
};
use std::ffi::{c_char, CStr};

#[export_name = "reml_std_system_runtime_register_bridge"]
pub extern "C" fn reml_runtime_register_bridge(descriptor: *mut c_void) -> *mut c_void {
    let Some(bridge_id) = bridge_abi_bridge_id_from_ptr(descriptor) else {
        return std::ptr::null_mut();
    };
    let descriptor = crate::runtime::bridge::RuntimeBridgeDescriptor::new(
        bridge_id,
        crate::stage::StageId::Stable,
    );
    let result = match crate::runtime::bridge::register_bridge(descriptor) {
        Ok(()) | Err(crate::runtime::bridge::RuntimeBridgeError::AlreadyRegistered { .. }) => {
            BridgeAbiUnitResultHandle {
                ok: true,
                error: None,
            }
        }
        Err(error) => BridgeAbiUnitResultHandle {
            ok: false,
            error: Some(error.to_string()),
        },
    };
    Box::into_raw(Box::new(result)).cast()
}

#[export_name = "reml_std_system_runtime_describe_bridge"]
pub extern "C" fn reml_runtime_describe_bridge(id: *mut c_void) -> *mut c_void {
    let Some(bridge_id) = bridge_abi_bridge_id_from_ptr(id) else {
        return std::ptr::null_mut();
    };
    match crate::runtime::bridge::describe_bridge(&bridge_id) {
        Some(descriptor) => unsafe { runtime_box_public_bridge_descriptor(&descriptor) },
        None => std::ptr::null_mut(),
    }
}

#[export_name = "reml_std_system_runtime_acquire_bridge"]
pub extern "C" fn reml_runtime_acquire_bridge(id: *mut c_void) -> *mut c_void {
    let Some(bridge_id) = bridge_abi_bridge_id_from_ptr(id) else {
        return std::ptr::null_mut();
    };
    let registration = reml_runtime_register_bridge(id);
    if registration.is_null() {
        return std::ptr::null_mut();
    }
    let registration = unsafe { Box::from_raw(registration as *mut BridgeAbiUnitResultHandle) };
    if !registration.ok {
        return std::ptr::null_mut();
    }
    match crate::runtime::bridge::acquire_bridge(&bridge_id) {
        Ok(handle) => Box::into_raw(Box::new(BridgeAbiBridgeHandle { value: handle })).cast(),
        Err(_) => std::ptr::null_mut(),
    }
}

#[export_name = "reml_std_system_runtime_verify_capability"]
pub extern "C" fn reml_runtime_verify_capability(id: *mut c_void) -> *mut c_void {
    let capability = capability_abi_capability_from_ptr(id);
    let requirement = crate::stage::StageRequirement::AtLeast(crate::stage::StageId::Beta);
    capability_guard_result(capability, requirement)
}

#[export_name = "reml_std_system_runtime_verify_capability_stage"]
pub extern "C" fn reml_runtime_verify_capability_stage(
    id: *mut c_void,
    requirement: *mut c_void,
) -> *mut c_void {
    let capability = capability_abi_capability_from_ptr(id);
    let requirement = capability_abi_requirement_from_ptr(requirement);
    capability_guard_result(capability, requirement)
}

fn capability_guard_result(
    capability: &'static str,
    requirement: crate::stage::StageRequirement,
) -> *mut c_void {
    let result = match crate::runtime::api::guard_capability(capability, requirement, &[]) {
        Ok(guard) => CapabilityAbiCapabilityGuardHandle {
            ok: true,
            capability: guard.capability(),
            requirement,
            actual_stage: guard.actual_stage(),
            error: None,
        },
        Err(error) => CapabilityAbiCapabilityGuardHandle {
            ok: false,
            capability,
            requirement,
            actual_stage: crate::stage::StageId::Experimental,
            error: Some(error.to_string()),
        },
    };
    Box::into_raw(Box::new(result)).cast()
}

#[export_name = "reml_std_system_runtime_verify_requirement_set"]
pub extern "C" fn reml_runtime_verify_requirement_set(contract: *mut c_void) -> *mut c_void {
    let result = if contract.is_null() {
        BridgeAbiUnitResultHandle {
            ok: false,
            error: Some("contract_abi.null_contract".into()),
        }
    } else {
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let contract = unsafe { &*(contract as *const ContractAbiRequirementSetHandle) }
            .contract
            .clone();
        match registry.verify_requirement_set(contract) {
            Ok(()) => BridgeAbiUnitResultHandle {
                ok: true,
                error: None,
            },
            Err(error) => BridgeAbiUnitResultHandle {
                ok: false,
                error: Some(error.to_string()),
            },
        }
    };
    Box::into_raw(Box::new(result)).cast()
}

#[repr(C)]
#[derive(Debug)]
pub(super) struct BridgeAbiUnitResultHandle {
    ok: bool,
    error: Option<String>,
}

#[repr(C)]
#[derive(Debug)]
pub(super) struct BridgeAbiBridgeHandle {
    value: crate::runtime::bridge::RuntimeBridgeHandle,
}

#[repr(C)]
#[derive(Debug)]
pub(super) struct CapabilityAbiCapabilityGuardHandle {
    ok: bool,
    capability: &'static str,
    requirement: crate::stage::StageRequirement,
    actual_stage: crate::stage::StageId,
    error: Option<String>,
}
fn bridge_abi_bridge_id_from_ptr(value: *mut c_void) -> Option<String> {
    capability_abi_string_from_ptr(value).filter(|id| !id.is_empty())
}

pub(super) fn bridge_abi_ok_result() -> *mut c_void {
    Box::into_raw(Box::new(BridgeAbiUnitResultHandle {
        ok: true,
        error: None,
    })) as *mut c_void
}

pub(super) fn bridge_abi_error_result(error: impl Into<String>) -> *mut c_void {
    Box::into_raw(Box::new(BridgeAbiUnitResultHandle {
        ok: false,
        error: Some(error.into()),
    })) as *mut c_void
}

pub(super) unsafe fn bridge_abi_optional_c_string(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    let value = unsafe { CStr::from_ptr(ptr) };
    value.to_str().ok().map(str::to_owned)
}

pub(crate) unsafe fn runtime_box_public_bridge_descriptor(
    descriptor: &crate::runtime::bridge::RuntimeBridgeDescriptor,
) -> *mut c_void {
    let Ok(stage_tag) = descriptor.stage.to_public_tag() else {
        return std::ptr::null_mut();
    };
    let stage = unsafe { reml_adt_new(stage_tag as i32, std::ptr::null_mut()) };
    let required_capabilities =
        unsafe { box_bridge_string_set(descriptor.required_capabilities.iter()) };
    let required_effects = unsafe { box_bridge_string_set(descriptor.required_effects.iter()) };
    let target_profiles = unsafe { box_bridge_string_set(descriptor.target_profiles.iter()) };
    let audit = unsafe { box_bridge_audit(&descriptor.audit) };
    let manifest_path = descriptor
        .manifest_path
        .as_ref()
        .map_or(std::ptr::null_mut(), |value| unsafe {
            runtime_box_string(&value.to_string_lossy())
        });
    unsafe {
        assemble_public_bridge_record(
            audit,
            &descriptor.id,
            manifest_path,
            required_capabilities,
            required_effects,
            stage,
            target_profiles,
        )
    }
}

unsafe fn box_bridge_string_set<'a>(values: impl Iterator<Item = &'a String>) -> *mut c_void {
    collections_set_into_ptr(
        values
            .map(|value| unsafe { runtime_box_string(value) })
            .collect(),
        false,
    )
}

unsafe fn box_bridge_audit(audit: &crate::runtime::bridge::RuntimeBridgeAuditSpec) -> *mut c_void {
    let mandatory_events = unsafe { box_bridge_string_set(audit.mandatory_events.iter()) };
    let rollout_checklist = unsafe {
        runtime_owned_list(
            audit
                .rollout_checklist
                .iter()
                .map(|value| runtime_box_string(value))
                .collect(),
        )
    };
    unsafe {
        runtime_owned_record(vec![
            runtime_box_string(&audit.audit_domain),
            mandatory_events,
            reml_box_bool(u8::from(audit.requires_audit_effect)),
            rollout_checklist,
        ])
    }
}

unsafe fn assemble_public_bridge_record(
    audit: *mut c_void,
    id: &str,
    manifest_path: *mut c_void,
    required_capabilities: *mut c_void,
    required_effects: *mut c_void,
    stage: *mut c_void,
    target_profiles: *mut c_void,
) -> *mut c_void {
    unsafe {
        // Frontend and backend structural records order fields lexicographically by name.
        // RuntimeBridgeDescriptor: audit, id, manifest_path, reload,
        // required_capabilities, required_effects, stage, target_profiles.
        runtime_owned_record(vec![
            audit,
            runtime_box_string(id),
            manifest_path,
            std::ptr::null_mut(),
            required_capabilities,
            required_effects,
            stage,
            target_profiles,
        ])
    }
}

/// Registers a bridge with public record fields for the P50 system portable 004 user AOT fixture.
#[no_mangle]
pub extern "C" fn reml_rt_test_register_bridge_sample_v1() -> bool {
    let descriptor = crate::runtime::bridge::RuntimeBridgeDescriptor::new(
        "bridge.aot",
        crate::stage::StageId::Stable,
    )
    .with_required_capabilities(["runtime.async"])
    .with_required_effects(["runtime"])
    .with_target_profiles([std::env::consts::FAMILY]);
    match crate::runtime::bridge::register_bridge(descriptor) {
        Ok(()) | Err(crate::runtime::bridge::RuntimeBridgeError::AlreadyRegistered { .. }) => true,
        Err(_) => false,
    }
}

impl BridgeAbiUnitResultHandle {
    #[cfg(test)]
    pub(super) fn ok(&self) -> bool {
        self.ok
    }
    #[cfg(all(test, not(feature = "metrics")))]
    pub(super) fn error(&self) -> &Option<String> {
        &self.error
    }
    #[cfg(test)]
    pub(super) fn into_error(self) -> Option<String> {
        self.error
    }
}
impl BridgeAbiBridgeHandle {
    #[cfg(all(test, not(feature = "metrics")))]
    pub(super) fn value(&self) -> &crate::runtime::bridge::RuntimeBridgeHandle {
        &self.value
    }
}
impl CapabilityAbiCapabilityGuardHandle {
    #[cfg(not(feature = "metrics"))]
    pub(super) fn ok(&self) -> bool {
        self.ok
    }
    #[cfg(not(feature = "metrics"))]
    pub(super) fn actual_stage(&self) -> crate::stage::StageId {
        self.actual_stage
    }
    #[cfg(all(test, not(feature = "metrics")))]
    pub(super) fn error(&self) -> &Option<String> {
        &self.error
    }
    #[cfg(all(test, not(feature = "metrics")))]
    pub(super) fn capability(&self) -> &'static str {
        self.capability
    }
    #[cfg(all(test, not(feature = "metrics")))]
    pub(super) fn requirement(&self) -> crate::stage::StageRequirement {
        self.requirement
    }
}

#[cfg(test)]
mod runtime_bridge_boundary_tests {
    use super::*;
    use crate::collections_set_abi::runtime_set_values;
    use crate::{
        dec_ref, p50_errors_record_fields, reml_is_ctor_tag, reml_unbox_bool,
        runtime_collect_ptr_list,
    };
    fn strings(values: &[*mut c_void]) -> Vec<String> {
        values
            .iter()
            .map(|value| capability_abi_string_from_ptr(*value).unwrap())
            .collect()
    }
    #[test]
    fn descriptor_keeps_public_field_order_audit_sets_and_list_parent_ownership() {
        let mut descriptor = crate::runtime::bridge::RuntimeBridgeDescriptor::new(
            "cmr.bridge.record",
            crate::stage::StageId::Stable,
        )
        .with_required_capabilities(["cap.z", "cap.a"])
        .with_required_effects(["runtime"])
        .with_target_profiles(["native"]);
        descriptor.manifest_path = Some(std::path::PathBuf::from("/cmr/reml.toml"));
        descriptor.audit.audit_domain = "cmr.audit".into();
        descriptor.audit.mandatory_events = ["z.event".into(), "a.event".into()].into();
        descriptor.audit.requires_audit_effect = true;
        descriptor.audit.rollout_checklist = vec!["first".into(), "second".into()];
        let result = unsafe { runtime_box_public_bridge_descriptor(&descriptor) };
        unsafe {
            // Borrow the children while holding the public record and drop only the parent.
            let fields = p50_errors_record_fields(result, 8).unwrap();
            assert_eq!(
                capability_abi_string_from_ptr(fields[1]).as_deref(),
                Some("cmr.bridge.record")
            );
            assert_eq!(
                capability_abi_string_from_ptr(fields[2]).as_deref(),
                Some("/cmr/reml.toml")
            );
            assert!(fields[3].is_null());
            assert_eq!(
                strings(runtime_set_values(fields[4]).unwrap()),
                ["cap.a", "cap.z"]
            );
            assert_eq!(strings(runtime_set_values(fields[5]).unwrap()), ["runtime"]);
            assert!(reml_is_ctor_tag(fields[6], 2));
            assert_eq!(strings(runtime_set_values(fields[7]).unwrap()), ["native"]);
            let audit = p50_errors_record_fields(fields[0], 4).unwrap();
            assert_eq!(
                capability_abi_string_from_ptr(audit[0]).as_deref(),
                Some("cmr.audit")
            );
            assert_eq!(
                strings(runtime_set_values(audit[1]).unwrap()),
                ["a.event", "z.event"]
            );
            assert!(reml_unbox_bool(audit[2]));
            assert_eq!(
                strings(&runtime_collect_ptr_list(audit[3])),
                ["first", "second"]
            );
            dec_ref(result);
        }
        assert_eq!(descriptor.id, "cmr.bridge.record");
        assert_eq!(descriptor.required_capabilities, ["cap.z", "cap.a"]);
    }
    #[test]
    fn descriptor_rejects_nonpublic_stage_before_boxing() {
        let descriptor = crate::runtime::bridge::RuntimeBridgeDescriptor::new(
            "cmr.bridge.alpha",
            crate::stage::StageId::Alpha,
        );
        assert!(unsafe { runtime_box_public_bridge_descriptor(&descriptor) }.is_null());
        assert!(bridge_abi_bridge_id_from_ptr(std::ptr::null_mut()).is_none());
    }
}
