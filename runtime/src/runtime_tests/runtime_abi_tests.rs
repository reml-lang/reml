use super::{
    dec_ref, reml_is_ctor_tag, reml_rt_test_build_inspect_diagnostic_v1,
    reml_rt_test_emit_inspect_audit_v1, reml_rt_test_emit_inspect_diagnostic_v1,
    reml_rt_test_inspect_audit_event_v1, reml_rt_test_inspect_limits_hint_v1,
    reml_rt_test_inspect_registry_code_v1, reml_rt_test_inspect_scope_sample_v1,
    reml_rt_test_requirement_set_sample_v1, reml_runtime_acquire_bridge,
    reml_runtime_describe_bridge, reml_runtime_diag_add_hint, reml_runtime_diag_attach_audit,
    reml_runtime_diag_builder, reml_runtime_diag_finish, reml_runtime_diag_with_code,
    reml_runtime_diagnostics_builder_checked_v1, reml_runtime_diagnostics_finish_checked_v1,
    reml_runtime_diagnostics_release_v1, reml_runtime_execution_metrics_registry,
    reml_runtime_execution_metrics_resolved_limits, reml_runtime_execution_metrics_sub_scope,
    reml_runtime_execution_scope, reml_runtime_inspect_bridge_descriptor,
    reml_runtime_inspect_bridge_id, reml_runtime_inspect_build_payload_diagnostic,
    reml_runtime_inspect_capability_id, reml_runtime_inspect_contract_seed,
    reml_runtime_inspect_emit_payload_audit, reml_runtime_inspect_emitted_audit_event,
    reml_runtime_inspect_emitted_diagnostic_code, reml_runtime_inspect_emitted_guard_delta,
    reml_runtime_inspect_last_audit_event, reml_runtime_inspect_last_diagnostic_code,
    reml_runtime_inspect_last_guard_delta, reml_runtime_inspect_observed_audit_event,
    reml_runtime_inspect_observed_diagnostic_code, reml_runtime_inspect_observed_guard_delta,
    reml_runtime_inspect_payload_audit_event, reml_runtime_inspect_payload_code,
    reml_runtime_inspect_payload_hint, reml_runtime_inspect_requirement_set,
    reml_runtime_inspect_scope_from_execution_scope, reml_runtime_inspect_stage_requirement,
    reml_runtime_list_singleton, reml_runtime_platform_info, reml_runtime_platform_info_release,
    reml_runtime_platform_info_retain, reml_runtime_register_bridge,
    reml_runtime_runtime_capabilities, reml_runtime_verify_capability,
    reml_runtime_verify_capability_stage, reml_runtime_verify_requirement_set,
    reml_std_collections_set_release, reml_std_collections_set_retain, reml_tuple_get,
    runtime_box_string, take_runtime_abi_diagnostics, ContractAbiListHandle,
    ContractAbiRequirementSetHandle, InspectAbiExecutionMetricsScopeHandle,
    InspectAbiMetricsRegistryHandle, InspectAbiPlatformInfoHandle, InspectAbiResolvedLimitsHandle,
    RuntimeAbiString, GATE14_DIAGNOSTIC_EMITS, RESULT_TAG_ERR,
};
use crate::prelude::ensure::GuardDiagnostic;
use crate::runtime::bridge::RuntimeBridgeRegistry;
use crate::runtime_bridge_abi::{
    BridgeAbiBridgeHandle, BridgeAbiUnitResultHandle, CapabilityAbiCapabilityGuardHandle,
};
use serde_json::Value;
use std::ffi::c_void;
use std::fs;
use std::net::TcpListener;
use std::path::PathBuf;

static P50_ENCODE_SCHEMA_BUILD_CALL_COUNT: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(0);
static P50_ENCODE_QUALITY_CALLBACK_ORDER: std::sync::Mutex<Vec<i64>> =
    std::sync::Mutex::new(Vec::new());

unsafe extern "C" fn p50_encode_schema_build_callback(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    assert_eq!(argc, 1);
    assert!(!unsafe { *argv }.is_null());
    P50_ENCODE_SCHEMA_BUILD_CALL_COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    std::ptr::null_mut()
}

unsafe fn p50_encode_quality_callback_result(item: *mut c_void, rule_id: i64) -> *mut c_void {
    let value = unsafe { super::reml_unbox_i64(item) };
    P50_ENCODE_QUALITY_CALLBACK_ORDER
        .lock()
        .unwrap()
        .push(value * 10 + rule_id);
    if value >= 0 {
        return unsafe { super::reml_result_ok_payload(std::ptr::null_mut()) };
    }
    let code = if rule_id == 1 {
        "data.quality.warning"
    } else {
        "data.quality.critical"
    };
    let diagnostic = crate::prelude::ensure::GuardDiagnostic {
        code,
        domain: "data",
        severity: crate::prelude::ensure::DiagnosticSeverity::Error,
        message: format!("rule {rule_id} rejected {value}"),
        notes: Vec::new(),
        extensions: serde_json::Map::new(),
        audit_metadata: serde_json::Map::new(),
    };
    let diagnostic = unsafe { super::runtime_build_guard_diagnostic_payload(&diagnostic) };
    let violation = unsafe { super::runtime_owned_record(vec![diagnostic]) };
    // Transfer ownership of the payload to the Result constructor.
    unsafe { super::reml_result_err_payload(violation) }
}

unsafe extern "C" fn p50_encode_quality_warning_callback(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    assert_eq!(argc, 1);
    unsafe { p50_encode_quality_callback_result(*argv, 1) }
}

unsafe extern "C" fn p50_encode_quality_critical_callback(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    assert_eq!(argc, 1);
    unsafe { p50_encode_quality_callback_result(*argv, 2) }
}

#[test]
fn runtime_abi_default_checked_diagnostic_handle_lifecycle() {
    diagnostics::runtime_abi_default_checked_diagnostic_handle_lifecycle();
}

#[test]
fn runtime_abi_default_build_diag_shim_builds_guard_diagnostic() {
    diagnostics::runtime_abi_default_build_diag_shim_builds_guard_diagnostic();
}

#[test]
fn runtime_abi_attach_audit_shim_records_richer_audit_subset() {
    diagnostics::runtime_abi_attach_audit_shim_records_richer_audit_subset();
}

#[test]
fn inspect_abi_runtime_inspect_shims_return_semantic_handles() {
    inspect::inspect_abi_runtime_inspect_shims_return_semantic_handles();
}

#[test]
fn p50_system_inspect_record_adapter_preserves_identity_and_path() {
    inspect::p50_system_inspect_record_adapter_preserves_identity_and_path();
}

