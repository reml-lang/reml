use super::*;

unsafe extern "C" {
    fn reml_std_io_open(path: *mut c_void) -> *mut c_void;
    fn reml_std_io_buffered_with_reader_v3(
        reader: *mut c_void,
        capacity: i64,
        read: *mut c_void,
    ) -> *mut c_void;
    fn reml_closure_new(environment: *mut c_void, entry: *mut c_void) -> *mut c_void;
    fn reml_closure__reml_std_io_file_reader_read_buffer_v2(
        environment: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void;
}

#[test]
fn compare_rejects_mutable_values_nested_in_config_records() {
    let schema = runtime_schema_into_ptr(RuntimeSchemaHandle::new(runtime_schema_from_descriptor(
        "mutable-record",
    )));
    unsafe {
        let int = reml_box_i64(1);
        let slot = crate::buffer_abi::reml_slot_new_checked_v1(int);
        dec_ref(int);
        let mut fields = [slot];
        let record = reml_record_from(1, fields.as_mut_ptr());
        dec_ref(slot);
        let result = reml_runtime_config_compare(record, record, schema, 7);
        assert!(reml_is_ctor_tag(result, RESULT_TAG_ERR));
        let diagnostic =
            runtime_guard_diagnostic_from_public(reml_adt_payload(result)).expect("diagnostic");
        assert_eq!(diagnostic.code, "config.compare.value_not_snapshotable");
        dec_ref(result);
        dec_ref(record);
    }
    reml_runtime_data_schema_release(schema);
}

unsafe fn record_with_int(value: i64) -> *mut c_void {
    let boxed = unsafe { reml_box_i64(value) };
    let mut fields = [boxed];
    let record = unsafe { reml_record_from(1, fields.as_mut_ptr()) };
    unsafe { dec_ref(boxed) };
    record
}

#[test]
fn compare_retains_typed_snapshots_and_requires_current_value_and_schema() {
    use crate::config_patch_abi::{CONFIG_CHANGED_TAG, CONFIG_UNCHANGED_TAG};
    let schema = runtime_schema_into_ptr(RuntimeSchemaHandle::new(runtime_schema_from_descriptor(
        "generic-record",
    )));
    let other_schema = runtime_schema_into_ptr(RuntimeSchemaHandle::new(
        runtime_schema_from_descriptor("updated-record"),
    ));
    let old = unsafe { record_with_int(1) };
    let equal = unsafe { record_with_int(1) };
    let new = unsafe { record_with_int(2) };
    let unchanged = reml_runtime_config_compare(old, equal, schema, 7);
    assert!(unsafe { reml_is_ctor_tag(unchanged, RESULT_TAG_OK) });
    assert!(unsafe { reml_is_ctor_tag(reml_adt_payload(unchanged), CONFIG_UNCHANGED_TAG) });

    let changed = reml_runtime_config_compare(old, new, schema, 7);
    assert!(unsafe { reml_is_ctor_tag(changed, RESULT_TAG_OK) });
    let comparison = unsafe { reml_adt_payload(changed) };
    assert!(unsafe { reml_is_ctor_tag(comparison, CONFIG_CHANGED_TAG) });
    let patch = unsafe { reml_adt_payload(comparison) };
    unsafe { inc_ref(patch) };
    unsafe {
        for value in [unchanged, changed, old, equal, new] {
            dec_ref(value);
        }
    }

    let applied = reml_runtime_config_apply_diff(unsafe { record_with_int(1) }, patch, schema, 7);
    assert!(unsafe { reml_is_ctor_tag(applied, RESULT_TAG_OK) });
    let output = unsafe { reml_adt_payload(applied) } as *const RuntimeConfigRecord;
    assert_eq!(unsafe { (*output).field_count }, 1);
    assert_eq!(unsafe { reml_unbox_i64(*(*output).values) }, 2);
    unsafe { dec_ref(applied) };

    for (value, schema, type_id, expected) in [
        (5, schema, 7, "config.apply_diff.conflict"),
        (2, schema, 7, "config.apply_diff.conflict"),
        (1, other_schema, 7, "config.patch.schema_mismatch"),
        (1, schema, 8, "config.patch.type_mismatch"),
    ] {
        let current = unsafe { record_with_int(value) };
        unsafe { inc_ref(current) };
        let rejected = reml_runtime_config_apply_diff(current, patch, schema, type_id);
        assert!(unsafe { reml_is_ctor_tag(rejected, RESULT_TAG_ERR) });
        let diagnostic =
            unsafe { runtime_guard_diagnostic_from_public(reml_adt_payload(rejected)) }
                .expect("diagnostic");
        assert_eq!(diagnostic.code, expected);
        let value_after_rejection =
            unsafe { reml_unbox_i64(*(*current.cast::<RuntimeConfigRecord>()).values) };
        assert_eq!(value_after_rejection, value);
        unsafe { dec_ref(rejected) };
        unsafe { dec_ref(current) };
    }
    unsafe { dec_ref(patch) };
    reml_runtime_data_schema_release(other_schema);
    reml_runtime_data_schema_release(schema);
}

#[test]
fn load_validate_and_parse_stream_share_schema_type_identity() {
    let temp = tempfile::NamedTempFile::new().expect("config temp file");
    std::fs::write(temp.path(), "service:\n  port: 8080\nenabled: true\n")
        .expect("write yaml fixture");
    let path = unsafe { runtime_box_string(&temp.path().to_string_lossy()) };
    let schema = runtime_schema_into_ptr(RuntimeSchemaHandle::new(runtime_schema_from_descriptor(
        "AppConfig",
    )));
    let type_id = 0xA770_C0F1_600D_u64;

    let loaded = reml_runtime_config_load(path, schema, type_id);
    assert!(unsafe { reml_is_ctor_tag(loaded, RESULT_TAG_OK) });
    let value = unsafe { reml_adt_payload(loaded) };
    let validated = reml_runtime_config_validate(value, schema, type_id);
    assert!(unsafe { reml_is_ctor_tag(validated, RESULT_TAG_OK) });

    let opened = unsafe { reml_std_io_open(path) };
    assert!(unsafe { reml_is_ctor_tag(opened, RESULT_TAG_OK) });
    let reader = unsafe { reml_adt_payload(opened) };
    // Generated code builds the reader this way.
    let read = unsafe {
        reml_closure_new(
            std::ptr::null_mut(),
            reml_closure__reml_std_io_file_reader_read_buffer_v2 as *mut c_void,
        )
    };
    let buffered = unsafe { reml_std_io_buffered_with_reader_v3(reader, 4096, read) };
    unsafe { dec_ref(read) };
    assert!(unsafe { reml_is_ctor_tag(buffered, RESULT_TAG_OK) });
    let reader = unsafe { reml_adt_payload(buffered) };
    let parsed = reml_runtime_config_parse_yaml_stream(reader, schema, type_id);
    assert!(unsafe { reml_is_ctor_tag(parsed, RESULT_TAG_OK) });

    let mismatch = reml_runtime_config_validate(value, schema, type_id + 1);
    assert!(unsafe { reml_is_ctor_tag(mismatch, RESULT_TAG_ERR) });
    assert_eq!(
        unsafe { p50_errors_record_fields(reml_adt_payload(mismatch), 23) }
            .expect("public Diagnostic")
            .len(),
        23
    );

    unsafe {
        dec_ref(mismatch);
        dec_ref(parsed);
        dec_ref(buffered);
        dec_ref(opened);
        dec_ref(validated);
        dec_ref(loaded);
        dec_ref(path);
    }
    reml_runtime_data_schema_release(schema);
}
