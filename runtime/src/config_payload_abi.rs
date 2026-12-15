//! Fixed records for configuration fixtures and legacy diagnostics.
use super::{
    reml_array_from, reml_box_bool, reml_box_float, reml_box_i64, reml_record_from,
    runtime_box_string, Map_u002Eempty_map,
};
use std::ffi::c_void;

pub(super) unsafe fn runtime_build_config_ok_payload(
    payload: &crate::config::ConfigLoadFixture,
) -> *mut c_void {
    let [port, name, host, enabled] = unsafe { config_service_prefix(&payload.service) };
    let mut tag_items = unsafe { config_string_values(&payload.service.tags) };
    let tags = unsafe { reml_array_from(tag_items.len() as i64, tag_items.as_mut_ptr()) };
    let [timeout, notes] = unsafe { config_service_optional_fields(&payload.service) };
    let mut service_fields = [port, name, host, enabled, tags, timeout, notes];
    let service =
        unsafe { reml_record_from(service_fields.len() as i64, service_fields.as_mut_ptr()) };
    let [manifest_path, compatibility] = unsafe {
        config_optional_hints(
            payload.schema.manifest_path.as_deref(),
            payload.schema.compatibility.as_deref(),
        )
    };
    let mut feature_guard_items = unsafe { config_string_values(&payload.schema.feature_guard) };
    let feature_guard = unsafe {
        reml_array_from(
            feature_guard_items.len() as i64,
            feature_guard_items.as_mut_ptr(),
        )
    };
    let mut diff_items = unsafe { config_string_values(&payload.schema.diff) };
    let diff = unsafe { reml_array_from(diff_items.len() as i64, diff_items.as_mut_ptr()) };
    let mut schema_fields = [manifest_path, compatibility, feature_guard, diff];
    let schema =
        unsafe { reml_record_from(schema_fields.len() as i64, schema_fields.as_mut_ptr()) };
    let mut app_config_fields = [service, schema];
    unsafe {
        reml_record_from(
            app_config_fields.len() as i64,
            app_config_fields.as_mut_ptr(),
        )
    }
}

pub(super) unsafe fn runtime_build_config_err_payload(
    payload: &crate::config::ConfigLoadDiagnosticPayload,
) -> *mut c_void {
    let reason = unsafe { runtime_box_string(&payload.reason) };
    let source = unsafe { runtime_box_string(&payload.source) };
    let mut key_path_items = unsafe { config_string_values(&payload.key_path) };
    let key_path =
        unsafe { reml_array_from(key_path_items.len() as i64, key_path_items.as_mut_ptr()) };
    let snapshot = unsafe { config_snapshot_record(payload) };
    let [manifest_path, compatibility] = unsafe {
        config_optional_hints(
            payload.manifest_path.as_deref(),
            payload.compatibility.as_deref(),
        )
    };
    let mut feature_guard_items = unsafe { config_string_values(&payload.feature_guard) };
    let feature_guard = unsafe {
        reml_array_from(
            feature_guard_items.len() as i64,
            feature_guard_items.as_mut_ptr(),
        )
    };
    let mut diff_items = unsafe { config_string_values(&payload.diff) };
    let diff = unsafe { reml_array_from(diff_items.len() as i64, diff_items.as_mut_ptr()) };
    let mut config_fields = [
        reason,
        source,
        key_path,
        snapshot,
        manifest_path,
        compatibility,
        feature_guard,
        diff,
    ];
    let config_extension =
        unsafe { reml_record_from(config_fields.len() as i64, config_fields.as_mut_ptr()) };
    let mut extensions = unsafe { Map_u002Eempty_map() };
    let config_key = unsafe { runtime_box_string("config") };
    extensions =
        unsafe { runtime_map_insert_owned_local(extensions, config_key, config_extension) };
    let message = unsafe { runtime_box_string(&payload.message) };
    let code = unsafe { runtime_box_string(&payload.code) };
    let mut diagnostic_fields = [message, code, extensions];
    unsafe {
        reml_record_from(
            diagnostic_fields.len() as i64,
            diagnostic_fields.as_mut_ptr(),
        )
    }
}

use super::collections_map_abi::runtime_map_insert_owned_local;

unsafe fn config_service_prefix(service: &crate::config::ConfigLoadService) -> [*mut c_void; 4] {
    let port = unsafe { reml_box_i64(service.port) };
    let name = unsafe { runtime_box_string(&service.name) };
    let host = unsafe { runtime_box_string(&service.host) };
    let enabled = unsafe { reml_box_bool(if service.enabled { 1 } else { 0 }) };
    [port, name, host, enabled]
}

unsafe fn config_service_optional_fields(
    service: &crate::config::ConfigLoadService,
) -> [*mut c_void; 2] {
    let timeout = service
        .timeout_seconds
        .map_or(std::ptr::null_mut(), |value| unsafe {
            reml_box_float(value)
        });
    let notes = service
        .notes
        .as_deref()
        .map_or(std::ptr::null_mut(), |value| unsafe {
            runtime_box_string(value)
        });
    [timeout, notes]
}