#[test]
fn p50_system_runtime_capability_name_returns_an_owned_string_alias() {
    inspect::p50_system_runtime_capability_name_returns_an_owned_string_alias();
}

#[test]
fn runtime_scope_execution_scope_shim_reflects_input_presence() {
    inspect::runtime_scope_execution_scope_shim_reflects_input_presence();
}

#[test]
fn bridge_abi_bridge_shims_roundtrip_registry_state() {
    bridge::bridge_abi_bridge_shims_roundtrip_registry_state();
}

#[test]
fn runtime_platform_capability_shims_use_public_set_and_fail_closed_inputs() {
    platform::runtime_platform_capability_shims_use_public_set_and_fail_closed_inputs();
}

#[test]
fn inspect_abi_platform_info_shim_returns_platform_handle() {
    platform::inspect_abi_platform_info_shim_returns_platform_handle();
}

#[test]
fn metadata_handles_are_shared_owners() {
    platform::metadata_handles_are_shared_owners();
}

#[test]
fn inspect_scope_scope_sample_returns_nested_metrics_scope() {
    inspect::inspect_scope_scope_sample_returns_nested_metrics_scope();
}

#[test]
fn inspect_payload_helpers_reflect_scope_metrics_in_payload_strings() {
    inspect::inspect_payload_helpers_reflect_scope_metrics_in_payload_strings();
}

#[test]
fn inspect_capability_helpers_decode_capability_and_requirement_from_scope() {
    inspect::inspect_capability_helpers_decode_capability_and_requirement_from_scope();
}

#[test]
fn inspect_contract_inspect_contract_seed_reflects_scope_view() {
    inspect::inspect_contract_inspect_contract_seed_reflects_scope_view();
}

#[test]
fn inspect_bridge_contract_inspect_bridge_and_contract_helpers_reflect_scope_view() {
    inspect::inspect_bridge_contract_inspect_bridge_and_contract_helpers_reflect_scope_view();
}

#[test]
fn failure_payload_inspect_payload_helpers_reflect_failure_scope_view() {
    diagnostics::failure_payload_inspect_payload_helpers_reflect_failure_scope_view();
}

#[test]
fn last_observation_last_emit_helpers_reflect_recorded_emit_result() {
    diagnostics::last_observation_last_emit_helpers_reflect_recorded_emit_result();
}

#[test]
fn observed_facade_observed_facade_helpers_preserve_payload_observation_flow() {
    diagnostics::observed_facade_observed_facade_helpers_preserve_payload_observation_flow();
}

#[test]
fn inspect_payload_runtime_helpers_build_payloads_from_scope() {
    inspect::inspect_payload_runtime_helpers_build_payloads_from_scope();
}

#[test]
fn inspect_diagnostic_build_diagnostic_returns_scope_aware_diagnostic() {
    diagnostics::inspect_diagnostic_build_diagnostic_returns_scope_aware_diagnostic();
}

#[test]
fn inspect_diagnostic_diag_emit_records_emitted_diagnostic() {
    diagnostics::inspect_diagnostic_diag_emit_records_emitted_diagnostic();
}

#[test]
fn capability_abi_verify_capability_shims_return_guard_handles() {
    capabilities::capability_abi_verify_capability_shims_return_guard_handles();
}

#[test]
fn contract_abi_verify_requirement_set_shim_succeeds_for_sample_contract() {
    capabilities::contract_abi_verify_requirement_set_shim_succeeds_for_sample_contract();
}

#[test]
fn contract_abi_list_singleton_returns_non_null_list_handle() {
    capabilities::contract_abi_list_singleton_returns_non_null_list_handle();
}

#[test]
fn contract_abi_contract_sample_returns_non_null_handle() {
    capabilities::contract_abi_contract_sample_returns_non_null_handle();
}

#[test]
fn contract_abi_verify_requirement_set_shim_reflects_input_contract() {
    capabilities::contract_abi_verify_requirement_set_shim_reflects_input_contract();
}

