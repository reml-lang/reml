//! Borrowed configuration fixture decoding and diagnostic conversion.
use super::config_diagnostic_abi::config_runtime_payload;
use super::{
    config_bool_from_value, config_i64_from_value, config_string_array_from_value,
    config_string_from_value, net_field_ptr, reml_get_type_tag, reml_unbox_float, REML_TAG_FLOAT,
    REML_TAG_RECORD,
};
use std::ffi::c_void;

unsafe fn config_f64_from_value(value: *mut c_void) -> Result<Option<f64>, String> {
    if value.is_null() {
        return Ok(None);
    }
    if unsafe { reml_get_type_tag(value) } != REML_TAG_FLOAT {
        return Err("value is not a float".into());
    }
    Ok(Some(unsafe { reml_unbox_float(value) }))
}

fn config_key_path_suffix(path: &[&str]) -> Vec<String> {
    path.iter().map(|value| (*value).to_string()).collect()
}

#[expect(
    clippy::result_large_err,
    reason = "the ABI boundary preserves the complete structured config diagnostic payload"
)]
pub(super) unsafe fn config_fixture_from_value(
    value: *mut c_void,
) -> Result<crate::config::ConfigLoadFixture, crate::config::ConfigLoadDiagnosticPayload> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_RECORD {
        return Err(config_fixture_field_failure(
            vec!["service".into()],
            None,
            Some("yaml-stream-current".into()),
            vec!["config.parse.yaml-stream".into()],
        ));
    }

    let service = net_field_ptr(value, 0);
    let schema = net_field_ptr(value, 1);

    let port = unsafe { config_i64_from_value(net_field_ptr(service, 0)) }
        .map_err(|_| config_fixture_service_failure("port"))?;
    let name = unsafe { config_string_from_value(net_field_ptr(service, 1)) }
        .map_err(|_| config_fixture_service_failure("name"))?
        .unwrap_or_default();
    let host = unsafe { config_string_from_value(net_field_ptr(service, 2)) }
        .map_err(|_| config_fixture_service_failure("host"))?
        .unwrap_or_default();
    let enabled = unsafe { config_bool_from_value(net_field_ptr(service, 3)) }
        .map_err(|_| config_fixture_service_failure("enabled"))?;
    let tags = unsafe { config_string_array_from_value(net_field_ptr(service, 4)) }
        .map_err(|_| config_fixture_service_failure("tags"))?;
    let timeout_seconds = unsafe { config_f64_from_value(net_field_ptr(service, 5)) }
        .map_err(|_| config_fixture_service_failure("timeout_seconds"))?;
    let notes = unsafe { config_string_from_value(net_field_ptr(service, 6)) }
        .map_err(|_| config_fixture_service_failure("notes"))?;

    let manifest_path = unsafe { config_string_from_value(net_field_ptr(schema, 0)) }
        .map_err(|_| config_fixture_manifest_path_failure())?;
    let compatibility = unsafe { config_string_from_value(net_field_ptr(schema, 1)) }
        .map_err(|_| config_fixture_compatibility_failure(&manifest_path))?;
    let feature_guard = unsafe { config_string_array_from_value(net_field_ptr(schema, 2)) }
        .map_err(|_| config_fixture_feature_guard_failure(&manifest_path, &compatibility))?;
    let diff = unsafe { config_string_array_from_value(net_field_ptr(schema, 3)) }
        .map_err(|_| config_fixture_diff_failure(&manifest_path, &compatibility, &feature_guard))?;

    Ok(crate::config::ConfigLoadFixture {
        service: crate::config::ConfigLoadService {
            port,
            name,
            host,
            enabled,
            tags,
            timeout_seconds,
            notes,
        },
        schema: crate::config::ConfigLoadSchemaHints {
            manifest_path,
            compatibility,
            feature_guard,
            diff,
        },
    })
}
fn config_fixture_service_failure(field: &str) -> crate::config::ConfigLoadDiagnosticPayload {
    config_fixture_field_failure(
        config_key_path_suffix(&["service", field]),
        None,
        Some("yaml-stream-current".into()),
        vec!["config.parse.yaml-stream".into()],
    )
}

fn config_fixture_field_failure(
    path: Vec<String>,
    manifest_path: Option<String>,
    compatibility: Option<String>,
    feature_guard: Vec<String>,
) -> crate::config::ConfigLoadDiagnosticPayload {
    config_runtime_payload(
        "config.decode.invalid",
        "decode.invalid",
        "runtime",
        path,
        manifest_path,
        compatibility,
        feature_guard,
        Vec::new(),
    )
}

fn config_fixture_manifest_path_failure() -> crate::config::ConfigLoadDiagnosticPayload {
    config_fixture_field_failure(
        config_key_path_suffix(&["schema", "manifest_path"]),
        None,
        Some("yaml-stream-current".into()),
        vec!["config.parse.yaml-stream".into()],
    )
}

