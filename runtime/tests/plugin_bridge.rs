use reml_runtime::{
    runtime::bridge::RuntimeBridgeRegistry,
    runtime::plugin::PluginError,
    runtime::plugin_bridge::{
        NativePluginExecutionBridge, NativePluginTestBridge, PluginExecutionBridge, PluginInstance,
        PluginInvokeRequest,
    },
    stage::{StageId, StageRequirement},
};

#[test]
fn native_test_bridge_invokes_echo_entrypoint() {
    let bridge = NativePluginTestBridge::new();
    let instance = PluginInstance {
        plugin_id: "plugin.demo".to_string(),
    };
    let request = PluginInvokeRequest {
        entrypoint: "plugin.echo".to_string(),
        payload: vec![1, 2, 3],
    };
    let response = bridge
        .invoke(&instance, request)
        .expect("plugin.echo should respond");
    assert_eq!(response.payload, vec![1, 2, 3]);
}

#[test]
fn production_native_bridge_rejects_calls_without_a_loaded_plugin() {
    let bridge = NativePluginExecutionBridge::new();
    let instance = PluginInstance {
        plugin_id: "plugin.demo".to_string(),
    };
    let error = bridge
        .invoke(
            &instance,
            PluginInvokeRequest {
                entrypoint: "plugin.echo".to_string(),
                payload: vec![1, 2, 3],
            },
        )
        .expect_err("production native bridge must not dispatch a test entrypoint");
    let unload_error = bridge
        .unload(instance)
        .expect_err("ロードしていないプラグインは終了できない");
    for error in [error, unload_error] {
        if reml_contracts::native_plugin::host_target().is_some() {
            assert!(matches!(error, PluginError::NotLoaded { .. }));
        } else {
            assert!(matches!(
                error,
                PluginError::InvocationFailed {
                    code: reml_runtime::runtime::plugin::PluginInvokeErrorCode::NativeUnsupported,
                    ..
                }
            ));
        }
    }
}

#[cfg(reml_native_plugin_host)]
#[test]
fn native_bridge_keeps_one_state_and_checks_the_versioned_boundary() {
    use reml_runtime::{
        config::manifest::decode_manifest,
        runtime::{
            plugin::PluginInvokeErrorCode,
            plugin_bridge::{
                PluginLoadRequest, PluginSandboxConstraint, PluginSandboxFileAccess,
                PluginSandboxNetworkAccess,
            },
        },
    };
    use sha2::{Digest, Sha256};
    use std::{path::Path, process::Command};

    let directory = tempfile::tempdir().unwrap();
    let image = directory
        .path()
        .join(format!("fixture.{}", std::env::consts::DLL_EXTENSION));
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/native-plugin-v1.rs");
    let built = Command::new("rustc")
        .args(["--edition", "2021", "--crate-type", "cdylib", "-o"])
        .arg(&image)
        .arg(source)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let manifest = decode_manifest(
        r#"[project]
name = "plugin.native.fixture"
version = "0.1.0"
kind = "plugin"
[plugin]
entrypoints = ["fixture.count", "fixture.echo", "fixture.invalid_length", "fixture.close_failure"]
abi_version = "reml.native.v1"
[run.target]
capabilities = [{ id = "plugin.native.fixture", stage = "experimental", declared_effects = ["native"] }]
"#,
        &directory.path().join("reml.toml"),
    ).unwrap();
    let digest = format!(
        "sha256:{:x}",
        Sha256::digest(std::fs::read(&image).unwrap())
    );
    let bridge = NativePluginExecutionBridge::new();
    let load = |digest| {
        bridge.load(PluginLoadRequest {
            manifest: &manifest,
            bundle_hash: None,
            module_path: Some(&image),
            expected_module_digest: Some(digest),
            sandbox_constraint: PluginSandboxConstraint {
                capability_class: reml_runtime::capability::PluginCapabilityClass::Privileged,
                network_access: PluginSandboxNetworkAccess::None,
                file_access: PluginSandboxFileAccess::None,
                memory_limit_mb: None,
                cpu_limit_millis: None,
                audit_required_satisfied: true,
                approval_token_present: true,
            },
        })
    };
    assert!(matches!(
        load("sha256:changed"),
        Err(PluginError::InvocationFailed {
            code: PluginInvokeErrorCode::NativeIntegrityMismatch,
            ..
        })
    ));
    let instance = load(&digest).unwrap();
    let unchanged = instance.clone();
    let invoke = |entrypoint: &str, payload| {
        bridge.invoke(
            &unchanged,
            PluginInvokeRequest {
                entrypoint: entrypoint.into(),
                payload,
            },
        )
    };
    assert_eq!(invoke("fixture.count", vec![]).unwrap().payload, b"1");
    assert_eq!(invoke("fixture.count", vec![]).unwrap().payload, b"2");
    assert!(matches!(
        invoke("fixture.unknown", vec![]),
        Err(PluginError::InvocationFailed {
            code: PluginInvokeErrorCode::EntrypointNotAllowed,
            ..
        })
    ));
    assert!(matches!(
        invoke("fixture.invalid_length", vec![]),
        Err(PluginError::InvocationFailed {
            code: PluginInvokeErrorCode::InvalidResponseLength,
            ..
        })
    ));
    assert_eq!(
        invoke("fixture.echo", vec![0, 255]).unwrap().payload,
        [0, 255]
    );
    invoke("fixture.close_failure", vec![]).unwrap();
    assert!(matches!(
        bridge.unload(instance),
        Err(PluginError::InvocationFailed {
            code: PluginInvokeErrorCode::NativeCloseFailed,
            ..
        })
    ));
    assert!(matches!(
        invoke("fixture.count", vec![]),
        Err(PluginError::NotLoaded { .. })
    ));
    assert!(matches!(
        bridge.unload(unchanged),
        Err(PluginError::NotLoaded { .. })
    ));
}

#[test]
fn plugin_error_into_diagnostic_includes_bridge_metadata() {
    let registry = RuntimeBridgeRegistry::global();
    registry.clear();
    registry.record_stage_probe(
        "plugin.demo.invoke",
        StageRequirement::AtLeast(StageId::Beta),
        StageId::Stable,
    );
    let diagnostic = PluginError::VerificationFailed {
        message: "bad".to_string(),
    }
    .into_diagnostic_with_bridge(Some("plugin::invoke"), Some("plugin.demo.invoke"));

    assert_eq!(
        diagnostic
            .audit_metadata
            .get("bridge.stage.required")
            .and_then(|value| value.as_str()),
        Some("at_least beta")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("bridge.stage.actual")
            .and_then(|value| value.as_str()),
        Some("stable")
    );
}