unsafe extern "C" {
    fn reml_box_string(value: crate::parse::ffi::reml_string_t) -> *mut c_void;
    fn reml_box_i64(value: i64) -> *mut c_void;
    fn reml_box_float(value: f64) -> *mut c_void;
    fn reml_box_bool(value: u8) -> *mut c_void;
    fn reml_closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
    fn reml_unbox_i64(value: *mut c_void) -> i64;
    fn reml_unbox_bool(value: *mut c_void) -> bool;
    fn reml_unbox_float(value: *mut c_void) -> f64;
    fn reml_record_from(field_count: i64, values: *mut *mut c_void) -> *mut c_void;
    fn reml_adt_new(tag: i32, payload: *mut c_void) -> *mut c_void;
    fn reml_array_from(field_count: i64, values: *mut *mut c_void) -> *mut c_void;
    fn reml_is_ctor_Ok(value: *mut c_void) -> bool;
    fn reml_is_ctor_Err(value: *mut c_void) -> bool;
    fn reml_ctor_payload_Ok(value: *mut c_void) -> *mut c_void;
    fn reml_ctor_payload_Err(value: *mut c_void) -> *mut c_void;
    fn Map_u002Eempty_map() -> *mut c_void;
    fn Schema_u002Eschema(
        name: crate::parse::ffi::reml_string_t,
        builder: *mut c_void,
    ) -> *mut c_void;
    fn Schema_u002Eidentity_patch() -> *mut c_void;
    fn Schema_u002Ecombine_patches(left: *mut c_void, right: *mut c_void) -> *mut c_void;
    fn Schema_u002Eset_required(
        field_name: crate::parse::ffi::reml_string_t,
        required: bool,
    ) -> *mut c_void;
    fn Schema_u002Ereplace_field_type(
        field_name: crate::parse::ffi::reml_string_t,
        next_type: crate::parse::ffi::reml_string_t,
    ) -> *mut c_void;
    fn Schema_u002Eset_description(
        field_name: crate::parse::ffi::reml_string_t,
        description: *mut c_void,
    ) -> *mut c_void;
    fn Schema_u002Ediff(old: *mut c_void, new: *mut c_void) -> *mut c_void;
    fn Schema_u002Eapply_patch(schema: *mut c_void, patch: *mut c_void) -> *mut c_void;
    fn Schema_u002Eplan(old: *mut c_void, new: *mut c_void) -> *mut c_void;
    fn Migration_u002Evalidate_migration(old: *mut c_void, new: *mut c_void) -> *mut c_void;
    fn Migration_u002Eestimate_migration_cost(plan: *mut c_void) -> *mut c_void;
    fn reml_std_db_migration_diff_to_table_v2(diff: *mut c_void) -> *mut c_void;
    fn Migration_u002Erender_summary(
        diff: *mut c_void,
        format: *mut c_void,
    ) -> crate::parse::ffi::reml_string_t;
    fn Migration_u002Everify_migration(
        old_data: crate::parse::ffi::reml_string_t,
        new_data: crate::parse::ffi::reml_string_t,
        schema: *mut c_void,
    ) -> *mut c_void;
    fn Migration_u002Ebackup_before_migration(
        schema: *mut c_void,
        data: crate::parse::ffi::reml_string_t,
        backup_path: *mut c_void,
    ) -> *mut c_void;
    fn Migration_u002Erollback_migration(backup: *mut c_void) -> *mut c_void;
    fn Manifest_u002Eload_manifest(path: *mut c_void) -> *mut c_void;
    fn Manifest_u002Evalidate_manifest(manifest: *mut c_void) -> *mut c_void;
    fn Manifest_u002Edeclared_effects(manifest: *mut c_void, dsl: *mut c_void) -> *mut c_void;
    fn Manifest_u002Eupdate_dsl_signature(
        manifest: *mut c_void,
        dsl: crate::parse::ffi::reml_string_t,
        signature: *mut c_void,
    ) -> *mut c_void;
    fn Manifest_u002Eiter_dsl(manifest: *mut c_void) -> *mut c_void;
    fn Config_u002Eload(path: *mut c_void, schema: *mut c_void) -> *mut c_void;
    fn Config_u002Evalidate(value: *mut c_void, schema: *mut c_void) -> *mut c_void;
    fn Config_u002Ecompare(
        old_value: *mut c_void,
        new_value: *mut c_void,
        schema: *mut c_void,
    ) -> *mut c_void;
    fn Config_u002Eapply_diff(value: *mut c_void, diff: *mut c_void) -> *mut c_void;
    fn Config_u002Eparse_yaml_stream(buffered_reader: *mut c_void) -> *mut c_void;
    fn Actor_u002Ecreate_channel(
        buffer_size: i64,
        codec: crate::parse::ffi::reml_string_t,
    ) -> *mut c_void;
    fn Actor_u002Esend(channel: *mut c_void, message: i64) -> *mut c_void;
    fn Actor_u002Ereceive(channel: *mut c_void) -> *mut c_void;
    fn Actor_u002Eclose_channel(channel: *mut c_void) -> *mut c_void;
    fn Actor_u002Echannel_metrics(
        scope: *mut c_void,
        channel: *mut c_void,
        channel_id: crate::parse::ffi::reml_string_t,
        opts: *mut c_void,
    ) -> *mut c_void;
    fn Actor_u002Esnapshot_channel_metrics(metrics: *mut c_void) -> *mut c_void;

    #[allow(dead_code)]
    fn Actor_u002Eask(actor: *mut c_void, message: i64, timeout_ms: *mut c_void) -> *mut c_void;
    fn Doc_u002Eextract(source: crate::parse::ffi::reml_string_t) -> *mut c_void;
    fn Doc_u002Erun_doctest(page: *mut c_void) -> *mut c_void;
    fn std_u002Eplatform_u002Emac_u002Ecocoa_u002Efoundation_u002Ensstring_utf16_len(
        value: crate::parse::ffi::reml_string_t,
    ) -> i64;

    fn Flags_u002Ebuilder() -> *mut c_void;
    fn CliBuilder_u002Eflag(
        builder: *mut c_void,
        name: crate::parse::ffi::reml_string_t,
        help: crate::parse::ffi::reml_string_t,
    ) -> *mut c_void;
    fn CliBuilder_u002Earg(
        builder: *mut c_void,
        name: crate::parse::ffi::reml_string_t,
        help: crate::parse::ffi::reml_string_t,
    ) -> *mut c_void;
    fn CliBuilder_u002Ecommand(
        builder: *mut c_void,
        name: crate::parse::ffi::reml_string_t,
        help: crate::parse::ffi::reml_string_t,
        spec: *mut c_void,
    ) -> *mut c_void;
    fn CliBuilder_u002Ebuild(builder: *mut c_void) -> *mut c_void;
    fn Flags_u002Eparse(spec: *mut c_void, argv: *mut c_void) -> *mut c_void;
    fn Flags_u002Eget_flag(values: *mut c_void, name: crate::parse::ffi::reml_string_t) -> bool;
    fn Flags_u002Eget_arg(
        values: *mut c_void,
        name: crate::parse::ffi::reml_string_t,
    ) -> *mut c_void;
}

#[repr(C)]
struct RemlMapEntry {
    key: usize,
    value: usize,
    next: *mut RemlMapEntry,
}

unsafe extern "C" {
    /// Key-ordered entry list of a map, built on first use.
    fn reml_map_entries(map: *mut c_void) -> *mut RemlMapEntry;
}

pub(super) fn boxed_string_value(text: &str) -> *mut c_void {
    unsafe {
        reml_box_string(crate::parse::ffi::reml_string_t {
            data: text.as_ptr(),
            length: text.len() as i64,
        })
    }
}

fn boxed_leaked_string_value(text: String) -> *mut c_void {
    let leaked: &'static str = Box::leak(text.into_boxed_str());
    boxed_string_value(leaked)
}

pub(super) fn build_client_config(timeout_ms: Option<i64>, max_redirects: i64) -> *mut c_void {
    build_client_config_with_headers(timeout_ms, max_redirects, unsafe { Map_u002Eempty_map() })
}

pub(super) fn build_client_config_with_headers(
    timeout_ms: Option<i64>,
    max_redirects: i64,
    default_headers: *mut c_void,
) -> *mut c_void {
    unsafe {
        let max_redirects = reml_box_i64(max_redirects);
        let timeout_ms = timeout_ms.map_or(std::ptr::null_mut(), |value| reml_box_i64(value));
        let mut fields = [timeout_ms, max_redirects, default_headers];
        let record = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        crate::dec_ref(default_headers);
        crate::dec_ref(max_redirects);
        if !timeout_ms.is_null() {
            crate::dec_ref(timeout_ms);
        }
        record
    }
}

pub(super) fn build_request_record(url: *mut c_void, body: &str) -> *mut c_void {
    build_request_record_with_method_and_headers(
        url,
        body,
        crate::net_http_abi::HttpMethodTag::Get,
        unsafe { Map_u002Eempty_map() },
    )
}

