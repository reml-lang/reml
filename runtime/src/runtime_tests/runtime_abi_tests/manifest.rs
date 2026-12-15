//! Tests manifest results, rejection behavior, and ownership.
use super::*;

pub(super) fn manifest_load_validate_bridge_accepts_canonical_fixture() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let manifest_path =
        repo_root.join("spec/boundaries/cases/matrix/S1-1-B1_1-E06-dsl-export-manifest/reml.toml");
    let path = boxed_leaked_string_value(manifest_path.to_string_lossy().into_owned());

    let loaded = unsafe { Manifest_u002Eload_manifest(path) };
    if unsafe { reml_is_ctor_Err(loaded) } {
        let payload = decode_err_payload(loaded);
        let message = if payload.is_null() {
            "<null>".to_string()
        } else {
            let field = unsafe { super::super::reml_field_access(payload, c"0".as_ptr()) };
            if field.is_null() {
                "<missing-message>".to_string()
            } else {
                unbox_string_value(field)
            }
        };
        panic!("Manifest.load_manifest returned Err: {message}");
    }
    assert!(
        unsafe { reml_is_ctor_Ok(loaded) },
        "Manifest.load_manifest should accept canonical fixture"
    );
    let loaded_payload = decode_ok_payload(loaded);
    let loaded_manifest = unsafe { super::super::runtime_manifest_from_value(loaded_payload) }
        .expect("loaded manifest owner should decode through runtime facade");
    assert_eq!(
        loaded_manifest.project.name.0, "spec-matrix-dsl-export",
        "loaded manifest should preserve project.name"
    );
    assert!(
        loaded_manifest
            .manifest_path()
            .map(|path| {
                path.to_string_lossy()
                    .ends_with("spec/boundaries/cases/matrix/S1-1-B1_1-E06-dsl-export-manifest/reml.toml")
            })
            .unwrap_or(false),
        "loaded manifest should preserve canonical fixture path"
    );

    let validated = unsafe { Manifest_u002Evalidate_manifest(loaded_payload) };
    assert!(
        unsafe { reml_is_ctor_Ok(validated) },
        "Manifest.validate_manifest should accept loaded canonical fixture"
    );
}

pub(super) fn manifest_validate_bridge_rejects_null_handle() {
    let validated = unsafe { Manifest_u002Evalidate_manifest(std::ptr::null_mut()) };
    assert!(
        unsafe { reml_is_ctor_Err(validated) },
        "Manifest.validate_manifest should reject null handles"
    );
    let payload = decode_err_payload(validated);
    let code = unsafe { super::super::reml_field_access(payload, c"7".as_ptr()) };
    assert_eq!(
        unbox_string_value(code),
        "manifest.decode.invalid",
        "null manifest handle should preserve the decode invalid code"
    );
}

pub(super) fn manifest_declared_effects_bridge_accepts_sample_dsl() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let manifest_path =
        repo_root.join("spec/boundaries/cases/matrix/S1-1-B1_1-E06-dsl-export-manifest/reml.toml");
    let path = boxed_leaked_string_value(manifest_path.to_string_lossy().into_owned());

    let loaded = unsafe { Manifest_u002Eload_manifest(path) };
    assert!(
        unsafe { reml_is_ctor_Ok(loaded) },
        "Manifest.load_manifest should accept canonical fixture"
    );
    let manifest_handle = decode_ok_payload(loaded);
    let dsl = boxed_leaked_string_value("sample".into());
    let effects = unsafe { Manifest_u002Edeclared_effects(manifest_handle, dsl) };
    assert!(
        unsafe { reml_is_ctor_Ok(effects) },
        "Manifest.declared_effects should accept the sample dsl"
    );
    let effects_payload = decode_ok_payload(effects);
    let effects_list = super::super::Set_u002Eto_list(effects_payload);
    let effects_values = unsafe { super::super::runtime_collect_ptr_list(effects_list) };
    assert_eq!(
            effects_values.len(),
            0,
            "Manifest.declared_effects should preserve the current empty effect set for the canonical fixture"
        );
}

pub(super) fn manifest_update_signature_and_iter_dsl_bridge_preserve_fixed_lane() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let manifest_path =
        repo_root.join("spec/boundaries/cases/matrix/S1-1-B1_1-E06-dsl-export-manifest/reml.toml");
    let path = boxed_leaked_string_value(manifest_path.to_string_lossy().into_owned());

    let loaded = unsafe { Manifest_u002Eload_manifest(path) };
    assert!(
        unsafe { reml_is_ctor_Ok(loaded) },
        "Manifest.load_manifest should accept canonical fixture"
    );
    let manifest_handle = decode_ok_payload(loaded);
    let dsl = crate::parse::ffi::reml_string_t {
        data: "sample".as_ptr(),
        length: "sample".len() as i64,
    };

    let updated =
        unsafe { Manifest_u002Eupdate_dsl_signature(manifest_handle, dsl, std::ptr::null_mut()) };
    let updated_manifest = unsafe { super::super::runtime_manifest_from_value(updated) }
        .expect("Manifest.update_dsl_signature should return a typed snapshot");
    assert!(updated_manifest.dsl.contains_key("sample"));

    let iter = unsafe { Manifest_u002Eiter_dsl(updated) };
    let taken = super::super::Iter_u002Etake(iter, 1);
    let collected = super::super::Iter_u002Ecollect_list(taken);
    assert!(
        unsafe { reml_is_ctor_Ok(collected) },
        "Manifest.iter_dsl should stay collectable in the fixed lane"
    );
    let list = decode_collect_outcome_value(collected);
    let values = unsafe { super::super::runtime_collect_ptr_list(list) };
    assert!(
        !values.is_empty(),
        "Manifest.iter_dsl fixed lane should yield at least one named DSL entry"
    );
    let first = values[0];
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(first) },
        5,
        "Manifest.iter_dsl fixed lane should yield tuple payloads"
    );
    let dsl_name = unsafe {
        super::super::runtime_string_from_abi(super::super::reml_unbox_string(
            super::super::reml_tuple_get(first, 0),
        ))
    };
    assert_eq!(
        dsl_name, "sample",
        "Manifest.iter_dsl fixed lane should preserve the canonical DSL name in tuple slot 0"
    );
    let entry = unsafe { super::super::reml_tuple_get(first, 1) };
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(entry) },
        super::super::REML_TAG_RECORD,
        "Manifest.iter_dsl should materialize the full DslEntry record in tuple slot 1"
    );
    let entry_path = unsafe { super::super::reml_field_access(entry, c"0".as_ptr()) };
    assert_eq!(
        unbox_string_value(entry_path),
        "entry.reml",
        "DslEntry.entry should preserve the manifest-relative source path"
    );
    let entry_kind = unsafe { super::super::reml_field_access(entry, c"2".as_ptr()) };
    assert_eq!(
        unbox_string_value(entry_kind),
        "language",
        "DslEntry.kind should preserve the manifest category"
    );
}

