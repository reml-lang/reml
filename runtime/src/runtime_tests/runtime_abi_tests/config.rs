//! Tests configuration results, rejection, and ownership.
use super::*;

pub(super) fn config_parse_yaml_stream_accepts_valid_fixture_and_rejects_invalid_fixture() {
    let fixture_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/config");
    let valid_fixture = fixture_root.join("config.yaml");
    let invalid_fixture = fixture_root.join("config.invalid.yaml");

    let valid_reader = boxed_leaked_string_value(valid_fixture.to_string_lossy().into_owned());
    let invalid_reader = boxed_leaked_string_value(invalid_fixture.to_string_lossy().into_owned());

    let valid = unsafe { Config_u002Eparse_yaml_stream(valid_reader) };
    assert!(
        unsafe { reml_is_ctor_Ok(valid) },
        "valid fixture should decode to Ok"
    );
    let valid_payload = decode_ok_payload(valid);
    assert!(
        !valid_payload.is_null(),
        "valid config payload should remain opaque but non-null"
    );
    let service = unsafe { super::super::reml_field_access(valid_payload, c"0".as_ptr()) };
    assert!(
        !service.is_null(),
        "valid config payload should expose a non-null service record in slot 0"
    );
    let port = unsafe { super::super::reml_field_access(service, c"0".as_ptr()) };
    assert!(
        !port.is_null(),
        "valid config payload should expose a non-null port field in service slot 0"
    );
    assert_eq!(
        unsafe { reml_unbox_i64(port) },
        8080,
        "valid fixture should preserve service.port = 8080 in the current bridge"
    );
    let name = unsafe { super::super::reml_field_access(service, c"1".as_ptr()) };
    assert!(
        !name.is_null(),
        "valid config payload should expose a non-null name field in service slot 1"
    );
    let name = unsafe { super::super::reml_unbox_string(name) };
    let name =
        std::str::from_utf8(unsafe { std::slice::from_raw_parts(name.data, name.length as usize) })
            .expect("valid service.name payload should be valid utf-8");
    assert_eq!(
        name, "std-io-config-load",
        "valid fixture should preserve service.name = std-io-config-load in the current bridge"
    );
    let host = unsafe { super::super::reml_field_access(service, c"2".as_ptr()) };
    assert!(
        !host.is_null(),
        "valid config payload should expose a non-null host field in service slot 2"
    );
    let host = unsafe { super::super::reml_unbox_string(host) };
    let host =
        std::str::from_utf8(unsafe { std::slice::from_raw_parts(host.data, host.length as usize) })
            .expect("valid service.host payload should be valid utf-8");
    assert_eq!(
        host, "127.0.0.1",
        "valid fixture should preserve service.host = 127.0.0.1 in the current bridge"
    );
    let enabled = unsafe { super::super::reml_field_access(service, c"3".as_ptr()) };
    assert!(
        !enabled.is_null(),
        "valid config payload should expose a non-null enabled field in service slot 3"
    );
    assert!(
        unsafe { super::super::reml_unbox_bool(enabled) },
        "valid fixture should preserve service.enabled = true in the current bridge"
    );
    let tags = unsafe { super::super::reml_field_access(service, c"4".as_ptr()) };
    assert!(
        !tags.is_null(),
        "valid config payload should expose a non-null tags field in service slot 4"
    );
    let tags = unsafe { &*(tags as *const super::super::RemlArray) };
    assert_eq!(tags.len, 2, "valid tags should contain 2 entries");
    let first_tag = unsafe { *tags.items.add(0) };
    let second_tag = unsafe { *tags.items.add(1) };
    assert_eq!(
        unbox_string_value(first_tag),
        "edge",
        "valid fixture should preserve service.tags[0] = edge in the current bridge"
    );
    assert_eq!(
        unbox_string_value(second_tag),
        "canary",
        "valid fixture should preserve service.tags[1] = canary in the current bridge"
    );
    let timeout = unsafe { super::super::reml_field_access(service, c"5".as_ptr()) };
    assert!(
        !timeout.is_null(),
        "valid config payload should expose a non-null timeout field in service slot 5"
    );
    assert!(
        (unsafe { super::super::reml_unbox_float(timeout) } - 1.5).abs() < f64::EPSILON,
        "valid fixture should preserve service.timeout_seconds = 1.5 in the current bridge"
    );
    let notes = unsafe { super::super::reml_field_access(service, c"6".as_ptr()) };
    assert!(
        notes.is_null(),
        "valid fixture should preserve service.notes = null in the current bridge"
    );
    let schema = unsafe { super::super::reml_field_access(valid_payload, c"1".as_ptr()) };
    assert!(
        !schema.is_null(),
        "valid config payload should expose a non-null schema record in slot 1"
    );
    let manifest_path = unsafe { super::super::reml_field_access(schema, c"0".as_ptr()) };
    assert!(
        manifest_path.is_null(),
        "valid fixture should preserve schema.manifest_path = null in the current bridge"
    );
    let compatibility = unsafe { super::super::reml_field_access(schema, c"1".as_ptr()) };
    assert_eq!(
        unbox_string_value(compatibility),
        "yaml-stream-current",
        "valid fixture should preserve schema.compatibility in the current bridge"
    );
    let feature_guard = unsafe { super::super::reml_field_access(schema, c"2".as_ptr()) };
    let feature_guard = unsafe { &*(feature_guard as *const super::super::RemlArray) };
    assert_eq!(
        feature_guard.len, 1,
        "valid schema feature_guard should contain 1 entry"
    );
    let feature_guard_head = unsafe { *feature_guard.items.add(0) };
    assert_eq!(
        unbox_string_value(feature_guard_head),
        "config.parse.yaml-stream",
        "valid fixture should preserve schema.feature_guard[0] in the current bridge"
    );
    let diff = unsafe { super::super::reml_field_access(schema, c"3".as_ptr()) };
    let diff = unsafe { &*(diff as *const super::super::RemlArray) };
    assert_eq!(
        diff.len, 0,
        "valid schema diff should be empty in the current bridge"
    );

    let invalid = unsafe { Config_u002Eparse_yaml_stream(invalid_reader) };
    assert!(
        unsafe { reml_is_ctor_Err(invalid) },
        "invalid fixture should decode to Err(Diagnostic)"
    );
    let invalid_payload = decode_err_payload(invalid);
    assert!(
        !invalid_payload.is_null(),
        "invalid diagnostic payload should be present"
    );
    let invalid_message =
        unsafe { super::super::reml_field_access(invalid_payload, c"0".as_ptr()) };
    assert!(
        !invalid_message.is_null(),
        "invalid diagnostic payload should expose a non-null message field in slot 0"
    );
    let invalid_message = unsafe { super::super::reml_unbox_string(invalid_message) };
    let invalid_message = std::str::from_utf8(unsafe {
        std::slice::from_raw_parts(invalid_message.data, invalid_message.length as usize)
    })
    .expect("invalid diagnostic payload should be valid utf-8");
    assert_eq!(
        invalid_message, "config.decode.invalid",
        "invalid fixture should preserve the current diagnostic message subset"
    );
    let invalid_code = unsafe { super::super::reml_field_access(invalid_payload, c"1".as_ptr()) };
    assert!(
        !invalid_code.is_null(),
        "invalid diagnostic payload should expose a non-null code field in slot 1"
    );
    let invalid_code = unsafe { super::super::reml_unbox_string(invalid_code) };
    let invalid_code = std::str::from_utf8(unsafe {
        std::slice::from_raw_parts(invalid_code.data, invalid_code.length as usize)
    })
    .expect("invalid diagnostic code payload should be valid utf-8");
    assert_eq!(
        invalid_code, "config.decode.invalid",
        "invalid fixture should preserve the current diagnostic code subset"
    );
    let invalid_record = unsafe { &*(invalid_payload as *const super::super::RemlRecord) };
    assert!(
        invalid_record.field_count >= 3,
        "invalid diagnostic payload should expose extensions in slot 2"
    );
    let invalid_extensions = unsafe { *invalid_record.values.add(2) };
    assert!(
        !invalid_extensions.is_null(),
        "invalid diagnostic payload should expose a non-null extensions field in slot 2"
    );
    let config_extension = map_lookup_value(invalid_extensions, "config");
    let config_extension = config_extension
        .expect("invalid diagnostic payload should expose a config extension entry");
    let config_reason = unsafe { super::super::reml_field_access(config_extension, c"0".as_ptr()) };
    assert!(
        !config_reason.is_null(),
        "invalid config extension payload should expose a non-null reason field in slot 0"
    );
    let config_reason = unsafe { super::super::reml_unbox_string(config_reason) };
    let config_reason = std::str::from_utf8(unsafe {
        std::slice::from_raw_parts(config_reason.data, config_reason.length as usize)
    })
    .expect("invalid config extension reason should be valid utf-8");
    assert_eq!(
            config_reason, "decode.invalid",
            "invalid fixture should preserve extensions[\"config\"].reason = \"decode.invalid\" in the current bridge"
        );
    let config_source = unsafe { super::super::reml_field_access(config_extension, c"1".as_ptr()) };
    assert!(
        !config_source.is_null(),
        "invalid config extension payload should expose a non-null source field in slot 1"
    );
    assert_eq!(
            unbox_string_value(config_source),
            "file",
            "invalid fixture should preserve extensions[\"config\"].source = \"file\" in the current bridge"
        );
    let key_path = unsafe { super::super::reml_field_access(config_extension, c"2".as_ptr()) };
    assert!(
        !key_path.is_null(),
        "invalid config extension payload should expose a non-null key_path field in slot 2"
    );
    let key_path = unsafe { &*(key_path as *const super::super::RemlArray) };
    assert_eq!(key_path.len, 1, "invalid key_path should contain 1 segment");
    let key_path_head = unsafe { *key_path.items.add(0) };
    assert_eq!(
            unbox_string_value(key_path_head),
            "service",
            "invalid fixture should preserve extensions[\"config\"].key_path = [\"service\"] in the current bridge"
        );
    let snapshot = unsafe { super::super::reml_field_access(config_extension, c"3".as_ptr()) };
    assert!(
        !snapshot.is_null(),
        "invalid config extension payload should expose a non-null snapshot field in slot 3"
    );
    let snapshot_line = unsafe { super::super::reml_field_access(snapshot, c"0".as_ptr()) };
    let snapshot_column = unsafe { super::super::reml_field_access(snapshot, c"1".as_ptr()) };
    let snapshot_fragment = unsafe { super::super::reml_field_access(snapshot, c"2".as_ptr()) };
    assert_eq!(
        unsafe { reml_unbox_i64(snapshot_line) },
        1,
        "invalid snapshot line should be 1 in the current bridge"
    );
    assert_eq!(
        unsafe { reml_unbox_i64(snapshot_column) },
        10,
        "invalid snapshot column should be 10 in the current bridge"
    );
    assert_eq!(
        unbox_string_value(snapshot_fragment),
        "service: [",
        "invalid snapshot fragment should preserve the failing YAML line in the current bridge"
    );
    let manifest_path = unsafe { super::super::reml_field_access(config_extension, c"4".as_ptr()) };
    assert!(
        !manifest_path.is_null(),
        "invalid config extension payload should expose a non-null manifest_path field in slot 4"
    );
    let manifest_path = unbox_string_value(manifest_path);
    assert!(
        PathBuf::from(&manifest_path).ends_with("tests/fixtures/config/config.invalid.yaml"),
        "invalid config extension should preserve manifest_path suffix in the current bridge"
    );
    let compatibility = unsafe { super::super::reml_field_access(config_extension, c"5".as_ptr()) };
    assert_eq!(
        unbox_string_value(compatibility),
        "yaml-stream-current",
        "invalid config extension should preserve compatibility in the current bridge"
    );
    let feature_guard = unsafe { super::super::reml_field_access(config_extension, c"6".as_ptr()) };
    let feature_guard = unsafe { &*(feature_guard as *const super::super::RemlArray) };
    assert_eq!(
        feature_guard.len, 1,
        "invalid config extension feature_guard should contain 1 entry"
    );
    let feature_guard_head = unsafe { *feature_guard.items.add(0) };
    assert_eq!(
        unbox_string_value(feature_guard_head),
        "config.parse.yaml-stream",
        "invalid config extension should preserve feature_guard[0] in the current bridge"
    );
    let diff = unsafe { super::super::reml_field_access(config_extension, c"7".as_ptr()) };
    let diff = unsafe { &*(diff as *const super::super::RemlArray) };
    assert_eq!(diff.len, 0, "invalid config extension diff should be empty");
}