pub(super) fn build_request_record_with_headers(
    url: *mut c_void,
    body: &str,
    headers: *mut c_void,
) -> *mut c_void {
    build_request_record_with_method_and_headers(
        url,
        body,
        crate::net_http_abi::HttpMethodTag::Get,
        headers,
    )
}

pub(super) fn build_request_record_with_method_and_headers(
    url: *mut c_void,
    body: &str,
    method_tag: crate::net_http_abi::HttpMethodTag,
    headers: *mut c_void,
) -> *mut c_void {
    unsafe {
        let body = boxed_string_value(body);
        let method = reml_adt_new(method_tag as i32, std::ptr::null_mut());
        let mut fields = [method, url, headers, body];
        let record = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        crate::dec_ref(body);
        crate::dec_ref(headers);
        crate::dec_ref(method);
        record
    }
}

pub(super) fn build_string_map(entries: &[(&str, &str)]) -> *mut c_void {
    let mut map = unsafe { Map_u002Eempty_map() };
    for (key, value) in entries {
        let key = boxed_string_value(key);
        let value = boxed_string_value(value);
        map = unsafe { super::runtime_map_insert_owned_local(map, key, value) };
    }
    map
}

fn build_schema_value(name: &str) -> *mut c_void {
    unsafe {
        Schema_u002Eschema(
            crate::parse::ffi::reml_string_t {
                data: name.as_ptr(),
                length: name.len() as i64,
            },
            std::ptr::null_mut(),
        )
    }
}

fn boxed_path_value(text: &str) -> *mut c_void {
    boxed_string_value(text)
}

fn decode_schema_value(handle: *mut c_void) -> crate::data::Schema {
    let handle = unsafe { &*(handle as *const super::RuntimeSchemaHandle) };
    handle.value.clone()
}

#[test]
fn schema_and_patch_typed_arc_enforces_lifetimes_and_handle_types() {
    schema::schema_and_patch_typed_arc_enforces_lifetimes_and_handle_types();
}

pub(super) fn build_string_array(items: &[&str]) -> *mut c_void {
    let mut values = items
        .iter()
        .map(|value| boxed_string_value(value))
        .collect::<Vec<_>>();
    unsafe { reml_array_from(values.len() as i64, values.as_mut_ptr()) }
}

fn build_compiled_set_from_list(items: &[&str]) -> *mut c_void {
    unsafe {
        let ctor = reml_adt_new(2, std::ptr::null_mut());
        let method = super::reml_field_access(ctor, c"from_list".as_ptr());
        let values = build_string_array(items);
        let mut args = [values];
        super::reml_call(method, 1, args.as_mut_ptr())
    }
}

fn build_compiled_list_empty() -> *mut c_void {
    unsafe {
        let ctor = reml_adt_new(0, std::ptr::null_mut());
        let method = super::reml_field_access(ctor, c"empty".as_ptr());
        super::reml_call(method, 0, std::ptr::null_mut())
    }
}

fn build_output_format_markdown() -> *mut c_void {
    unsafe { reml_adt_new(1, std::ptr::null_mut()) }
}

fn build_compiled_manifest_signature_value() -> *mut c_void {
    unsafe {
        let name = boxed_string_value("export_dsl");
        let category = boxed_string_value("config");
        let allows_effects = build_compiled_set_from_list(&["config"]);
        let requires_capabilities = build_compiled_list_empty();
        let stage_bounds = std::ptr::null_mut();
        let extra = Map_u002Eempty_map();
        // Current backend lowering stores named record fields in lexicographic slot order.
        let mut fields = [
            allows_effects,
            category,
            extra,
            name,
            requires_capabilities,
            stage_bounds,
        ];
        reml_record_from(fields.len() as i64, fields.as_mut_ptr())
    }
}

fn build_runtime_config_value(
    name: &str,
    enabled: bool,
    timeout_seconds: Option<f64>,
    notes: Option<&str>,
) -> *mut c_void {
    unsafe {
        let port = reml_box_i64(8080);
        let name = boxed_string_value(name);
        let host = boxed_string_value("127.0.0.1");
        let enabled = reml_box_bool(if enabled { 1 } else { 0 });
        let tags = build_string_array(&["edge", "canary"]);
        let timeout = timeout_seconds.map_or(std::ptr::null_mut(), |value| reml_box_float(value));
        let notes = notes.map_or(std::ptr::null_mut(), boxed_string_value);
        let mut service_fields = [port, name, host, enabled, tags, timeout, notes];
        let service = reml_record_from(service_fields.len() as i64, service_fields.as_mut_ptr());

        let manifest_path = std::ptr::null_mut();
        let compatibility = boxed_string_value("yaml-stream-current");
        let feature_guard = build_string_array(&["config.parse.yaml-stream"]);
        let diff = build_string_array(&[]);
        let mut schema_fields = [manifest_path, compatibility, feature_guard, diff];
        let schema = reml_record_from(schema_fields.len() as i64, schema_fields.as_mut_ptr());

        let mut config_fields = [service, schema];
        reml_record_from(config_fields.len() as i64, config_fields.as_mut_ptr())
    }
}

pub(super) fn build_channel_metric_options_value() -> *mut c_void {
    unsafe {
        let mut fields = [
            reml_box_bool(1),
            reml_box_bool(1),
            reml_box_bool(1),
            reml_box_bool(1),
        ];
        let record = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        for field in fields {
            dec_ref(field);
        }
        record
    }
}

pub(super) fn decode_ok_payload(result: *mut c_void) -> *mut c_void {
    assert!(unsafe { reml_is_ctor_Ok(result) }, "result should be Ok");
    unsafe { reml_ctor_payload_Ok(result) }
}

fn decode_collect_outcome_value(result: *mut c_void) -> *mut c_void {
    let outcome = decode_ok_payload(result) as *const super::RemlRecord;
    assert!(!outcome.is_null(), "collect outcome should be non-null");
    assert_eq!(unsafe { (*outcome).field_count }, 2);
    unsafe { *(*outcome).values }
}

pub(super) fn decode_err_payload(result: *mut c_void) -> *mut c_void {
    assert!(unsafe { reml_is_ctor_Err(result) }, "result should be Err");
    unsafe { reml_ctor_payload_Err(result) }
}

fn decode_migration_error(result: *mut c_void) -> (String, String) {
    let owner = decode_err_payload(result);
    assert_eq!(
        unsafe { super::reml_get_type_tag(owner) },
        super::REML_TAG_FOREIGN_OWNER
    );
    let payload = unsafe { super::reml_foreign_owner_payload(owner) };
    let error = unsafe { &*(payload as *const super::RuntimeMigrationErrorHandle) };
    (error.code.clone(), error.message.clone())
}

