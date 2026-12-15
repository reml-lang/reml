//! Opaque handles and shared ownership ABI for inspection and platform information.
#[cfg(not(feature = "metrics"))]
mod observations;
#[cfg(not(feature = "metrics"))]
pub(crate) use observations::record_observed_diagnostic;
#[cfg(all(test, not(feature = "metrics")))]
pub(crate) use observations::GATE14_DIAGNOSTIC_EMITS;
#[cfg(not(feature = "metrics"))]
pub use observations::{
    reml_rt_test_build_inspect_diagnostic_v1, reml_rt_test_emit_inspect_audit_v1,
    reml_rt_test_emit_inspect_diagnostic_v1, reml_runtime_inspect_build_payload_diagnostic,
    reml_runtime_inspect_emit_payload_audit, reml_runtime_inspect_emitted_audit_event,
    reml_runtime_inspect_emitted_diagnostic_code, reml_runtime_inspect_emitted_guard_delta,
    reml_runtime_inspect_last_audit_event, reml_runtime_inspect_last_diagnostic_code,
    reml_runtime_inspect_last_guard_delta, reml_runtime_inspect_observed_audit_event,
    reml_runtime_inspect_observed_diagnostic_code, reml_runtime_inspect_observed_guard_delta,
};

mod payload;
pub use payload::{
    reml_rt_test_audit_metadata_v1, reml_rt_test_inspect_audit_event_v1,
    reml_rt_test_inspect_limits_hint_v1, reml_rt_test_inspect_registry_code_v1,
    reml_rt_test_inspect_scope_sample_v1, reml_rt_test_public_inspect_scope_sample_v1,
    reml_runtime_inspect_audit_event, reml_runtime_inspect_bridge_descriptor,
    reml_runtime_inspect_bridge_id, reml_runtime_inspect_capability_id,
    reml_runtime_inspect_contract_seed, reml_runtime_inspect_limits_hint,
    reml_runtime_inspect_payload_audit_event, reml_runtime_inspect_payload_code,
    reml_runtime_inspect_payload_hint, reml_runtime_inspect_registry_code,
    reml_runtime_inspect_requirement_set, reml_runtime_inspect_stage_requirement,
};

use super::reml_foreign_owner_new;
use std::{ffi::c_void, sync::Arc};

/// Minimal opaque handle for the Gate 6 canonical import smoke test.
#[repr(C)]
#[derive(Debug)]
pub(super) struct InspectAbiHandleHeader {
    pub(super) tag: InspectAbiHandleTag,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum InspectAbiHandleTag {
    PlatformInfo = 1,
    ExecutionMetricsScope = 3,
    MetricsRegistry = 4,
    ResolvedLimits = 5,
}

#[repr(C)]
#[derive(Debug)]
pub(super) struct InspectAbiPlatformInfoHandle {
    pub(super) header: InspectAbiHandleHeader,
    pub(super) value: crate::system::env::PlatformInfo,
}

#[repr(C)]
#[derive(Debug)]
pub(super) struct InspectAbiExecutionMetricsScopeHandle {
    pub(super) header: InspectAbiHandleHeader,
    pub(super) value: crate::runtime::api::ExecutionMetricsScopeView,
}

#[repr(C)]
#[derive(Debug)]
pub(super) struct InspectAbiMetricsRegistryHandle {
    pub(super) header: InspectAbiHandleHeader,
    pub(super) value: crate::runtime::api::ExecutionMetricsRegistryView,
}

unsafe extern "C" fn release_inspect_metrics_registry_owner(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut InspectAbiMetricsRegistryHandle) });
    }
}

pub(super) fn runtime_box_inspect_metrics_registry(
    value: crate::runtime::api::ExecutionMetricsRegistryView,
) -> *mut c_void {
    let payload = Box::into_raw(Box::new(InspectAbiMetricsRegistryHandle {
        header: InspectAbiHandleHeader {
            tag: InspectAbiHandleTag::MetricsRegistry,
        },
        value,
    }));
    unsafe {
        reml_foreign_owner_new(
            payload.cast(),
            release_inspect_metrics_registry_owner as *mut c_void,
        )
    }
}

#[repr(C)]
#[derive(Debug)]
pub(super) struct InspectAbiResolvedLimitsHandle {
    pub(super) header: InspectAbiHandleHeader,
    pub(super) value: crate::runtime::api::ExecutionMetricsResolvedLimitsView,
}

#[export_name = "reml_std_platform_system_env_platform_info"]
pub extern "C" fn reml_runtime_platform_info() -> *mut c_void {
    let handle = InspectAbiPlatformInfoHandle {
        header: InspectAbiHandleHeader {
            tag: InspectAbiHandleTag::PlatformInfo,
        },
        value: crate::runtime::api::platform_info(),
    };
    Arc::into_raw(Arc::new(handle)) as *mut c_void
}

