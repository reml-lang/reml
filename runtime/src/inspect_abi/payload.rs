//! Pure inspection payload formatting, contract selection, and ABI boxing.
#[cfg(test)]
use super::InspectAbiExecutionMetricsScopeHandle;
use super::{inspect_abi_scope_view_or_root, runtime_box_inspect_metrics_registry};
use crate::capability_abi_decode::{
    capability_abi_capability_from_ptr, capability_abi_requirement_from_ptr,
    capability_abi_string_from_ptr, gate_box_string,
};
use crate::contract_handle_abi::ContractAbiRequirementSetHandle;
use crate::{
    dec_ref, reml_record_from, runtime_box_string, List_u002Eempty, List_u002Epush_back,
    Map_u002Eempty_map,
};
use std::ffi::c_void;

#[no_mangle]
pub extern "C" fn reml_rt_test_inspect_scope_sample_v1(
    input_mask: i64,
    node_path_segments: i64,
) -> *mut c_void {
    let root = crate::runtime::api::execution_scope_view(
        input_mask & 0b00001 != 0,
        input_mask & 0b00010 != 0,
        input_mask & 0b00100 != 0,
        input_mask & 0b01000 != 0,
        input_mask & 0b10000 != 0,
    );
    let nested_scope_count = usize::try_from(node_path_segments.max(0))
        .unwrap_or(0)
        .saturating_div(2)
        .max(1);
    let mut current = root;
    for _ in 0..nested_scope_count {
        current = crate::runtime::api::execution_metrics_sub_scope(Some(&current));
    }
    super::boxed_scope_view(current)
}

/// Six-field `ExecutionMetricsScope` fixture for P50 public record ABI smoke tests.
#[no_mangle]
pub extern "C" fn reml_rt_test_public_inspect_scope_sample_v1(
    input_mask: i64,
    node_path_segments: i64,
) -> *mut c_void {
    unsafe {
        let root = crate::runtime::api::execution_metrics_root_scope();
        let registry = runtime_box_inspect_metrics_registry(
            crate::runtime::api::execution_metrics_registry(&root),
        );
        let execution = runtime_box_string(if input_mask & 0b00001 != 0 {
            "execution.test"
        } else {
            ""
        });
        let pipeline = runtime_box_string(if input_mask & 0b00010 != 0 {
            "pipeline.test"
        } else {
            ""
        });
        let node_path = sample_node_path(node_path_segments);
        let limits = sample_limits();
        sample_scope_record(registry, execution, pipeline, node_path, limits)
    }
}

fn inspect_payload_parts(scope: *mut c_void) -> (String, String, String) {
    let scope_view = inspect_abi_scope_view_or_root(scope);
    let registry = crate::runtime::api::execution_metrics_registry(&scope_view);
    let limits = crate::runtime::api::execution_metrics_resolved_limits(&scope_view);
    format_payload_parts(
        scope_view.depth,
        registry.descriptor_count,
        registry.runtime_capability_count,
        &limits.digest,
        limits.scope_depth,
        limits.runtime_capability_count,
    )
}

fn inspect_contract_requirement(scope: *mut c_void) -> crate::capability::CapabilityRequirement {
    let scope_view = inspect_abi_scope_view_or_root(scope);
    let capability_ptr = reml_runtime_inspect_capability_id(scope);
    let capability = capability_abi_capability_from_ptr(capability_ptr);
    let stage_ptr = reml_runtime_inspect_stage_requirement(scope);
    let stage = capability_abi_requirement_from_ptr(stage_ptr);
    let declared_effects = contract_effects(capability, scope_view.has_limits, scope_view.depth);
    crate::capability::CapabilityRequirement::new(
        capability,
        stage,
        declared_effects,
        Some(crate::capability::CapabilityContractSpan::new(1, 16)),
    )
}

