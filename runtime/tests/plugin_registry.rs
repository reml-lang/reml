use reml_runtime::config::{
    parse_registry_plugin_metadata_json, parse_registry_plugin_metadata_value,
    RegistryPluginMetadataError,
};
use serde_json::json;

#[test]
fn registry_plugin_metadata_converts_canonical_runtime_artifacts() {
    let metadata = parse_registry_plugin_metadata_value(&json!({
        "name": "plugin.demo",
        "version": "0.3.1",
        "plugin": {
            "plugin_id": "plugin.demo",
            "plugin_version": "0.3.1",
            "capabilities": ["plugin.demo.audit"],
            "stage": "at_least:beta",
            "entrypoints": ["plugin.echo"],
            "abi_version": "reml.bytes.v1",
            "runtime_artifacts": [
                {
                    "kind": "wasm",
                    "target": "wasm32-wasip2",
                    "path_or_uri": "https://registry.example/plugins/demo.wasm",
                    "digest": "sha256:deadbeef",
                    "signature": "sig-artifact",
                    "capability_profile": "safe",
                    "stage_requirement": {"Exact": "stable"}
                }
            ],
            "signature": {
                "scheme": "ed25519",
                "value": "sig-metadata"
            }
        }
    }))
    .expect("canonical metadata should parse");

    assert_eq!(metadata.plugin_id.as_deref(), Some("plugin.demo"));
    assert_eq!(metadata.plugin_version.as_deref(), Some("0.3.1"));
    assert_eq!(metadata.stage.as_deref(), Some("at_least:beta"));
    assert_eq!(metadata.entrypoints, ["plugin.echo"]);
    assert_eq!(metadata.abi_version.as_deref(), Some("reml.bytes.v1"));
    assert_eq!(metadata.runtime_artifacts.len(), 1);
    assert!(!metadata.uses_legacy_module_path());
    let artifact = &metadata.runtime_artifacts[0];
    assert_eq!(artifact.kind, "wasm");
    assert_eq!(artifact.target, "wasm32-wasip2");
    assert_eq!(
        artifact.path_or_uri,
        "https://registry.example/plugins/demo.wasm"
    );
    assert_eq!(artifact.digest.as_deref(), Some("sha256:deadbeef"));
    assert_eq!(artifact.signature.as_deref(), Some("sig-artifact"));
    assert_eq!(artifact.capability_profile.as_deref(), Some("safe"));
    assert!(artifact.stage_requirement.is_some());
}

#[test]
fn registry_plugin_metadata_rejects_legacy_module_path() {
    let error = parse_registry_plugin_metadata_json(
        r#"
{
  "plugin": {
    "plugin_id": "plugin.legacy",
    "plugin_version": "0.2.0",
    "capabilities": ["plugin.legacy.run"],
    "stage": "at_least:alpha",
    "module_path": "plugins/legacy/plugin.wasm",
    "signature": {"scheme":"ed25519","value":"sig-legacy"}
  }
}
"#,
    )
    .expect_err("legacy metadata should be rejected");

    assert!(matches!(
        error,
        RegistryPluginMetadataError::LegacyModulePath
    ));
}

#[test]
fn registry_plugin_metadata_rejects_top_level_legacy_carrier() {
    let error = parse_registry_plugin_metadata_value(&json!({
        "plugin_id": "plugin.legacy",
        "plugin_version": "0.2.0"
    }))
    .expect_err("top-level legacy carrier must be rejected");
    assert!(matches!(error, RegistryPluginMetadataError::Deserialize(_)));
}

#[test]
fn registry_plugin_metadata_reports_missing_signature() {
    let err = parse_registry_plugin_metadata_value(&json!({
        "plugin": {
            "plugin_id": "plugin.demo",
            "plugin_version": "1.0.0",
            "capabilities": [],
            "stage": "at_least:beta",
            "runtime_artifacts": [
                {
                    "kind": "wasm",
                    "target": "wasm32-wasip2",
                    "path_or_uri": "plugins/demo/plugin.wasm",
                    "digest": "sha256:deadbeef",
                    "signature": "sig-artifact",
                    "capability_profile": "safe",
                    "stage_requirement": {"Exact": "stable"}
                }
            ]
        }
    }))
    .expect_err("signature should be required");

    match err {
        RegistryPluginMetadataError::MissingField { field } => {
            assert_eq!(field, "signature");
        }
        other => panic!("unexpected error: {other:?}"),
    }
}
