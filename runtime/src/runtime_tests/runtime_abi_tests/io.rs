//! Tests I/O results, rejection behavior, and ownership.
use super::*;

#[test]
fn io_copy_bridge_owns_result_payloads_on_success_and_failure() {
    let fixture_id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock should be after unix epoch")
        .as_nanos();
    let fixture_root = std::env::temp_dir().join(format!(
        "reml-runtime-io-copy-{}-{fixture_id}",
        std::process::id()
    ));
    let source_path = fixture_root.join("source.bin");
    let destination_path = fixture_root.join("destination.bin");
    let missing_path = fixture_root.join("missing.bin");
    std::fs::create_dir_all(&fixture_root).expect("fixture root should be created");
    let fixture = [0_u8, 1, 2, 0xfe, 0xff];
    std::fs::write(&source_path, fixture).expect("source fixture should be written");

    let source = boxed_leaked_string_value(source_path.to_string_lossy().into_owned());
    let destination = boxed_leaked_string_value(destination_path.to_string_lossy().into_owned());
    let copied = super::super::reml_runtime_io_copy(source, destination);
    assert!(unsafe { reml_is_ctor_Ok(copied) });
    assert_eq!(
        unsafe { reml_unbox_i64(decode_ok_payload(copied)) },
        fixture.len() as i64
    );
    assert_eq!(
        std::fs::read(&destination_path).expect("destination should be readable"),
        fixture
    );

    let missing = boxed_leaked_string_value(missing_path.to_string_lossy().into_owned());
    let failed = super::super::reml_runtime_io_copy(missing, destination);
    assert!(unsafe { reml_is_ctor_Err(failed) });
    let diagnostic = decode_err_payload(failed);
    assert_eq!(
        unsafe { crate::reml_get_type_tag(diagnostic) },
        super::super::REML_TAG_RECORD
    );
    let io_error = unsafe { &*(diagnostic as *const super::super::RemlRecord) };
    assert_eq!(io_error.field_count, 5);
    assert!(unsafe { *io_error.values.add(4) }.is_null());
    assert!(unsafe { reml_is_ctor_tag(*io_error.values, 0) });
    assert!(unbox_string_value(unsafe { *io_error.values.add(1) })
        .starts_with("copy could not open source"));

    unsafe {
        crate::dec_ref(failed);
        crate::dec_ref(missing);
        crate::dec_ref(copied);
        crate::dec_ref(destination);
        crate::dec_ref(source);
    }
    std::fs::remove_dir_all(&fixture_root).expect("fixture root should be removed");
}