#[export_name = "reml_std_platform_system_env_platform_info_retain_v1"]
/// Adds an owner for the shared `PlatformInfo` snapshot.
///
/// # Safety
///
/// `info` must be null or a live `PlatformInfo` Arc handle returned by this runtime.
pub unsafe extern "C" fn reml_runtime_platform_info_retain(info: *mut c_void) {
    if !info.is_null() {
        unsafe { Arc::increment_strong_count(info as *const InspectAbiPlatformInfoHandle) };
    }
}

#[export_name = "reml_std_platform_system_env_platform_info_release_v1"]
/// Releases one owner for the shared `PlatformInfo` snapshot.
///
/// # Safety
///
/// `info` must be null or a live `PlatformInfo` Arc handle with the corresponding owner.
pub unsafe extern "C" fn reml_runtime_platform_info_release(info: *mut c_void) {
    if !info.is_null() {
        unsafe { Arc::decrement_strong_count(info as *const InspectAbiPlatformInfoHandle) };
    }
}

use super::{
    dec_ref, inc_ref, p50_errors_record_fields, reml_get_type_tag, reml_record_from,
    runtime_build_ptr_list_payload, runtime_collect_ptr_list, REML_TAG_ARRAY,
    REML_TAG_FOREIGN_OWNER, REML_TAG_LIST, REML_TAG_STRING,
};

fn inspect_abi_scope_view_from_ptr(
    value: *mut c_void,
) -> Option<crate::runtime::api::ExecutionMetricsScopeView> {
    if value.is_null() {
        return None;
    }
    let header = unsafe { &*(value as *const InspectAbiHandleHeader) };
    match header.tag {
        InspectAbiHandleTag::ExecutionMetricsScope => {
            let scope_handle = unsafe { &*(value as *const InspectAbiExecutionMetricsScopeHandle) };
            Some(scope_handle.value.clone())
        }
        _ => None,
    }
}

fn inspect_abi_scope_view_or_root(
    value: *mut c_void,
) -> crate::runtime::api::ExecutionMetricsScopeView {
    inspect_abi_scope_view_from_ptr(value)
        .unwrap_or_else(crate::runtime::api::execution_metrics_root_scope)
}

#[export_name = "reml_std_system_inspect_execution_scope"]
pub extern "C" fn reml_runtime_execution_scope(
    execution_id: *mut c_void,
    pipeline_id: *mut c_void,
    node_path: *mut c_void,
    plan: *mut c_void,
    limits: *mut c_void,
) -> *mut c_void {
    boxed_scope_view(crate::runtime::api::execution_scope_view(
        !execution_id.is_null(),
        !pipeline_id.is_null(),
        !node_path.is_null(),
        !plan.is_null(),
        !limits.is_null(),
    ))
}

#[export_name = "reml_std_system_inspect_execution_metrics_sub_scope"]
pub extern "C" fn reml_runtime_execution_metrics_sub_scope(
    scope: *mut c_void,
    path: *mut c_void,
) -> *mut c_void {
    if let Some(fields) = unsafe { p50_errors_record_fields(scope, 6) } {
        return append_public_scope_path(fields, path);
    }
    let scope_view = inspect_abi_scope_view_from_ptr(scope);
    if !scope.is_null() && scope_view.is_none() {
        return std::ptr::null_mut();
    }
    boxed_scope_view(crate::runtime::api::execution_metrics_sub_scope(
        scope_view.as_ref(),
    ))
}

#[export_name = "reml_std_system_inspect_execution_metrics_registry"]
pub extern "C" fn reml_runtime_execution_metrics_registry(scope: *mut c_void) -> *mut c_void {
    if let Some(fields) = unsafe { p50_errors_record_fields(scope, 6) } {
        let registry = fields[0];
        if registry.is_null() || unsafe { reml_get_type_tag(registry) } != REML_TAG_FOREIGN_OWNER {
            return std::ptr::null_mut();
        }
        unsafe { inc_ref(registry) };
        return registry;
    }
    if !scope.is_null() && inspect_abi_scope_view_from_ptr(scope).is_none() {
        return std::ptr::null_mut();
    }
    let scope_view = inspect_abi_scope_view_or_root(scope);
    runtime_box_inspect_metrics_registry(crate::runtime::api::execution_metrics_registry(
        &scope_view,
    ))
}

/// Adds an owner for the read-only `MetricsRegistry` handle.
///
/// # Safety
///
/// `registry` must be a live handle returned by the registry accessor or this retain operation.
#[export_name = "reml_std_system_inspect_metrics_registry_retain_v1"]
pub unsafe extern "C" fn reml_runtime_metrics_registry_retain(registry: *mut c_void) {
    if !registry.is_null() {
        unsafe { inc_ref(registry) };
    }
}

/// Releases one owner for the read-only `MetricsRegistry` handle.
///
/// # Safety
///
/// `registry` must hold an unreleased owner.
#[export_name = "reml_std_system_inspect_metrics_registry_release_v1"]
pub unsafe extern "C" fn reml_runtime_metrics_registry_release(registry: *mut c_void) {
    if !registry.is_null() {
        unsafe { dec_ref(registry) };
    }
}