unsafe fn config_optional_hints(
    manifest_path: Option<&str>,
    compatibility: Option<&str>,
) -> [*mut c_void; 2] {
    let manifest_path = manifest_path.map_or(std::ptr::null_mut(), |value| unsafe {
        runtime_box_string(value)
    });
    let compatibility = compatibility.map_or(std::ptr::null_mut(), |value| unsafe {
        runtime_box_string(value)
    });
    [manifest_path, compatibility]
}

unsafe fn config_string_values(values: &[String]) -> Vec<*mut c_void> {
    values
        .iter()
        .map(|value| unsafe { runtime_box_string(value) })
        .collect()
}

unsafe fn config_snapshot_record(
    payload: &crate::config::ConfigLoadDiagnosticPayload,
) -> *mut c_void {
    let line = unsafe { reml_box_i64(payload.snapshot_line) };
    let column = unsafe { reml_box_i64(payload.snapshot_column) };
    let fragment = unsafe { runtime_box_string(&payload.snapshot_fragment) };
    let mut snapshot_fields = [line, column, fragment];
    unsafe { reml_record_from(snapshot_fields.len() as i64, snapshot_fields.as_mut_ptr()) }
}

#[cfg(test)]
mod config_payload_boundary_tests {
    use super::*;
    use crate::{
        config_string_array_from_value, config_string_from_value, dec_ref,
        p50_errors_record_fields, runtime_map_entries,
    };

    #[test]
    fn config_payload_preserves_independent_fixtures_and_fixed_legacy_diagnostics() {
        let fixture: crate::config::ConfigLoadFixture = serde_json::from_value(serde_json::json!({"service":{"port":8080,"name":"svc","host":"localhost","enabled":true,"tags":["a","b"],"timeout_seconds":1.5,"notes":"memo"},"schema":{"manifest_path":"config.yaml","compatibility":"current","feature_guard":["feature.a"],"diff":["changed"]}})).unwrap();
        let value = unsafe { runtime_build_config_ok_payload(&fixture) };
        let decoded =
            unsafe { crate::config_fixture_abi::config_fixture_from_value(value) }.unwrap();
        assert_eq!(decoded, fixture);
        drop(fixture);
        assert_eq!(
            unsafe { crate::config_fixture_abi::config_fixture_from_value(value) }.unwrap(),
            decoded
        );
        unsafe { dec_ref(value) };

        let mut error = crate::config_diagnostic_abi::config_runtime_payload(
            "config.test.invalid",
            "invalid",
            "file",
            vec!["service".into(), "port".into()],
            Some("config.yaml".into()),
            None,
            vec!["feature.a".into()],
            vec!["changed".into()],
        );
        error.snapshot_line = 7;
        error.snapshot_column = 9;
        error.snapshot_fragment = "port: invalid".into();
        let value = unsafe { runtime_build_config_err_payload(&error) };
        drop(error);
        let fields = unsafe { p50_errors_record_fields(value, 3) }.unwrap();
        assert_eq!(
            unsafe { config_string_from_value(fields[0]) }
                .unwrap()
                .as_deref(),
            Some("config.test.invalid")
        );
        assert_eq!(
            unsafe { config_string_from_value(fields[1]) }
                .unwrap()
                .as_deref(),
            Some("config.test.invalid")
        );
        let entries = unsafe { runtime_map_entries(fields[2]) }.unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            unsafe { config_string_from_value(entries[0].0) }
                .unwrap()
                .as_deref(),
            Some("config")
        );
        let config = unsafe { p50_errors_record_fields(entries[0].1, 8) }.unwrap();
        assert_eq!(
            unsafe { config_string_array_from_value(config[2]) }.unwrap(),
            ["service", "port"]
        );
        let snapshot = unsafe { p50_errors_record_fields(config[3], 3) }.unwrap();
        assert_eq!(
            unsafe { crate::config_i64_from_value(snapshot[0]) }.unwrap(),
            7
        );
        assert_eq!(
            unsafe { crate::config_i64_from_value(snapshot[1]) }.unwrap(),
            9
        );
        assert_eq!(
            unsafe { config_string_from_value(snapshot[2]) }
                .unwrap()
                .as_deref(),
            Some("port: invalid")
        );
        assert_eq!(
            unsafe { config_string_from_value(config[4]) }
                .unwrap()
                .as_deref(),
            Some("config.yaml")
        );
        assert!(config[5].is_null());
        assert_eq!(
            unsafe { config_string_array_from_value(config[6]) }.unwrap(),
            ["feature.a"]
        );
        assert_eq!(
            unsafe { config_string_array_from_value(config[7]) }.unwrap(),
            ["changed"]
        );
        unsafe { dec_ref(value) };
    }
}