#[test]
fn io_metadata_bridge_exposes_size_and_permissions_handles_for_canonical_fixture() {
    let fixture_id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock should be after unix epoch")
        .as_nanos();
    let fixture_root = std::env::temp_dir().join(format!(
        "reml-runtime-io-metadata-{}-{fixture_id}",
        std::process::id()
    ));
    let src = fixture_root.join("input.txt");
    let dst = fixture_root.join("sandbox-root").join("output.txt");
    std::fs::create_dir_all(&fixture_root).expect("fixture root should be created");
    std::fs::create_dir_all(dst.parent().expect("destination should have a parent"))
        .expect("destination root should be created");
    let fixture_bytes = b"runtime_entry file copy fixture\n";
    std::fs::write(&src, fixture_bytes).expect("canonical input fixture should be created");

    crate::io::copy_runtime_bridge_paths(&src, &dst)
        .expect("canonical fixture should copy before metadata bridge inspection");

    let path = boxed_leaked_string_value(dst.to_string_lossy().into_owned());
    let metadata = super::super::reml_runtime_io_metadata(path);
    assert!(
        unsafe { reml_is_ctor_Ok(metadata) },
        "metadata bridge should return Ok for copied destination"
    );
    let metadata_payload = decode_ok_payload(metadata);
    assert!(
        !metadata_payload.is_null(),
        "metadata bridge should return a non-null metadata handle"
    );
    unsafe { crate::dec_ref(path) };
    assert_eq!(
        unsafe { crate::reml_get_type_tag(metadata_payload) },
        super::super::REML_TAG_RECORD,
        "metadata providers should share the canonical record carrier"
    );

    let modified =
        unsafe { super::super::p50_errors_record_fields(metadata_payload, 4) }.unwrap()[2];
    let modified = unsafe { crate::time::carrier::timestamp_from_record(modified) }
        .expect("the modification time should use the Timestamp layout");
    assert!(modified.seconds() > 0);

    let size_value = super::super::reml_runtime_io_metadata_size(metadata_payload);
    assert!(
        !size_value.is_null(),
        "metadata_size accessor should return a boxed size value"
    );
    assert_eq!(
        unsafe { reml_unbox_i64(size_value) },
        fixture_bytes.len() as i64,
        "metadata_size accessor should expose canonical fixture size"
    );

    let permissions_value = super::super::reml_runtime_io_metadata_permissions(metadata_payload);
    assert!(
        !permissions_value.is_null(),
        "metadata_permissions accessor should return a non-null permissions handle"
    );
    assert_eq!(
        unsafe { crate::reml_get_type_tag(permissions_value) },
        super::super::REML_TAG_RECORD,
        "permissions should use the nested record carrier"
    );

    let unix_mode = super::super::reml_runtime_io_permissions_unix_mode(permissions_value);
    #[cfg(target_family = "unix")]
    assert!(
        !unix_mode.is_null(),
        "unix_mode accessor should expose the current unix subset"
    );
    #[cfg(target_family = "unix")]
    assert!(
        unsafe { reml_unbox_i64(unix_mode) } > 0,
        "unix_mode accessor should expose a positive current unix subset"
    );
    #[cfg(not(target_family = "unix"))]
    assert!(
        unix_mode.is_null(),
        "unix_mode accessor should stay null on non-unix targets"
    );

    let windows_attributes =
        super::super::reml_runtime_io_permissions_windows_attributes(permissions_value);
    #[cfg(target_family = "windows")]
    assert!(
        !windows_attributes.is_null(),
        "windows_attributes accessor should expose the current windows subset"
    );
    #[cfg(not(target_family = "windows"))]
    assert!(
        windows_attributes.is_null(),
        "windows_attributes accessor should stay null outside windows targets"
    );

    unsafe {
        crate::dec_ref(windows_attributes);
        crate::dec_ref(unix_mode);
        crate::dec_ref(permissions_value);
        crate::dec_ref(size_value);
        crate::dec_ref(metadata);
    }

    std::fs::remove_dir_all(&fixture_root).expect("temporary fixture should be removed");
}

#[test]
fn io_metadata_bridge_preserves_not_found_error_contract() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let missing = repo_root
        .join("reports")
        .join("build-artifacts")
        .join("stdlib-rebuild-pipeline")
        .join("core-io-file-copy")
        .join("runtime-fixture")
        .join("missing-metadata.txt");
    let path = boxed_leaked_string_value(missing.to_string_lossy().into_owned());
    let result = super::super::reml_runtime_io_metadata(path);
    assert!(
        unsafe { reml_is_ctor_Err(result) },
        "missing metadata path should preserve Err contract"
    );
    let error = decode_err_payload(result);
    assert_eq!(
        unsafe { crate::reml_get_type_tag(error) },
        super::super::REML_TAG_RECORD,
        "metadata errors should use the declared IoError record"
    );
    let fields = unsafe { super::super::p50_errors_record_fields(error, 5) }.unwrap();
    assert!(unsafe { super::super::reml_is_ctor_tag(fields[0], 0) });
    assert_eq!(fields[2], path, "the error should name the path");
    assert_eq!(unbox_string_value(fields[3]), "metadata");
    unsafe {
        crate::dec_ref(result);
        crate::dec_ref(path);
    }
}
