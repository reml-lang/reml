//! Tests trait code loading and linking for rejection order, ID adjustment, and mutations that remain after errors.
use super::{
    append_mir_array, append_unique_mir_array, load_verified_trait_code_artifacts,
    merge_mir_object, merge_trait_code_artifacts, offset_dict_ref_ids,
    refresh_mir_allocation_body_digests,
};
use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, TraitCodeArtifact, TraitEnvironmentArtifact,
    TRAIT_CODE_ARTIFACT_SCHEMA,
};
use reml_frontend::{
    parser::ParserDriver,
    typeck::{
        export_trait_environment, TraitArtifactFingerprints, TypecheckConfig, TypecheckDriver,
    },
};
use serde_json::{json, Value};
use std::{fs, path::PathBuf};
use tempfile::tempdir;
fn package() -> PackageIdentity {
    PackageIdentity {
        name: "linking".into(),
        resolved_version: "1.0.0".into(),
        source_identity: "path:linking".into(),
        checksum_sha256: "a".repeat(64),
    }
}
fn environment() -> TraitEnvironmentArtifact {
    let parsed = ParserDriver::parse("fn helper() -> Int64 { 1 }");
    let module = parsed.value.as_ref().unwrap();
    let report = TypecheckDriver::infer_module(Some(module), &TypecheckConfig::default());
    assert!(report.is_success());
    export_trait_environment(
        module,
        &report.typed_module,
        package(),
        "fixture",
        TraitArtifactFingerprints {
            compiler: "fixture".into(),
            stdlib: "fixture".into(),
            source: "fixture".into(),
        },
    )
    .unwrap()
}
fn code(mut module: Value, environment_hash: &str) -> TraitCodeArtifact {
    module["schema_version"] = json!(reml_mir::MIR_SCHEMA_VERSION);
    module["target_contract"] = json!(reml_mir::MirTargetContract::current());
    let mut code = TraitCodeArtifact {
        schema: TRAIT_CODE_ARTIFACT_SCHEMA.into(),
        package: package(),
        trait_environment_sha256: environment_hash.into(),
        mir_schema_version: reml_mir::MIR_SCHEMA_VERSION.into(),
        code_sha256: String::new(),
        required_package_code: Default::default(),
        module,
    };
    code.refresh_code_sha256().unwrap();
    code.validate().unwrap();
    code
}
fn load(
    environments: &[PathBuf],
    codes: &[PathBuf],
) -> Result<Vec<TraitCodeArtifact>, Box<dyn std::error::Error>> {
    load_verified_trait_code_artifacts(environments, codes, None)
}
#[test]
fn loader_keeps_empty_skip_environment_first_and_code_validation() {
    let root = tempdir().unwrap();
    let bad = root.path().join("bad.json");
    let absent = root.path().join("absent.json");
    fs::write(&bad, b"not JSON").unwrap();
    assert!(load(std::slice::from_ref(&bad), &[]).unwrap().is_empty());
    let environment_error =
        load(std::slice::from_ref(&bad), std::slice::from_ref(&absent)).unwrap_err();
    assert_eq!(
        environment_error
            .downcast_ref::<std::io::Error>()
            .unwrap()
            .kind(),
        std::io::ErrorKind::InvalidData
    );
    let code_error = load(&[], std::slice::from_ref(&bad)).unwrap_err();
    assert_eq!(
        code_error.downcast_ref::<std::io::Error>().unwrap().kind(),
        std::io::ErrorKind::InvalidData
    );
}
#[test]
fn loader_binds_environment_and_rejects_missing_hash_and_duplicate_in_order() {
    let root = tempdir().unwrap();
    let environment = environment();
    let hash = trait_artifact_sha256(&environment).unwrap();
    let code = code(json!({"functions": []}), &hash);
    let env_path = root.path().join("environment.json");
    let code_path = root.path().join("code.json");
    let wrong_path = root.path().join("wrong.json");
    fs::write(&env_path, environment.to_canonical_json().unwrap()).unwrap();
    fs::write(&code_path, code.to_canonical_json().unwrap()).unwrap();
    assert_eq!(
        load(
            std::slice::from_ref(&env_path),
            std::slice::from_ref(&code_path)
        )
        .unwrap()
        .as_slice(),
        std::slice::from_ref(&code)
    );
    assert!(load(&[], std::slice::from_ref(&code_path))
        .unwrap_err()
        .to_string()
        .contains("environment missing"));
    let mut wrong = code;
    wrong.trait_environment_sha256 = "f".repeat(64);
    fs::write(&wrong_path, wrong.to_canonical_json().unwrap()).unwrap();
    assert!(load(
        std::slice::from_ref(&env_path),
        std::slice::from_ref(&wrong_path)
    )
    .unwrap_err()
    .to_string()
    .contains("environment hash mismatch"));
    assert!(load(&[env_path], &[code_path, wrong_path])
        .unwrap_err()
        .to_string()
        .contains("duplicate trait code package"));
}
#[test]
fn dict_offsets_recurse_saturate_and_preserve_updates_before_invalid_id() {
    let mut value = json!({"dict_ref_ids": [0, u64::MAX], "nested": [{"impl_id":"x", "requirements":[], "id":2}]});
    offset_dict_ref_ids(&mut value, 3).unwrap();
    assert_eq!(value["dict_ref_ids"], json!([3, u64::MAX]));
    assert_eq!(value["nested"][0]["id"], 5);
    let mut invalid = json!({"dict_ref_ids":[1, false], "nested":{"dict_ref_ids":[2]}});
    assert_eq!(
        offset_dict_ref_ids(&mut invalid, 3)
            .unwrap_err()
            .to_string(),
        "dict_ref_id must be unsigned"
    );
    assert_eq!(invalid["dict_ref_ids"], json!([4, false]));
    assert_eq!(invalid["nested"]["dict_ref_ids"], json!([2]));
    let mut invalid_decl = json!({"impl_id":"x", "requirements":[], "id":false});
    assert_eq!(
        offset_dict_ref_ids(&mut invalid_decl, 1)
            .unwrap_err()
            .to_string(),
        "dict ref id must be unsigned"
    );
}
#[test]
fn arrays_move_deduplicate_and_keep_dependency_on_invalid_root() {
    let mut root = json!({"metadata":["a"]});
    let mut dependency = json!({"metadata":["b","a","b","c"]});
    append_unique_mir_array(&mut root, &mut dependency, "metadata").unwrap();
    assert_eq!(root["metadata"], json!(["a", "b", "c"]));
    assert_eq!(dependency["metadata"], json!([]));
    let mut wrong = json!({"metadata":null});
    dependency["metadata"] = json!(["kept"]);
    assert_eq!(
        append_mir_array(&mut wrong, &mut dependency, "metadata")
            .unwrap_err()
            .to_string(),
        "root MIR field is not an array: metadata"
    );
    assert_eq!(dependency["metadata"], json!(["kept"]));
    append_mir_array(&mut wrong, &mut json!({}), "absent").unwrap();
}
#[test]
fn impl_collision_keeps_first_and_call_collision_overwrites_before_error() {
    let mut root = json!({"impls":{"x":1},"qualified_calls":{"x":1}});
    let mut dependency = json!({"impls":{"x":2},"qualified_calls":{"x":2,"y":3}});
    merge_mir_object(&mut root, &mut dependency, "impls").unwrap();
    assert_eq!(root["impls"]["x"], 1);
    assert_eq!(
        merge_mir_object(&mut root, &mut dependency, "qualified_calls")
            .unwrap_err()
            .to_string(),
        "duplicate linked MIR identity: qualified_calls.x"
    );
    assert_eq!(root["qualified_calls"]["x"], 2);
    assert!(root["qualified_calls"].get("y").is_none());
    assert_eq!(dependency["qualified_calls"], json!({}));
}
#[test]
fn merge_uses_root_dict_count_and_all_field_groups_in_order() {
    let root_binding =
        json!({"name":"root.value","span":{"start":0,"end":1},"ty":"i64","function":"init_root"});
    let dep_binding =
        json!({"name":"dep.value","span":{"start":0,"end":1},"ty":"i64","function":"init_dep"});
    let mut root = json!({"functions":[{"name":"__reml_module_init"}],"active_patterns":[],"module_bindings":[root_binding.clone()],"externs":[],"plugin_bootstrap":[],"dsl_exports":[],"effect_declarations":[],"dict_refs":[{"id":0}],"impls":{},"qualified_calls":{},"metadata":["a"],"runtime_symbols":[]});
    let module = json!({"functions":[{"name":"dep","dict_ref_ids":[0]}],"active_patterns":[1],"module_bindings":[dep_binding.clone()],"externs":[3],"plugin_bootstrap":[4],"dsl_exports":[5],"effect_declarations":[6],"dict_refs":[{"impl_id":"x","requirements":[],"id":0}],"impls":{"x":7},"qualified_calls":{"x":8},"metadata":["a","b"],"runtime_symbols":[9,9]});
    let code = code(module, &"e".repeat(64));
    let module = code.module.clone();
    merge_trait_code_artifacts(&mut root, std::slice::from_ref(&code)).unwrap();
    assert_eq!(code.module, module);
    assert_eq!(root["functions"][0]["dict_ref_ids"], json!([1]));
    assert_eq!(root["functions"].as_array().unwrap().len(), 2);
    assert_eq!(root["functions"][1]["name"], "__reml_module_init");
    assert_eq!(root["module_bindings"], json!([dep_binding, root_binding]));
    assert_eq!(root["dict_refs"][1]["id"], 1);
    for (field, expected) in [
        ("active_patterns", 1),
        ("externs", 3),
        ("plugin_bootstrap", 4),
        ("dsl_exports", 5),
        ("effect_declarations", 6),
    ] {
        assert_eq!(root[field], json!([expected]));
    }
    assert_eq!(root["impls"]["x"], 7);
    assert_eq!(root["qualified_calls"]["x"], 8);
    assert_eq!(root["metadata"], json!(["a", "b"]));
    assert_eq!(root["runtime_symbols"], json!([9]));
}
#[test]
fn reseal_rejects_missing_functions_before_any_update() {
    let mut root = json!({"functions":null,"kept":1});
    assert_eq!(
        refresh_mir_allocation_body_digests(&mut root)
            .unwrap_err()
            .to_string(),
        "MIR functions must be an array"
    );
    assert_eq!(root, json!({"functions":null,"kept":1}));
}

#[test]
fn final_mir_allocation_digest_is_resealed_from_the_linked_body() {
    let mut mir = json!({
        "functions": [{
            "name": "main",
            "params": [],
            "return_type": "Int",
            "body": 0,
            "exprs": [{"id": 0, "kind": {"kind": "literal", "value": 0}}],
            "allocation_body_sha256": "stale"
        }]
    });
    refresh_mir_allocation_body_digests(&mut mir).expect("final MIR should be sealed");
    let function = &mir["functions"][0];
    let expected = reml_mir::mir_function_allocation_body_sha256(function)
        .expect("digest should be reproducible");
    assert_eq!(function["allocation_body_sha256"], expected);
    assert_ne!(function["allocation_body_sha256"], "stale");
}
