//! Configuration fixture entry points and legacy ABI spellings.
use super::change_set_abi::{runtime_build_change_set_payload, runtime_decode_change_set_payload};
use super::config_diagnostic_abi::{config_result_err, config_runtime_payload};
use super::config_fixture_abi::config_fixture_from_value;
use super::config_payload_abi::{
    runtime_build_config_err_payload, runtime_build_config_ok_payload,
};
use super::{
    config_string_from_value, ok_result, reml_result_err_payload, reml_result_ok_payload,
    runtime_config_unit_payload,
};
use std::ffi::c_void;

#[export_name = "reml_internal_system_config_compare_fixture_v1"]
pub extern "C" fn reml_runtime_config_compare_fixture(
    old: *mut c_void,
    new: *mut c_void,
    _schema: *mut c_void,
) -> *mut c_void {
    let old = match unsafe { config_fixture_from_value(old) } {
        Ok(value) => value,
        Err(payload) => return config_result_err(payload),
    };
    let new = match unsafe { config_fixture_from_value(new) } {
        Ok(value) => value,
        Err(payload) => return config_result_err(payload),
    };
    match crate::config::compare_runtime_config_fixture(&old, &new) {
        Ok(()) => ok_result(unsafe { runtime_config_unit_payload() }),
        Err(change_set) => unsafe {
            reml_result_err_payload(runtime_build_change_set_payload(&change_set))
        },
    }
}

#[export_name = "reml_internal_system_config_apply_diff_fixture_v1"]
pub extern "C" fn reml_runtime_config_apply_diff_fixture(
    value: *mut c_void,
    diff: *mut c_void,
) -> *mut c_void {
    let value = match unsafe { config_fixture_from_value(value) } {
        Ok(value) => value,
        Err(payload) => return config_result_err(payload),
    };
    let diff = match unsafe { runtime_decode_change_set_payload(diff) } {
        Ok(diff) => diff,
        Err(message) => {
            return config_result_err(config_fixture_diff_failure(&value, message));
        }
    };
    match crate::config::apply_runtime_config_diff(&value, &diff) {
        Ok(payload) => unsafe { reml_result_ok_payload(runtime_build_config_ok_payload(&payload)) },
        Err(payload) => config_result_err(payload),
    }
}

// Legacy compiler spellings remain ABI aliases while generated code migrates
// to the canonical `reml_std_system_config_*` symbols above.
#[export_name = "Config_u002Eparse_yaml_stream"]
pub extern "C" fn reml_runtime_config_parse_yaml_stream_legacy(
    buffered_reader: *mut c_void,
) -> *mut c_void {
    if buffered_reader.is_null() {
        let payload = legacy_stream_missing_payload();
        return legacy_config_diagnostic_result(&payload);
    }
    let path = legacy_config_path(buffered_reader);
    legacy_config_fixture_result(crate::config::parse_yaml_stream_fixture(
        std::path::Path::new(&path),
    ))
}

#[export_name = "Config_u002Eload"]
pub extern "C" fn reml_runtime_config_load_legacy(
    path: *mut c_void,
    _schema: *mut c_void,
) -> *mut c_void {
    let path = legacy_config_path(path);
    legacy_config_fixture_result(crate::config::load_runtime_config_fixture(
        std::path::Path::new(&path),
    ))
}

#[export_name = "Config_u002Evalidate"]
pub extern "C" fn reml_runtime_config_validate_legacy(
    value: *mut c_void,
    _schema: *mut c_void,
) -> *mut c_void {
    let value = match unsafe { config_fixture_from_value(value) } {
        Ok(value) => value,
        Err(payload) => {
            return legacy_config_diagnostic_result(&payload);
        }
    };
    match crate::config::validate_runtime_config_fixture(&value) {
        Ok(()) => ok_result(unsafe { runtime_config_unit_payload() }),
        Err(payload) => legacy_config_diagnostic_result(&payload),
    }
}

#[export_name = "Config_u002Ecompare"]
pub extern "C" fn reml_runtime_config_compare_legacy(
    old: *mut c_void,
    new: *mut c_void,
    schema: *mut c_void,
) -> *mut c_void {
    reml_runtime_config_compare_fixture(old, new, schema)
}

#[export_name = "Config_u002Eapply_diff"]
pub extern "C" fn reml_runtime_config_apply_diff_legacy(
    value: *mut c_void,
    diff: *mut c_void,
) -> *mut c_void {
    reml_runtime_config_apply_diff_fixture(value, diff)
}
fn config_fixture_diff_failure(
    value: &crate::config::ConfigLoadFixture,
    message: String,
) -> crate::config::ConfigLoadDiagnosticPayload {
    config_runtime_payload(
        "config.apply_diff.invalid",
        "apply_diff.invalid",
        "diff",
        vec!["diff".into()],
        value.schema.manifest_path.clone(),
        value.schema.compatibility.clone(),
        value.schema.feature_guard.clone(),
        vec![message],
    )
}

fn legacy_stream_missing_payload() -> crate::config::ConfigLoadDiagnosticPayload {
    config_runtime_payload(
        "config.decode.invalid",
        "decode.invalid",
        "legacy-path",
        vec!["service".into()],
        None,
        Some("yaml-stream-current".into()),
        vec!["config.parse.yaml-stream".into()],
        Vec::new(),
    )
}

fn legacy_config_diagnostic_result(
    payload: &crate::config::ConfigLoadDiagnosticPayload,
) -> *mut c_void {
    unsafe { reml_result_err_payload(runtime_build_config_err_payload(payload)) }
}

fn legacy_config_path(value: *mut c_void) -> String {
    unsafe { config_string_from_value(value) }
        .ok()
        .flatten()
        .unwrap_or_default()
}

fn legacy_config_fixture_result(
    result: Result<crate::config::ConfigLoadFixture, crate::config::ConfigLoadDiagnosticPayload>,
) -> *mut c_void {
    match result {
        Ok(payload) => unsafe { reml_result_ok_payload(runtime_build_config_ok_payload(&payload)) },
        Err(payload) => legacy_config_diagnostic_result(&payload),
    }
}

#[cfg(test)]
mod config_legacy_boundary_tests {
    use super::*;
    use crate::{
        dec_ref, p50_errors_record_fields, reml_adt_payload, reml_is_ctor_tag, RESULT_TAG_ERR,
    };

    #[test]
    fn legacy_config_rejects_null_and_preserves_entry_point_diagnostic_layouts() {
        let null = std::ptr::null_mut();
        let outcomes = [
            (reml_runtime_config_parse_yaml_stream_legacy(null), 3, 1),
            (reml_runtime_config_validate_legacy(null, null), 3, 1),
            (reml_runtime_config_compare_legacy(null, null, null), 23, 7),
            (reml_runtime_config_apply_diff_legacy(null, null), 23, 7),
        ];
        for (result, count, code_index) in outcomes {
            assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
            let fields =
                unsafe { p50_errors_record_fields(reml_adt_payload(result), count) }.unwrap();
            assert_eq!(
                unsafe { config_string_from_value(fields[code_index]) }
                    .unwrap()
                    .as_deref(),
                Some("config.decode.invalid")
            );
            unsafe { dec_ref(result) };
        }
    }
}