pub(super) fn assert_async_error_kind(error: *mut c_void, expected: i32) {
    let error = error as *const super::RemlRecord;
    assert!(!error.is_null());
    assert_eq!(unsafe { (*error).field_count }, 5);
    let kind = unsafe { *(*error).values };
    assert!(unsafe { reml_is_ctor_tag(kind, expected) });
}

#[test]
fn p50_atomic_and_bounded_channel_preserve_ownership_and_state() {
    concurrency::p50_atomic_and_bounded_channel_preserve_ownership_and_state();
}

#[test]
fn p50_try_channel_and_stream_preserve_the_ownership_graph() {
    concurrency::p50_try_channel_and_stream_preserve_the_ownership_graph();
}

#[test]
fn p50_resource_helpers_and_finite_batch_streams_execute() {
    concurrency::p50_resource_helpers_and_finite_batch_streams_execute();
}

#[test]
fn p50_stream_projection_policy_preserves_task_ownership() {
    concurrency::p50_stream_projection_policy_preserves_task_ownership();
}

#[test]
fn p50_stream_next_pipeline_and_sync_guards_execute() {
    concurrency::p50_stream_next_pipeline_and_sync_guards_execute();
}

#[test]
fn p50_sync_producers_and_task_controls_execute() {
    concurrency::p50_sync_producers_and_task_controls_execute();
}

#[test]
fn actor_channel_bridge_supports_compiled_smoke_first_lane() {
    actor::actor_channel_bridge_supports_compiled_smoke_first_lane();
}

#[test]
fn actor_channel_bridge_enforces_capacity_and_codec() {
    actor::actor_channel_bridge_enforces_capacity_and_codec();
}

#[test]
fn p50_actor_channel_shares_typed_endpoints_and_six_field_metrics() {
    actor::p50_actor_channel_shares_typed_endpoints_and_six_field_metrics();
}

#[test]
fn p50_resource_values_validate_ranges_and_retain_nested_owners() {
    concurrency::p50_resource_values_validate_ranges_and_retain_nested_owners();
}

#[test]
fn actor_channel_metrics_bridge_supports_compiled_smoke_followup_lane() {
    actor::actor_channel_metrics_bridge_supports_compiled_smoke_followup_lane();
}

#[test]
fn actor_channel_metrics_report_a_stale_handle_after_release() {
    actor::actor_channel_metrics_report_a_stale_handle_after_release();
}

#[test]
fn std_system_flags_bridge_supports_compiled_parse_flags_smoke() {
    cli::std_system_flags_bridge_supports_compiled_parse_flags_smoke();
}

#[test]
fn std_system_flags_bridge_supports_compiled_command_smoke() {
    cli::std_system_flags_bridge_supports_compiled_command_smoke();
}

#[test]
fn std_system_flags_bridge_supports_compiled_validate_smoke() {
    cli::std_system_flags_bridge_supports_compiled_validate_smoke();
}

fn unbox_string_value(value: *mut c_void) -> String {
    let raw = unsafe { super::reml_unbox_string(value) };
    let bytes = unsafe { std::slice::from_raw_parts(raw.data, raw.length as usize) };
    std::str::from_utf8(bytes)
        .expect("string payload should be valid utf-8")
        .to_string()
}

#[test]
fn std_text_format_renders_basic_placeholder() {
    text::std_text_format_renders_basic_placeholder();
}

#[test]
fn std_text_format_renders_numeric_specs_and_escaped_braces() {
    text::std_text_format_renders_numeric_specs_and_escaped_braces();
}

#[test]
fn std_text_format_returns_error_string_on_argument_mismatch() {
    text::std_text_format_returns_error_string_on_argument_mismatch();
}

#[test]
fn text_pretty_render_bridge_preserves_literal_doc_text() {
    text::text_pretty_render_bridge_preserves_literal_doc_text();
}

#[test]
fn text_doc_run_doctest_bridge_accepts_success_only_runner_lane() {
    text::text_doc_run_doctest_bridge_accepts_success_only_runner_lane();
}

#[cfg(target_os = "macos")]
#[test]
fn platform_mac_foundation_nsstring_bridge_counts_utf16_units() {
    platform::platform_mac_foundation_nsstring_bridge_counts_utf16_units();
}

#[cfg(feature = "experimental_migration")]
#[test]
fn migration_validate_bridge_accepts_schema_handles() {
    schema::migration_validate_bridge_accepts_schema_handles();
}

#[test]
fn schema_plan_bridge_surfaces_added_field_change_set() {
    schema::schema_plan_bridge_surfaces_added_field_change_set();
}

#[test]
fn schema_diff_bridge_surfaces_added_field_payload() {
    schema::schema_diff_bridge_surfaces_added_field_payload();
}

#[test]
fn schema_diff_bridge_surfaces_removed_field_payload() {
    schema::schema_diff_bridge_surfaces_removed_field_payload();
}

#[test]
fn schema_diff_bridge_surfaces_changed_field_payload() {
    schema::schema_diff_bridge_surfaces_changed_field_payload();
}

#[test]
fn type_ref_payload_preserves_recursive_schema_types_with_refcounts() {
    schema::type_ref_payload_preserves_recursive_schema_types_with_refcounts();
}

#[test]
fn type_ref_payload_rejects_corrupt_versions_and_legacy_strings() {
    schema::type_ref_payload_rejects_corrupt_versions_and_legacy_strings();
}

#[test]
fn field_attribute_descriptor_accepts_only_seven_canonical_labels() {
    schema::field_attribute_descriptor_accepts_only_seven_canonical_labels();
}

#[test]
fn schema_diff_bridge_surfaces_changed_required_payload() {
    schema::schema_diff_bridge_surfaces_changed_required_payload();
}

#[test]
fn schema_diff_bridge_surfaces_changed_description_payload() {
    schema::schema_diff_bridge_surfaces_changed_description_payload();
}

#[test]
fn schema_apply_patch_identity_returns_schema_handle() {
    schema::schema_apply_patch_identity_returns_schema_handle();
}

#[test]
fn schema_apply_patch_set_required_updates_field() {
    schema::schema_apply_patch_set_required_updates_field();
}

#[test]
fn schema_apply_patch_set_required_is_visible_via_diff_bridge() {
    schema::schema_apply_patch_set_required_is_visible_via_diff_bridge();
}