#[export_name = "reml_std_system_inspect_registry_code"]
pub extern "C" fn reml_runtime_inspect_registry_code(scope: *mut c_void) -> *mut c_void {
    let (code, _, _) = inspect_payload_parts(scope);
    unsafe { gate_box_string(&code) }
}

#[export_name = "reml_std_system_inspect_limits_hint"]
pub extern "C" fn reml_runtime_inspect_limits_hint(scope: *mut c_void) -> *mut c_void {
    let (_, hint, _) = inspect_payload_parts(scope);
    unsafe { gate_box_string(&hint) }
}

#[export_name = "reml_std_system_inspect_audit_event"]
pub extern "C" fn reml_runtime_inspect_audit_event(scope: *mut c_void) -> *mut c_void {
    let (_, _, event) = inspect_payload_parts(scope);
    unsafe { gate_box_string(&event) }
}

#[export_name = "reml_std_system_inspect_payload_code"]
pub extern "C" fn reml_runtime_inspect_payload_code(scope: *mut c_void) -> *mut c_void {
    reml_runtime_inspect_registry_code(scope)
}

#[export_name = "reml_std_system_inspect_payload_hint"]
pub extern "C" fn reml_runtime_inspect_payload_hint(scope: *mut c_void) -> *mut c_void {
    reml_runtime_inspect_limits_hint(scope)
}

#[export_name = "reml_std_system_inspect_payload_audit_event"]
pub extern "C" fn reml_runtime_inspect_payload_audit_event(scope: *mut c_void) -> *mut c_void {
    reml_runtime_inspect_audit_event(scope)
}

#[export_name = "reml_std_system_inspect_capability_id"]
pub extern "C" fn reml_runtime_inspect_capability_id(scope: *mut c_void) -> *mut c_void {
    let scope_view = inspect_abi_scope_view_or_root(scope);
    let capability =
        capability_for_scope(scope_view.runtime_capability_count, scope_view.has_limits);
    unsafe { gate_box_string(capability) }
}

#[export_name = "reml_std_system_inspect_stage_requirement"]
pub extern "C" fn reml_runtime_inspect_stage_requirement(scope: *mut c_void) -> *mut c_void {
    let scope_view = inspect_abi_scope_view_or_root(scope);
    let requirement = stage_for_scope(scope_view.has_limits, scope_view.depth);
    unsafe { gate_box_string(requirement) }
}

#[export_name = "reml_std_system_inspect_contract_seed"]
pub extern "C" fn reml_runtime_inspect_contract_seed(scope: *mut c_void) -> i64 {
    let scope_view = inspect_abi_scope_view_or_root(scope);
    contract_seed(
        scope_view.runtime_capability_count,
        scope_view.has_limits,
        scope_view.depth,
    )
}

#[export_name = "reml_std_system_inspect_bridge_descriptor"]
pub extern "C" fn reml_runtime_inspect_bridge_descriptor(scope: *mut c_void) -> *mut c_void {
    reml_runtime_inspect_registry_code(scope)
}

#[export_name = "reml_std_system_inspect_bridge_id"]
pub extern "C" fn reml_runtime_inspect_bridge_id(scope: *mut c_void) -> *mut c_void {
    reml_runtime_inspect_registry_code(scope)
}

#[export_name = "reml_std_system_inspect_requirement_set"]
pub extern "C" fn reml_runtime_inspect_requirement_set(scope: *mut c_void) -> *mut c_void {
    let seed = reml_runtime_inspect_contract_seed(scope);
    let scope_view = inspect_abi_scope_view_or_root(scope);
    let requirement = inspect_contract_requirement(scope);
    let manifest_path = format!(
        "inspect://inspect_bridge_contract/depth-{}/caps-{}",
        scope_view.depth, scope_view.runtime_capability_count
    );
    let contract = crate::capability::CapabilityRequirementSet::new(vec![requirement])
        .with_manifest_path(manifest_path);
    Box::into_raw(Box::new(ContractAbiRequirementSetHandle { seed, contract })) as *mut c_void
}