pub(super) fn config_runtime_api_bridge_confirms_runtime_api_connectivity_and_apply_diff_oracle() {
    // This oracle keeps two responsibilities separate:
    // representative-level API connectivity and apply_diff semantics ownership.
    let valid_fixture =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/config/config.yaml");
    let path = boxed_leaked_string_value(valid_fixture.to_string_lossy().into_owned());
    let schema = build_schema_value("AppConfig");

    let loaded = unsafe { Config_u002Eload(path, schema) };
    assert!(
        unsafe { reml_is_ctor_Ok(loaded) },
        "Config.load should return Ok"
    );
    let loaded_payload = decode_ok_payload(loaded);

    let validated = unsafe { Config_u002Evalidate(loaded_payload, schema) };
    assert!(
        unsafe { reml_is_ctor_Ok(validated) },
        "Config.validate should accept the canonical runtime fixture"
    );

    let desired = build_runtime_config_value(
        "core-config-runtime-api",
        false,
        Some(2.0),
        Some("patched by apply_diff"),
    );
    let compared = unsafe { Config_u002Ecompare(loaded_payload, desired, schema) };
    assert!(
        unsafe { reml_is_ctor_Err(compared) },
        "Config.compare should surface a ChangeSet when values differ"
    );
    let diff = decode_err_payload(compared);
    let diff_entries = unsafe { super::super::reml_field_access(diff, c"1".as_ptr()) };
    let diff_entries = unsafe { &*(diff_entries as *const super::super::RemlArray) };
    assert!(
        diff_entries.len >= 3,
        "runtime config diff should expose multiple changed entries"
    );

    let applied = unsafe { Config_u002Eapply_diff(loaded_payload, diff) };
    assert!(
        unsafe { reml_is_ctor_Ok(applied) },
        "Config.apply_diff should accept the ChangeSet produced by compare"
    );
    let applied_payload = decode_ok_payload(applied);
    let applied_service =
        unsafe { super::super::reml_field_access(applied_payload, c"0".as_ptr()) };
    let applied_name = unsafe { super::super::reml_field_access(applied_service, c"1".as_ptr()) };
    assert_eq!(
        unbox_string_value(applied_name),
        "core-config-runtime-api",
        "Config.apply_diff should update service.name"
    );
    let applied_enabled =
        unsafe { super::super::reml_field_access(applied_service, c"3".as_ptr()) };
    assert!(
        !unsafe { reml_unbox_bool(applied_enabled) },
        "Config.apply_diff should update service.enabled"
    );
    let applied_timeout =
        unsafe { super::super::reml_field_access(applied_service, c"5".as_ptr()) };
    assert!(
        (unsafe { reml_unbox_float(applied_timeout) } - 2.0).abs() < f64::EPSILON,
        "Config.apply_diff should update service.timeout_seconds"
    );
}

pub(super) fn config_runtime_api_validate_rejects_invalid_fixture_value() {
    // Validation failure stays a runtime oracle concern, not a representative concern.
    let schema = build_schema_value("AppConfig");
    let invalid = build_runtime_config_value("", true, Some(1.5), None);
    let validated = unsafe { Config_u002Evalidate(invalid, schema) };
    assert!(
        unsafe { reml_is_ctor_Err(validated) },
        "Config.validate should reject an empty service.name"
    );
    let diagnostic = decode_err_payload(validated);
    let code = unsafe { super::super::reml_field_access(diagnostic, c"1".as_ptr()) };
    assert_eq!(
        unbox_string_value(code),
        "config.validate.invalid",
        "validate failure should preserve the current diagnostic code"
    );
}