#[test]
fn schema_apply_patch_replace_field_type_updates_field() {
    schema::schema_apply_patch_replace_field_type_updates_field();
}

#[test]
fn schema_apply_patch_replace_field_type_is_visible_via_diff_bridge() {
    schema::schema_apply_patch_replace_field_type_is_visible_via_diff_bridge();
}

#[test]
fn schema_apply_patch_replace_field_type_conflict_right_wins() {
    schema::schema_apply_patch_replace_field_type_conflict_right_wins();
}

#[test]
fn schema_apply_patch_replace_field_type_conflict_is_visible_via_diff_bridge() {
    schema::schema_apply_patch_replace_field_type_conflict_is_visible_via_diff_bridge();
}

#[test]
fn schema_apply_patch_set_description_updates_field() {
    schema::schema_apply_patch_set_description_updates_field();
}

#[test]
fn schema_apply_patch_set_description_is_visible_via_diff_bridge() {
    schema::schema_apply_patch_set_description_is_visible_via_diff_bridge();
}

#[test]
fn schema_apply_patch_set_description_conflict_right_wins() {
    schema::schema_apply_patch_set_description_conflict_right_wins();
}

#[test]
fn schema_apply_patch_set_description_conflict_is_visible_via_diff_bridge() {
    schema::schema_apply_patch_set_description_conflict_is_visible_via_diff_bridge();
}

#[test]
fn schema_apply_patch_combine_patches_applies_left_then_right() {
    schema::schema_apply_patch_combine_patches_applies_left_then_right();
}

#[test]
fn schema_apply_patch_combine_patches_is_visible_via_diff_bridge() {
    schema::schema_apply_patch_combine_patches_is_visible_via_diff_bridge();
}

#[test]
fn schema_apply_patch_combine_patches_right_wins_on_required_conflict() {
    schema::schema_apply_patch_combine_patches_right_wins_on_required_conflict();
}

#[test]
fn schema_apply_patch_combine_patches_required_conflict_is_visible_via_diff_bridge() {
    schema::schema_apply_patch_combine_patches_required_conflict_is_visible_via_diff_bridge();
}

#[test]
fn schema_apply_patch_left_nested_combine_applies_three_operations_in_order() {
    schema::schema_apply_patch_left_nested_combine_applies_three_operations_in_order();
}

#[test]
fn schema_apply_patch_left_nested_combine_is_visible_via_diff_bridge() {
    schema::schema_apply_patch_left_nested_combine_is_visible_via_diff_bridge();
}

#[test]
fn schema_apply_patch_left_nested_four_item_combine_preserves_identity() {
    schema::schema_apply_patch_left_nested_four_item_combine_preserves_identity();
}

#[test]
fn schema_apply_patch_left_nested_four_item_combine_is_visible_via_diff_bridge() {
    schema::schema_apply_patch_left_nested_four_item_combine_is_visible_via_diff_bridge();
}

#[cfg(feature = "experimental_migration")]
#[test]
fn migration_validate_bridge_surfaces_added_field_step() {
    migration::migration_validate_bridge_surfaces_added_field_step();
}

#[cfg(feature = "experimental_migration")]
#[test]
fn migration_validate_bridge_surfaces_removed_field_step() {
    migration::migration_validate_bridge_surfaces_removed_field_step();
}

#[cfg(feature = "experimental_migration")]
#[test]
fn migration_validate_bridge_surfaces_changed_field_step() {
    migration::migration_validate_bridge_surfaces_changed_field_step();
}

#[cfg(feature = "experimental_migration")]
#[test]
fn migration_validate_bridge_surfaces_required_changed_step() {
    migration::migration_validate_bridge_surfaces_required_changed_step();
}

#[cfg(feature = "experimental_migration")]
#[test]
fn migration_validate_bridge_surfaces_name_mismatch() {
    migration::migration_validate_bridge_surfaces_name_mismatch();
}

#[cfg(not(feature = "experimental_migration"))]
#[test]
fn migration_validate_bridge_requires_feature_flag() {
    migration::migration_validate_bridge_requires_feature_flag();
}

#[cfg(feature = "experimental_migration")]
#[test]
fn migration_estimate_bridge_consumes_validate_plan_handle() {
    migration::migration_estimate_bridge_consumes_validate_plan_handle();
}

#[cfg(feature = "experimental_migration")]
#[test]
fn migration_unique_payloads_follow_outer_result_last_drop() {
    migration::migration_unique_payloads_follow_outer_result_last_drop();
}

#[test]
fn migration_render_summary_bridge_renders_markdown_from_change_set() {
    migration::migration_render_summary_bridge_renders_markdown_from_change_set();
}

#[test]
fn migration_diff_to_table_bridge_exposes_changed_field_key_via_map() {
    migration::migration_diff_to_table_bridge_exposes_changed_field_key_via_map();
}

#[test]
fn collections_slot_arc_retains_its_value_until_replaced() {
    collections::collections_slot_arc_retains_its_value_until_replaced();
}

#[test]
fn collections_list_head_returns_owned_elements_from_lists_and_arrays() {
    collections::collections_list_head_returns_owned_elements_from_lists_and_arrays();
}

#[test]
fn collections_slot_arc_shares_ownership_and_updates_after_share() {
    collections::collections_slot_arc_shares_ownership_and_updates_after_share();
}

#[test]
fn collections_table_load_csv_bridge_supports_compiled_smoke_first_lane() {
    collections::collections_table_load_csv_bridge_supports_compiled_smoke_first_lane();
}

#[test]
fn collections_table_load_csv_bridge_surfaces_guard_diagnostic_for_missing_path() {
    collections::collections_table_load_csv_bridge_surfaces_guard_diagnostic_for_missing_path();
}

#[cfg(feature = "experimental_migration")]
#[test]
fn migration_verify_bridge_accepts_equal_string_payloads() {
    migration::migration_verify_bridge_accepts_equal_string_payloads();
}

#[cfg(feature = "experimental_migration")]
#[test]
fn migration_verify_bridge_surfaces_mismatch_error() {
    migration::migration_verify_bridge_surfaces_mismatch_error();
}

#[cfg(feature = "experimental_migration")]
#[test]
fn migration_backup_bridge_round_trips_string_payload() {
    migration::migration_backup_bridge_round_trips_string_payload();
}

#[cfg(feature = "experimental_migration")]
#[test]
fn migration_backup_bridge_requires_non_empty_path() {
    migration::migration_backup_bridge_requires_non_empty_path();
}

#[cfg(feature = "experimental_migration")]
#[test]
fn migration_rollback_bridge_rejects_null_handle() {
    migration::migration_rollback_bridge_rejects_null_handle();
}