#[no_mangle]
pub extern "C" fn reml_rt_test_inspect_registry_code_v1(scope: *mut c_void) -> *mut c_void {
    let code_ptr = reml_runtime_inspect_registry_code(scope);
    let code =
        capability_abi_string_from_ptr(code_ptr).unwrap_or_else(|| "inspect.registry".into());
    let code = format!("inspect_payload.{code}");
    unsafe { gate_box_string(&code) }
}

#[no_mangle]
pub extern "C" fn reml_rt_test_inspect_limits_hint_v1(scope: *mut c_void) -> *mut c_void {
    reml_runtime_inspect_limits_hint(scope)
}

#[no_mangle]
pub extern "C" fn reml_rt_test_inspect_audit_event_v1(scope: *mut c_void) -> *mut c_void {
    let event_ptr = reml_runtime_inspect_audit_event(scope);
    let event = capability_abi_string_from_ptr(event_ptr).unwrap_or_else(|| "inspect.audit".into());
    let event = format!("inspect_payload.{event}");
    unsafe { gate_box_string(&event) }
}

/// Borrows the required scalars and digest, preserving the three-format order independently of the host and ABI.
fn format_payload_parts(
    depth: usize,
    descriptor_count: usize,
    registry_capabilities: usize,
    digest: &str,
    limits_depth: usize,
    limits_capabilities: usize,
) -> (String, String, String) {
    let code = format!(
        "inspect.registry.d{}-r{}-c{}",
        depth, descriptor_count, registry_capabilities
    );
    let hint = format!(
        "inspect digest={} scope_depth={} runtime_caps={}",
        digest, limits_depth, limits_capabilities
    );
    let event = format!(
        "inspect.audit.depth{}.desc{}.caps{}.digest.{}",
        depth, descriptor_count, registry_capabilities, digest
    );
    (code, hint, event)
}

fn contract_effects(capability: &str, has_limits: bool, depth: usize) -> Vec<&'static str> {
    if capability == "memory.buffered_io" {
        if has_limits {
            vec!["io.buffered", "runtime", "memory", "inspect.limits"]
        } else {
            vec!["io.buffered", "runtime", "memory"]
        }
    } else if has_limits || depth >= 2 {
        vec!["io.async", "runtime", "async", "inspect.metrics"]
    } else {
        vec!["io.async", "runtime", "async"]
    }
}

fn capability_for_scope(capabilities: usize, has_limits: bool) -> &'static str {
    if capabilities > 0 || has_limits {
        "memory.buffered_io"
    } else {
        "runtime.async"
    }
}

fn stage_for_scope(has_limits: bool, depth: usize) -> &'static str {
    if has_limits || depth >= 2 {
        "at_least:stable"
    } else {
        "at_least:beta"
    }
}

fn contract_seed(capabilities: usize, has_limits: bool, depth: usize) -> i64 {
    if has_limits && capabilities > 0 {
        20
    } else if has_limits || depth >= 2 {
        18
    } else {
        10
    }
}

unsafe fn sample_node_path(node_path_segments: i64) -> *mut c_void {
    let mut node_path = List_u002Eempty();
    for index in 0..node_path_segments.max(0) {
        let segment = runtime_box_string(&format!("segment-{index}"));
        let next = List_u002Epush_back(node_path, segment);
        if !node_path.is_null() {
            dec_ref(node_path);
        }
        dec_ref(segment);
        node_path = next;
    }
    node_path
}

unsafe fn sample_limits() -> *mut c_void {
    let annotations = Map_u002Eempty_map();
    let mut limit_fields = [std::ptr::null_mut(), std::ptr::null_mut(), annotations];
    let limits = reml_record_from(limit_fields.len() as i64, limit_fields.as_mut_ptr());
    if !annotations.is_null() {
        dec_ref(annotations);
    }
    limits
}

