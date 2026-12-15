use super::*;

unsafe fn fields(value: *mut c_void) -> &'static [*mut c_void] {
    assert!(!value.is_null());
    assert_eq!(unsafe { reml_get_type_tag(value) }, REML_TAG_RECORD);
    let record = unsafe { &*(value as *const RemlRecord) };
    assert!(!record.values.is_null());
    unsafe { std::slice::from_raw_parts(record.values, record.field_count as usize) }
}

#[test]
fn default_returns_owned_six_field_record_with_strict_json() {
    let value = reml_runtime_config_compatibility_default();
    let values = unsafe { fields(value) };
    assert_eq!(values.len(), 6);
    assert_eq!(unsafe { fields(values[0]) }.len(), 5);
    for enum_value in &values[1..=4] {
        assert!(unsafe { reml_is_ctor_tag(*enum_value, 0) });
    }
    assert_eq!(unsafe { runtime_set_values(values[5]) }.unwrap().len(), 0);
    unsafe { dec_ref(value) };
}

#[test]
fn stage_profile_passes_format_and_public_stage_tag_to_provider() {
    let format = unsafe { reml_adt_new(0, std::ptr::null_mut()) };
    let beta = unsafe { reml_adt_new(1, std::ptr::null_mut()) };
    let value = reml_runtime_config_compatibility_profile_for_stage(format, beta);
    let values = unsafe { fields(value) };
    assert!(unsafe { reml_is_ctor_tag(values[1], 3) });
    assert!(unsafe { reml_is_ctor_tag(values[2], 1) });
    assert!(unsafe { reml_is_ctor_tag(values[3], 1) });
    assert!(unsafe { reml_is_ctor_tag(values[4], 1) });
    unsafe {
        dec_ref(value);
        dec_ref(format);
        dec_ref(beta);
    }
    assert!(reml_runtime_config_compatibility_profile_for_stage(
        std::ptr::null_mut(),
        std::ptr::null_mut()
    )
    .is_null());
}

#[test]
fn named_profile_returns_ok_or_diagnostic_error_for_unknown_name() {
    let result = reml_runtime_config_compatibility_profile(crate::parse::ffi::reml_string_t {
        data: b"toml-relaxed".as_ptr(),
        length: 12,
    });
    assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
    assert_eq!(unsafe { fields(reml_adt_payload(result)) }.len(), 6);
    unsafe {
        dec_ref(result);
    }

    let result = reml_runtime_config_compatibility_profile(crate::parse::ffi::reml_string_t {
        data: b"future-profile".as_ptr(),
        length: 14,
    });
    assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
    assert_eq!(unsafe { fields(reml_adt_payload(result)) }.len(), 23);
    unsafe {
        dec_ref(result);
    }
}

#[test]
fn stable_passes_format_and_stable_stage_to_profile_provider() {
    let json = unsafe { reml_adt_new(0, std::ptr::null_mut()) };
    let stable = reml_runtime_config_compatibility_stable(json);
    let values = unsafe { fields(stable) };
    assert!(unsafe { reml_is_ctor_tag(values[1], 0) });
    assert!(unsafe { reml_is_ctor_tag(values[2], 0) });
    unsafe {
        dec_ref(stable);
        dec_ref(json);
    }
}

#[test]
fn resolve_compat_projects_cli_env_manifest_default_precedence_to_public_record() {
    let format = unsafe { reml_adt_new(1, std::ptr::null_mut()) };
    let stage = unsafe { reml_adt_new(2, std::ptr::null_mut()) };
    let compatibility = reml_runtime_config_compatibility_default();
    let label = unsafe { runtime_box_string("cli-profile") };
    let cli = unsafe { runtime_owned_record(vec![compatibility, label]) };
    let options = unsafe {
        runtime_owned_record(vec![
            format,
            stage,
            cli,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        ])
    };
    let resolved = reml_runtime_config_resolve_compat(options);
    let values = unsafe { fields(resolved) };
    assert_eq!(values.len(), 5);
    assert!(unsafe { reml_is_ctor_tag(values[0], 1) });
    assert!(unsafe { reml_is_ctor_tag(values[1], 0) });
    assert_eq!(
        unsafe { config_string_from_value(values[2]) }.unwrap(),
        Some("cli-profile".into())
    );
    let sources = unsafe { fields(values[4]) };
    assert_eq!(sources.len(), 7);
    assert!(sources
        .iter()
        .all(|source| unsafe { reml_is_ctor_tag(*source, 0) }));
    unsafe {
        dec_ref(resolved);
        dec_ref(options);
    }
}

#[test]
fn with_compat_returns_owned_run_config_without_mutating_input() {
    let config = crate::parse::ffi::reml_parse_run_config_default().cast_mut();
    let compatibility = reml_runtime_config_compatibility_default();
    let updated = reml_runtime_config_with_compat(config.cast(), compatibility);
    assert!(!updated.is_null());
    let updated_ref = unsafe { &*(updated as *const crate::run_config::RunConfig) };
    assert!(updated_ref.extension("config").is_some());
    unsafe {
        crate::parse::ffi::reml_parse_run_config_release(updated.cast());
        dec_ref(compatibility);
    }
}