fn config_fixture_compatibility_failure(
    manifest_path: &Option<String>,
) -> crate::config::ConfigLoadDiagnosticPayload {
    config_fixture_field_failure(
        config_key_path_suffix(&["schema", "compatibility"]),
        manifest_path.clone(),
        Some("yaml-stream-current".into()),
        vec!["config.parse.yaml-stream".into()],
    )
}

fn config_fixture_feature_guard_failure(
    manifest_path: &Option<String>,
    compatibility: &Option<String>,
) -> crate::config::ConfigLoadDiagnosticPayload {
    config_fixture_field_failure(
        config_key_path_suffix(&["schema", "feature_guard"]),
        manifest_path.clone(),
        compatibility.clone(),
        vec!["config.parse.yaml-stream".into()],
    )
}

fn config_fixture_diff_failure(
    manifest_path: &Option<String>,
    compatibility: &Option<String>,
    feature_guard: &[String],
) -> crate::config::ConfigLoadDiagnosticPayload {
    config_fixture_field_failure(
        config_key_path_suffix(&["schema", "diff"]),
        manifest_path.clone(),
        compatibility.clone(),
        feature_guard.to_vec(),
    )
}

#[cfg(test)]
mod config_fixture_boundary_tests {
    use super::*;
    use crate::{
        dec_ref, reml_array_from, reml_box_bool, reml_box_i64, runtime_box_string,
        runtime_owned_record,
    };

    unsafe fn input(invalid_service: Option<usize>, invalid_schema: Option<usize>) -> *mut c_void {
        let mut service = vec![
            unsafe { reml_box_i64(8080) },
            unsafe { runtime_box_string("svc") },
            unsafe { runtime_box_string("localhost") },
            unsafe { reml_box_bool(1) },
            unsafe { reml_array_from(0, std::ptr::null_mut()) },
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        ];
        let mut schema = vec![
            unsafe { runtime_box_string("config.yaml") },
            unsafe { runtime_box_string("current") },
            unsafe { reml_array_from(0, std::ptr::null_mut()) },
            unsafe { reml_array_from(0, std::ptr::null_mut()) },
        ];
        if let Some(index) = invalid_service {
            unsafe { dec_ref(service[index]) };
            service[index] = if index == 0 {
                unsafe { reml_box_bool(0) }
            } else {
                unsafe { reml_box_i64(0) }
            };
        }
        if let Some(index) = invalid_schema {
            unsafe { dec_ref(schema[index]) };
            schema[index] = unsafe { reml_box_i64(0) };
        }
        unsafe {
            runtime_owned_record(vec![
                runtime_owned_record(service),
                runtime_owned_record(schema),
            ])
        }
    }

    #[test]
    fn config_fixture_preserves_field_rejection_paths_and_previously_read_hints() {
        for (index, field) in [
            "port",
            "name",
            "host",
            "enabled",
            "tags",
            "timeout_seconds",
            "notes",
        ]
        .into_iter()
        .enumerate()
        {
            let value = unsafe { input(Some(index), Some(0)) };
            let error = unsafe { config_fixture_from_value(value) }.unwrap_err();
            assert_eq!(error.key_path, ["service", field]);
            assert_eq!(error.manifest_path, None);
            assert_eq!(error.compatibility.as_deref(), Some("yaml-stream-current"));
            assert_eq!(error.feature_guard, ["config.parse.yaml-stream"]);
            unsafe { dec_ref(value) };
        }
        for (index, field) in ["manifest_path", "compatibility", "feature_guard", "diff"]
            .into_iter()
            .enumerate()
        {
            let value = unsafe { input(None, Some(index)) };
            let error = unsafe { config_fixture_from_value(value) }.unwrap_err();
            assert_eq!(error.key_path, ["schema", field]);
            assert_eq!(
                error.manifest_path.as_deref(),
                (index > 0).then_some("config.yaml")
            );
            assert_eq!(
                error.compatibility.as_deref(),
                Some(if index > 1 {
                    "current"
                } else {
                    "yaml-stream-current"
                })
            );
            assert_eq!(
                error.feature_guard,
                if index == 3 {
                    Vec::<String>::new()
                } else {
                    vec!["config.parse.yaml-stream".to_string()]
                }
            );
            unsafe { dec_ref(value) };
        }
        let value = unsafe { input(None, None) };
        let first = unsafe { config_fixture_from_value(value) }.unwrap();
        let second = unsafe { config_fixture_from_value(value) }.unwrap();
        assert_eq!(first, second);
        unsafe { dec_ref(value) };
        assert_eq!(first.service.port, 8080);
        assert_eq!(first.schema.manifest_path.as_deref(), Some("config.yaml"));
        let error = unsafe { config_fixture_from_value(std::ptr::null_mut()) }.unwrap_err();
        assert_eq!(error.key_path, ["service"]);
    }
}