pub(super) fn manifest_compiled_signature_constructor_survives_fixed_lane() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let manifest_path =
        repo_root.join("spec/boundaries/cases/matrix/S1-1-B1_1-E06-dsl-export-manifest/reml.toml");
    let path = boxed_leaked_string_value(manifest_path.to_string_lossy().into_owned());

    let loaded = unsafe { Manifest_u002Eload_manifest(path) };
    assert!(
        unsafe { reml_is_ctor_Ok(loaded) },
        "Manifest.load_manifest should accept canonical fixture"
    );
    let manifest_handle = decode_ok_payload(loaded);
    let signature = build_compiled_manifest_signature_value();

    let updated = unsafe {
        Manifest_u002Eupdate_dsl_signature(
            manifest_handle,
            crate::parse::ffi::reml_string_t {
                data: "sample".as_ptr(),
                length: "sample".len() as i64,
            },
            signature,
        )
    };
    let iter = unsafe { Manifest_u002Eiter_dsl(updated) };
    let taken = super::super::Iter_u002Etake(iter, 1);
    let collected = super::super::Iter_u002Ecollect_list(taken);
    assert!(
            unsafe { reml_is_ctor_Ok(collected) },
            "compiled signature constructor should not break update_dsl_signature / iter_dsl fixed lane"
        );
}

pub(super) fn encode_manifest_second_direct_abi_updates_typed_snapshot() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let manifest_path =
        repo_root.join("spec/boundaries/cases/matrix/S1-1-B1_1-E06-dsl-export-manifest/reml.toml");
    let path = boxed_leaked_string_value(manifest_path.to_string_lossy().into_owned());
    let loaded = super::super::reml_std_encode_manifest_load_manifest_v1(path);
    assert!(unsafe { reml_is_ctor_Ok(loaded) });
    let manifest = decode_ok_payload(loaded);
    assert!(unsafe {
        reml_is_ctor_Ok(super::super::reml_std_encode_manifest_validate_manifest_v1(
            manifest,
        ))
    });

    let dsl = boxed_string_value("sample");
    let signature = build_compiled_manifest_signature_value();
    unsafe { super::super::runtime_decode_dsl_export_signature(signature) }
        .expect("compiled DslExportSignature must decode");
    let updated =
        super::super::reml_std_encode_manifest_update_dsl_signature_v1(manifest, dsl, signature);
    let updated = unsafe { super::super::runtime_typed_manifest_from_value(updated) }
        .expect("canonical update must return a typed Manifest owner");
    let stored = updated.dsl["sample"].exports[0]
        .signature
        .as_ref()
        .expect("updated export signature");
    assert_eq!(stored["name"], "export_dsl");
    assert_eq!(stored["category"], "config");
    assert_eq!(stored["allows_effects"], serde_json::json!(["config"]));
}

pub(super) fn manifest_compiled_smoke_lane_survives_tuple_get_boundary() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let manifest_path =
        repo_root.join("spec/boundaries/cases/matrix/S1-1-B1_1-E06-dsl-export-manifest/reml.toml");
    let path = boxed_leaked_string_value(manifest_path.to_string_lossy().into_owned());

    let loaded = unsafe { Manifest_u002Eload_manifest(path) };
    assert!(
        unsafe { reml_is_ctor_Ok(loaded) },
        "Manifest.load_manifest should accept canonical fixture"
    );
    let manifest_handle = decode_ok_payload(loaded);
    let dsl = crate::parse::ffi::reml_string_t {
        data: "sample".as_ptr(),
        length: "sample".len() as i64,
    };
    let signature = build_compiled_manifest_signature_value();

    let updated = unsafe { Manifest_u002Eupdate_dsl_signature(manifest_handle, dsl, signature) };
    let iter = unsafe { Manifest_u002Eiter_dsl(updated) };
    let taken = super::super::Iter_u002Etake(iter, 1);
    let collected = super::super::Iter_u002Ecollect_list(taken);
    assert!(
        unsafe { reml_is_ctor_Ok(collected) },
        "compiled smoke lane should collect iter_dsl without tuple tag mismatch"
    );

    let dsl = boxed_leaked_string_value("sample".into());
    let effects = unsafe { Manifest_u002Edeclared_effects(updated, dsl) };
    assert!(
        unsafe { reml_is_ctor_Ok(effects) },
        "compiled smoke lane should reach declared_effects after update_dsl_signature / iter_dsl"
    );
}