#[export_name = "reml_std_system_inspect_execution_metrics_resolved_limits"]
pub extern "C" fn reml_runtime_execution_metrics_resolved_limits(
    scope: *mut c_void,
) -> *mut c_void {
    if let Some(fields) = unsafe { p50_errors_record_fields(scope, 6) } {
        let limits = fields[4];
        if unsafe { p50_errors_record_fields(limits, 3) }.is_none() {
            return std::ptr::null_mut();
        }
        unsafe { inc_ref(limits) };
        return limits;
    }
    if !scope.is_null() && inspect_abi_scope_view_from_ptr(scope).is_none() {
        return std::ptr::null_mut();
    }
    let scope_view = inspect_abi_scope_view_or_root(scope);
    let handle = InspectAbiResolvedLimitsHandle {
        header: InspectAbiHandleHeader {
            tag: InspectAbiHandleTag::ResolvedLimits,
        },
        value: crate::runtime::api::execution_metrics_resolved_limits(&scope_view),
    };
    Box::into_raw(Box::new(handle)) as *mut c_void
}

#[export_name = "reml_std_system_inspect_scope_from_execution_scope"]
pub extern "C" fn reml_runtime_inspect_scope_from_execution_scope(
    scope_result: *mut c_void,
) -> *mut c_void {
    boxed_scope_view(inspect_abi_scope_view_or_root(scope_result))
}

/// Moves the read-only view into its unique box owner.
fn boxed_scope_view(value: crate::runtime::api::ExecutionMetricsScopeView) -> *mut c_void {
    let handle = InspectAbiExecutionMetricsScopeHandle {
        header: InspectAbiHandleHeader {
            tag: InspectAbiHandleTag::ExecutionMetricsScope,
        },
        value,
    };
    Box::into_raw(Box::new(handle)) as *mut c_void
}

/// Preserves the lookup order of the two tags and collects borrowed path elements.
fn joined_scope_path(node_path: *mut c_void, path: *mut c_void) -> Option<Vec<*mut c_void>> {
    let node_path_is_list = node_path.is_null()
        || matches!(
            unsafe { reml_get_type_tag(node_path) },
            REML_TAG_LIST | REML_TAG_ARRAY
        );
    let path_is_list = path.is_null()
        || matches!(
            unsafe { reml_get_type_tag(path) },
            REML_TAG_LIST | REML_TAG_ARRAY
        );
    if !node_path_is_list || !path_is_list {
        return None;
    }
    let mut segments = unsafe { runtime_collect_ptr_list(node_path) };
    let extra = unsafe { runtime_collect_ptr_list(path) };
    if segments.iter().chain(extra.iter()).any(|segment| {
        (*segment).is_null() || unsafe { reml_get_type_tag(*segment) } != REML_TAG_STRING
    }) {
        return None;
    }
    segments.extend(extra);
    Some(segments)
}

/// Moves the existing field vector and releases the temporary path owner once after attaching it.
fn append_public_scope_path(mut fields: Vec<*mut c_void>, path: *mut c_void) -> *mut c_void {
    let Some(segments) = joined_scope_path(fields[3], path) else {
        return std::ptr::null_mut();
    };
    let appended = unsafe { runtime_build_ptr_list_payload(&segments) };
    fields[3] = appended;
    let nested = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    if !appended.is_null() {
        unsafe { dec_ref(appended) };
    }
    nested
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{runtime_box_string, List_u002Eempty, List_u002Epush_back};

    #[test]
    fn inspect_scope_returns_null_for_invalid_fields_and_opaque_kinds() {
        unsafe {
            let invalid = runtime_box_string("invalid");
            for index in [0, 3, 4] {
                let mut fields = [std::ptr::null_mut(); 6];
                fields[index] = invalid;
                let scope = reml_record_from(6, fields.as_mut_ptr());
                let rejected = match index {
                    0 => reml_runtime_execution_metrics_registry(scope),
                    3 => reml_runtime_execution_metrics_sub_scope(scope, std::ptr::null_mut()),
                    4 => reml_runtime_execution_metrics_resolved_limits(scope),
                    _ => unreachable!(),
                };
                assert!(rejected.is_null(), "field={index}");
                dec_ref(scope);
            }
            let mut fields = [std::ptr::null_mut(); 6];
            let scope = reml_record_from(6, fields.as_mut_ptr());
            assert!(reml_runtime_execution_metrics_sub_scope(scope, invalid).is_null());
            let non_string = crate::reml_box_i64(1);
            let path = List_u002Epush_back(List_u002Eempty(), non_string);
            dec_ref(non_string);
            assert!(reml_runtime_execution_metrics_sub_scope(scope, path).is_null());
            dec_ref(path);
            dec_ref(scope);
            dec_ref(invalid);

            let platform = reml_runtime_platform_info();
            assert!(
                reml_runtime_execution_metrics_sub_scope(platform, std::ptr::null_mut()).is_null()
            );
            assert!(reml_runtime_execution_metrics_registry(platform).is_null());
            assert!(reml_runtime_execution_metrics_resolved_limits(platform).is_null());
            reml_runtime_platform_info_release(platform);
        }
    }
}