#[cfg(not(feature = "experimental_migration"))]
#[test]
fn migration_estimate_bridge_requires_feature_flag() {
    migration::migration_estimate_bridge_requires_feature_flag();
}

#[cfg(not(feature = "experimental_migration"))]
#[test]
fn migration_verify_bridge_requires_feature_flag() {
    migration::migration_verify_bridge_requires_feature_flag();
}

#[cfg(not(feature = "experimental_migration"))]
#[test]
fn migration_backup_bridge_requires_feature_flag() {
    migration::migration_backup_bridge_requires_feature_flag();
}

#[cfg(not(feature = "experimental_migration"))]
#[test]
fn migration_rollback_bridge_requires_feature_flag() {
    migration::migration_rollback_bridge_requires_feature_flag();
}

fn map_lookup_value(map_ptr: *mut c_void, expected_key: &str) -> Option<*mut c_void> {
    if map_ptr.is_null() {
        return None;
    }
    let mut cursor = unsafe { reml_map_entries(map_ptr) };
    while !cursor.is_null() {
        let entry = unsafe { &*cursor };
        let key = unbox_string_value(entry.key as *mut c_void);
        if key == expected_key {
            return Some(entry.value as *mut c_void);
        }
        cursor = entry.next;
    }
    None
}

fn net_error_kind_name(tag: i64) -> &'static str {
    match tag {
        x if x == super::NetErrorKindTag::DnsFailure as i64 => "DnsFailure",
        x if x == super::NetErrorKindTag::ConnectionRefused as i64 => "ConnectionRefused",
        x if x == super::NetErrorKindTag::ConnectionReset as i64 => "ConnectionReset",
        x if x == super::NetErrorKindTag::Timeout as i64 => "Timeout",
        x if x == super::NetErrorKindTag::NetworkUnreachable as i64 => "NetworkUnreachable",
        x if x == super::NetErrorKindTag::InvalidAddress as i64 => "InvalidAddress",
        x if x == super::NetErrorKindTag::PermissionDenied as i64 => "PermissionDenied",
        x if x == super::NetErrorKindTag::ProtocolViolation as i64 => "ProtocolViolation",
        x if x == super::NetErrorKindTag::Unsupported as i64 => "Unsupported",
        _ => "Unknown",
    }
}

pub(super) fn normalize_audit_event(event: &crate::audit::AuditEvent) -> Value {
    serde_json::json!({
        "event.kind": event.event_kind(),
        "event.domain": event.envelope.metadata.get("event.domain"),
        "capability": event.envelope.capability,
        "net.url": event.envelope.metadata.get("net.url"),
        "net.method": event.envelope.metadata.get("net.method"),
        "net.status": event.envelope.metadata.get("net.status"),
        "net.request_bytes": event.envelope.metadata.get("net.request_bytes"),
        "net.response_bytes": event.envelope.metadata.get("net.response_bytes"),
        "net.elapsed_ms": event.envelope.metadata.get("net.elapsed_ms"),
        "net.peer": event.envelope.metadata.get("net.peer"),
    })
}

fn normalize_elapsed_ms_value(value: &mut Value) {
    const ELAPSED_SENTINEL: &str = "__non_negative_elapsed_ms__";
    match value {
        Value::Array(items) => {
            for item in items {
                normalize_elapsed_ms_value(item);
            }
        }
        Value::Object(map) => {
            if let Some(elapsed) = map.get_mut("net.elapsed_ms") {
                if !elapsed.is_null() {
                    let elapsed_value = elapsed.as_u64().unwrap_or_else(|| {
                        panic!("net.elapsed_ms must be non-negative integer: {elapsed:?}")
                    });
                    assert!(
                        elapsed_value <= i64::MAX as u64,
                        "net.elapsed_ms must fit runtime Int"
                    );
                    *elapsed = Value::String(ELAPSED_SENTINEL.into());
                }
            }
        }
        _ => {}
    }
}

pub(super) fn normalized_timing_oracle(mut value: Value) -> Value {
    normalize_elapsed_ms_value(&mut value);
    value
}

pub(super) fn read_json_lines(path: &PathBuf) -> Vec<Value> {
    fs::read_to_string(path)
        .unwrap_or_else(|err| panic!("failed to read {path:?}: {err}"))
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            serde_json::from_str::<Value>(line)
                .unwrap_or_else(|err| panic!("failed to parse json line in {path:?}: {err}"))
        })
        .collect()
}

pub(super) fn stable_error_message(message: Option<String>) -> Value {
    match message {
        Some(message)
            if message.contains("Connection refused") || message.contains("connection refused") =>
        {
            Value::String("connection refused".into())
        }
        Some(message) => Value::String(message),
        None => Value::Null,
    }
}

pub(super) fn unused_loopback_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral loopback port");
    let port = listener
        .local_addr()
        .expect("ephemeral local address")
        .port();
    drop(listener);
    port
}

pub(super) fn normalize_net_error(payload: *mut c_void) -> Value {
    let url_value = super::net_field_ptr(payload, 4);
    let url = if url_value.is_null() {
        Value::Null
    } else if let Some(url_id) = unsafe { crate::net_url_abi::url_id_from_boxed_value(url_value) } {
        crate::net_url_abi::load_url_handle(url_id)
            .map(|handle| Value::String(handle.into_raw()))
            .unwrap_or(Value::Null)
    } else {
        Value::Null
    };
    serde_json::json!({
        "diagnostic_key": unsafe { super::net_string_from_value(super::net_field_ptr(payload, 0)) },
        "kind": net_error_kind_name(unsafe { reml_unbox_i64(super::net_field_ptr(payload, 1)) }),
        "message": stable_error_message(unsafe { super::net_string_from_value(super::net_field_ptr(payload, 2)) }),
        "url": url,
    })
}

pub(super) fn normalize_warning_event(event: &crate::audit::AuditEvent) -> Value {
    serde_json::json!({
        "event.kind": event.event_kind(),
        "event.domain": event.envelope.metadata.get("event.domain"),
        "capability": event.envelope.capability,
        "severity": event.envelope.metadata.get("severity"),
        "helper": event.envelope.metadata.get("helper"),
        "module": event.envelope.metadata.get("module"),
        "source.event_kind": event.envelope.metadata.get("source.event_kind"),
        "missing.keys": event.envelope.metadata.get("missing.keys"),
        "net.url": event.envelope.metadata.get("net.url"),
    })
}