unsafe fn sample_scope_record(
    registry: *mut c_void,
    execution: *mut c_void,
    pipeline: *mut c_void,
    node_path: *mut c_void,
    limits: *mut c_void,
) -> *mut c_void {
    let mut fields = [
        registry,
        execution,
        pipeline,
        node_path,
        limits,
        std::ptr::null_mut(),
    ];
    let scope = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
    for value in [registry, execution, pipeline, node_path, limits] {
        if !value.is_null() {
            dec_ref(value);
        }
    }
    scope
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspect_payload_preserves_capability_stage_and_effect_boundaries() {
        let mut actual = Vec::new();
        for depth in [0, 1, 2] {
            for capabilities in [0, 1] {
                for has_limits in [false, true] {
                    let mut view = crate::runtime::api::execution_metrics_root_scope();
                    view.depth = depth;
                    view.runtime_capability_count = capabilities;
                    view.has_limits = has_limits;
                    let scope = super::super::boxed_scope_view(view);
                    let capability_ptr = reml_runtime_inspect_capability_id(scope);
                    let stage_ptr = reml_runtime_inspect_stage_requirement(scope);
                    let capability = capability_abi_string_from_ptr(capability_ptr).unwrap();
                    let stage = capability_abi_string_from_ptr(stage_ptr).unwrap();
                    let seed = reml_runtime_inspect_contract_seed(scope);
                    let requirement = inspect_contract_requirement(scope);
                    actual.push(serde_json::json!({"depth":depth,"capabilities":capabilities,"has_limits":has_limits,"capability":capability,"stage":stage,"seed":seed,"requirement":format!("{requirement:?}")}));
                    unsafe {
                        dec_ref(capability_ptr);
                        dec_ref(stage_ptr);
                        drop(Box::from_raw(
                            scope as *mut InspectAbiExecutionMetricsScopeHandle,
                        ));
                    }
                }
            }
        }
        let expected: Vec<serde_json::Value> = serde_json::from_str(include_str!(
            "../../tests/fixtures/inspect_payload_policy.json"
        ))
        .unwrap();
        assert_eq!(actual.len(), 12);
        assert_eq!(actual, expected);
    }
}

#[no_mangle]
pub extern "C" fn reml_rt_test_audit_metadata_v1() -> *mut c_void {
    unsafe {
        let mut map = Map_u002Eempty_map();
        let key = audit_fixture_string("audit.id");
        let value = audit_fixture_string("diag-audit-1");
        map = crate::runtime_map_insert_owned_local(map, key, value);
        map
    }
}

// Box the static text as a native string through the same borrowed ABI input.
unsafe fn audit_fixture_string(value: &'static str) -> *mut c_void {
    crate::reml_box_string(crate::parse::ffi::reml_string_t {
        data: value.as_ptr(),
        length: value.len() as i64,
    })
}

#[cfg(test)]
mod audit_metadata_fixture_boundary_tests {
    use super::*;
    use crate::{inc_ref, reml_get_type_tag, REML_TAG_MAP};

    #[test]
    fn fixed_metadata_parent_owns_native_strings_and_snapshot_is_independent() {
        unsafe {
            let metadata = reml_rt_test_audit_metadata_v1();
            assert_eq!(reml_get_type_tag(metadata), REML_TAG_MAP);
            let snapshot = crate::net_http_abi::decode_string_map(metadata).unwrap();
            assert_eq!(snapshot.len(), 1);
            assert_eq!(
                snapshot.get("audit.id").map(String::as_str),
                Some("diag-audit-1")
            );
            inc_ref(metadata);
            dec_ref(metadata);
            assert_eq!(
                crate::net_http_abi::decode_string_map(metadata).unwrap(),
                snapshot
            );
            dec_ref(metadata);
            assert_eq!(
                snapshot.get("audit.id").map(String::as_str),
                Some("diag-audit-1")
            );
        }
    }
}