#[test]
fn config_parse_yaml_stream_accepts_valid_fixture_and_rejects_invalid_fixture() {
    config::config_parse_yaml_stream_accepts_valid_fixture_and_rejects_invalid_fixture();
}

#[test]
fn config_runtime_api_bridge_confirms_runtime_api_connectivity_and_apply_diff_oracle() {
    config::config_runtime_api_bridge_confirms_runtime_api_connectivity_and_apply_diff_oracle();
}

#[test]
fn config_runtime_api_validate_rejects_invalid_fixture_value() {
    config::config_runtime_api_validate_rejects_invalid_fixture_value();
}

#[test]
fn manifest_load_validate_bridge_accepts_canonical_fixture() {
    manifest::manifest_load_validate_bridge_accepts_canonical_fixture();
}

fn stringify_runtime_json(value: *mut c_void) -> String {
    let json = unsafe { super::runtime_json_from_value(value) }
        .expect("canonical JSON ABI should return a typed Json owner");
    crate::data::json::Json::stringify(Some(json))
}

#[test]
fn encode_json_scalar_direct_abi_is_typed_and_fail_closed() {
    json::encode_json_scalar_direct_abi_is_typed_and_fail_closed();
}

#[test]
fn encode_json_collections_clone_children_and_stabilize_object_order() {
    json::encode_json_collections_clone_children_and_stabilize_object_order();
}

#[test]
fn encode_json_collection_rejects_invalid_child_without_consuming_input() {
    json::encode_json_collection_rejects_invalid_child_without_consuming_input();
}

#[test]
fn manifest_validate_bridge_rejects_null_handle() {
    manifest::manifest_validate_bridge_rejects_null_handle();
}

#[test]
fn manifest_declared_effects_bridge_accepts_sample_dsl() {
    manifest::manifest_declared_effects_bridge_accepts_sample_dsl();
}

#[test]
fn manifest_update_signature_and_iter_dsl_bridge_preserve_fixed_lane() {
    manifest::manifest_update_signature_and_iter_dsl_bridge_preserve_fixed_lane();
}

#[test]
fn manifest_compiled_signature_constructor_survives_fixed_lane() {
    manifest::manifest_compiled_signature_constructor_survives_fixed_lane();
}

#[test]
fn encode_manifest_second_direct_abi_updates_typed_snapshot() {
    manifest::encode_manifest_second_direct_abi_updates_typed_snapshot();
}

#[test]
fn encode_schema_second_direct_abi_preserves_opaque_owners() {
    schema::encode_schema_second_direct_abi_preserves_opaque_owners();
}

#[test]
fn encode_schema_quality_and_metric_direct_abi_are_owned() {
    schema::encode_schema_quality_and_metric_direct_abi_are_owned();
}

#[test]
fn encode_schema_third_direct_abi_executes_all_eight_operations() {
    schema::encode_schema_third_direct_abi_executes_all_eight_operations();
}

#[test]
fn encode_schema_third_direct_abi_rejects_invalid_inputs_and_audits_inference() {
    schema::encode_schema_third_direct_abi_rejects_invalid_inputs_and_audits_inference();
}

#[test]
fn encode_schema_third_aggregates_are_independent_from_borrowed_inputs() {
    schema::encode_schema_third_aggregates_are_independent_from_borrowed_inputs();
}

#[test]
fn encode_schema_fourth_direct_abi_executes_all_eight_operations() {
    schema::encode_schema_fourth_direct_abi_executes_all_eight_operations();
}

#[test]
fn encode_schema_fourth_direct_abi_rejects_invalid_inputs_and_preserves_typed_failures() {
    schema::encode_schema_fourth_direct_abi_rejects_invalid_inputs_and_preserves_typed_failures();
}

#[test]
fn encode_schema_fourth_outputs_own_their_state_and_release_nested_stats() {
    schema::encode_schema_fourth_outputs_own_their_state_and_release_nested_stats();
}

#[test]
fn encode_schema_fifth_validate_data_quality_preserves_order_and_diagnostics() {
    schema::encode_schema_fifth_validate_data_quality_preserves_order_and_diagnostics();
}

#[test]
fn encode_schema_fifth_validate_data_quality_handles_empty_and_invalid_rules() {
    schema::encode_schema_fifth_validate_data_quality_handles_empty_and_invalid_rules();
}

#[test]
fn manifest_compiled_smoke_lane_survives_tuple_get_boundary() {
    manifest::manifest_compiled_smoke_lane_survives_tuple_get_boundary();
}

#[test]
fn io_copy_bridge_owns_result_payloads_on_success_and_failure() {
    io::io_copy_bridge_owns_result_payloads_on_success_and_failure();
}

#[test]
fn io_metadata_bridge_exposes_size_and_permissions_handles_for_canonical_fixture() {
    io::io_metadata_bridge_exposes_size_and_permissions_handles_for_canonical_fixture();
}

#[test]
fn io_metadata_bridge_preserves_not_found_error_contract() {
    io::io_metadata_bridge_preserves_not_found_error_contract();
}

#[test]
fn std_concurrency_stream_bridge_fails_closed_until_state_owner_is_connected() {
    concurrency::std_concurrency_stream_bridge_fails_closed_until_state_owner_is_connected();
}

#[test]
fn std_concurrency_future_ffi_fails_closed_instead_of_dropping_mapper() {
    concurrency::std_concurrency_future_ffi_fails_closed_instead_of_dropping_mapper();
}

#[path = "runtime_abi_tests/actor.rs"]
mod actor;
#[path = "runtime_abi_tests/bridge.rs"]
mod bridge;
#[path = "runtime_abi_tests/capabilities.rs"]
mod capabilities;
#[path = "runtime_abi_tests/cli.rs"]
mod cli;
#[path = "runtime_abi_tests/collections.rs"]
mod collections;
#[path = "runtime_abi_tests/concurrency.rs"]
mod concurrency;
#[path = "runtime_abi_tests/config.rs"]
mod config;
#[path = "runtime_abi_tests/diagnostics.rs"]
mod diagnostics;
#[path = "runtime_abi_tests/inspect.rs"]
mod inspect;
#[path = "runtime_abi_tests/io.rs"]
mod io;
#[path = "runtime_abi_tests/json.rs"]
mod json;
#[path = "runtime_abi_tests/manifest.rs"]
mod manifest;
#[path = "runtime_abi_tests/migration.rs"]
mod migration;
#[path = "runtime_abi_tests/platform.rs"]
mod platform;
#[path = "runtime_abi_tests/schema.rs"]
mod schema;
#[path = "runtime_abi_tests/text.rs"]
mod text;
