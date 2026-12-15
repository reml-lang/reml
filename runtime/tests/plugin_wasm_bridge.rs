use std::fs;
use std::path::{Path, PathBuf};

use tempfile::tempdir;

use reml_runtime::{
    capability::registry::reset_for_tests,
    capability::{CapabilityRegistry, PluginCapabilityClass},
    runtime::{
        bridge::RuntimeBridgeRegistry,
        plugin::{PluginError, PluginInvokeErrorCode, PluginLoader},
        plugin_bridge::{
            PluginExecutionBridge, PluginInstance, PluginInvokeRequest, PluginLoadRequest,
            PluginSandboxConstraint, PluginSandboxFileAccess, PluginSandboxNetworkAccess,
            PluginWasmBridge,
        },
        plugin_public_invoke::{bootstrap_public_wasm_plugin, invoke_public_wasm_plugin},
    },
    stage::StageRequirement,
};

fn write_plugin_manifest(dir: &Path) -> PathBuf {
    let plugin_dir = dir.join("plugin");
    fs::create_dir_all(&plugin_dir).expect("plugin dir");
    let manifest_path = plugin_dir.join("reml.toml");
    fs::write(
        &manifest_path,
        r#"
[project]
name = "plugin.demo"
version = "0.1.0"
kind = "plugin"

[plugin]
entrypoints = ["plugin.echo"]
abi_version = "reml.bytes.v1"

[run.target]
capabilities = [
  { id = "plugin.demo.audit", stage = "beta", declared_effects = ["audit"] }
]
"#,
    )
    .expect("write manifest");
    manifest_path
}

fn write_wasm_module(dir: &Path) -> PathBuf {
    write_wasm_from_wat(
        dir,
        r#"(module
  (memory (export "memory") 1)
  (func (export "reml_plugin_abi_version") (result i32)
    i32.const 1)
  (func (export "plugin.echo") (param i32 i32) (result i32)
    local.get 1)
)"#,
    )
}

fn write_wasm_from_wat(dir: &Path, source: &str) -> PathBuf {
    let module_path = dir.join("plugin").join("plugin.wasm");
    let wasm = wat::parse_str(source).expect("valid wat");
    fs::write(&module_path, wasm).expect("write wasm");
    module_path
}

fn public_bootstrap_payload(manifest_path: &Path, module_path: &Path) -> serde_json::Value {
    let module_bytes = fs::read(module_path).expect("module bytes");
    serde_json::json!({
        "schema_version": "reml.plugin.install-cache/1",
        "plugin_id": "plugin.demo",
        "plugin_version": "0.1.0",
        "bundle_hash": "sha256:bundle",
        "manifest_path": manifest_path.to_string_lossy(),
        "capabilities": [{
            "id": "plugin.demo.audit",
            "stage": "beta",
            "declared_effects": ["audit"]
        }],
        "entrypoints": ["plugin.echo"],
        "abi_version": "reml.bytes.v1",
        "runtime_artifacts": [{
            "kind": "wasm",
            "target": "native",
            "path_or_uri": module_path.to_string_lossy(),
            "digest": compute_hash(&module_bytes),
            "capability_profile": "safe"
        }],
        "integrity_status": "integrity_checked",
        "policy_mode": "strict"
    })
}

#[test]
fn public_wasm_bootstrap_invokes_allowlisted_echo() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let dir = tempdir().expect("tempdir");
    let manifest_path = write_plugin_manifest(dir.path());
    let module_path = write_wasm_module(dir.path());
    let payload = public_bootstrap_payload(&manifest_path, &module_path);

    bootstrap_public_wasm_plugin(&payload).expect("public bootstrap");
    let response =
        invoke_public_wasm_plugin("plugin.demo", "plugin.echo", b"public-round-trip".to_vec())
            .expect("public invoke");
    assert_eq!(response, b"public-round-trip");
    assert!(matches!(
        invoke_public_wasm_plugin("plugin.demo", "plugin.echo", Vec::new()),
        Err(PluginError::NotLoaded { .. })
    ));
}

#[test]
fn public_wasm_invoke_fails_closed_for_untrusted_state_and_unknown_entrypoint() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let dir = tempdir().expect("tempdir");
    let manifest_path = write_plugin_manifest(dir.path());
    let module_path = write_wasm_module(dir.path());
    let mut payload = public_bootstrap_payload(&manifest_path, &module_path);
    payload["integrity_status"] = serde_json::Value::String("skipped".into());
    assert_eq!(
        bootstrap_public_wasm_plugin(&payload).expect_err("unchecked state must fail"),
        "runtime.plugin.invoke.integrity_not_checked"
    );

    payload["integrity_status"] = serde_json::Value::String("integrity_checked".into());
    bootstrap_public_wasm_plugin(&payload).expect("trusted bootstrap");
    let error = invoke_public_wasm_plugin("plugin.demo", "plugin.unknown", Vec::new())
        .expect_err("unknown entrypoint must fail");
    assert!(matches!(
        error,
        PluginError::InvocationFailed {
            code: PluginInvokeErrorCode::EntrypointNotAllowed,
            ..
        }
    ));
}

fn try_load_wasm(
    dir: &Path,
    source: &str,
    memory_limit_mb: u64,
    cpu_limit_millis: u64,
) -> Result<(PluginWasmBridge, PluginInstance), PluginError> {
    write_plugin_manifest(dir);
    write_wasm_from_wat(dir, source);
    let bundle_path = write_bundle(dir);
    let loader = PluginLoader::new();
    let bundle = loader
        .load_bundle_manifest(&bundle_path)
        .expect("bundle should load");
    let manifest = bundle
        .plugins
        .first()
        .expect("plugin manifest should exist");
    let module = bundle
        .module_info_for(&manifest.project.name.0)
        .expect("module info should exist");
    let bridge = PluginWasmBridge::new();
    let instance = bridge.load(PluginLoadRequest {
        manifest,
        bundle_hash: bundle.bundle_hash.as_deref(),
        module_path: Some(module.module_path.as_path()),
        expected_module_digest: module.expected_digest.as_deref(),
        sandbox_constraint: PluginSandboxConstraint {
            capability_class: PluginCapabilityClass::Safe,
            network_access: PluginSandboxNetworkAccess::None,
            file_access: PluginSandboxFileAccess::ReadOnlyScoped,
            memory_limit_mb: Some(memory_limit_mb),
            cpu_limit_millis: Some(cpu_limit_millis),
            audit_required_satisfied: true,
            approval_token_present: false,
        },
    })?;
    Ok((bridge, instance))
}

fn invoke_echo(
    bridge: &PluginWasmBridge,
    instance: &PluginInstance,
    payload: Vec<u8>,
) -> Result<Vec<u8>, PluginError> {
    bridge
        .invoke(
            instance,
            PluginInvokeRequest {
                entrypoint: "plugin.echo".to_string(),
                payload,
            },
        )
        .map(|response| response.payload)
}

fn write_bundle(dir: &Path) -> PathBuf {
    let bundle_path = dir.join("bundle.json");
    fs::write(
        &bundle_path,
        r#"
{
  "bundle_id": "bundle.demo",
  "bundle_version": "0.1.0",
  "plugins": [
    { "manifest_path": "plugin/reml.toml", "runtime_artifacts": [{"kind":"wasm","target":"native","path_or_uri":"plugin/plugin.wasm"}] }
  ]
}
"#,
    )
    .expect("write bundle");
    bundle_path
}

fn write_runtime_artifacts_bundle(dir: &Path, module_digest: &str) -> PathBuf {
    let bundle_path = dir.join("bundle_runtime_artifacts.json");
    fs::write(
        &bundle_path,
        format!(
            r#"
{{
  "bundle_id": "bundle.demo",
  "bundle_version": "0.1.0",
  "plugins": [
    {{
      "manifest_path": "plugin/reml.toml",
      "runtime_artifacts": [
        {{
          "kind": "wasm",
          "target": "native",
          "path_or_uri": "plugin/plugin.wasm",
          "digest": "{module_digest}"
        }}
      ]
    }}
  ]
}}
"#
        ),
    )
    .expect("write runtime_artifacts bundle");
    bundle_path
}

fn compute_hash(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for value in digest.as_slice() {
        out.push(hex_nibble(value >> 4));
        out.push(hex_nibble(value & 0x0f));
    }
    format!("sha256:{out}")
}

fn hex_nibble(value: u8) -> char {
    match value {
        0..=9 => (b'0' + value) as char,
        10..=15 => (b'a' + (value - 10)) as char,
        _ => '0',
    }
}

#[test]
fn wasm_bridge_invokes_artifact_with_bundle_owned_digest() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    let module_path = write_wasm_module(dir.path());
    let bundle_path = write_bundle(dir.path());

    let loader = PluginLoader::new();
    let bundle = loader
        .load_bundle_manifest(&bundle_path)
        .expect("bundle should load");
    assert!(
        !bundle.uses_legacy_module_path(),
        "runtime_artifacts は正準入力として扱う"
    );
    let manifest = bundle
        .plugins
        .first()
        .expect("plugin manifest should exist");
    loader
        .register_manifest(manifest)
        .expect("capabilities should register");
    let module = bundle
        .module_info_for(&manifest.project.name.0)
        .expect("module info should exist");
    assert!(
        !module.legacy_format,
        "runtime_artifacts に旧形式フラグを付けない"
    );

    let bridge = PluginWasmBridge::new();
    let instance = bridge
        .load(PluginLoadRequest {
            manifest,
            bundle_hash: bundle.bundle_hash.as_deref(),
            module_path: Some(module.module_path.as_path()),
            expected_module_digest: module.expected_digest.as_deref(),
            sandbox_constraint: PluginSandboxConstraint {
                capability_class: PluginCapabilityClass::Safe,
                network_access: PluginSandboxNetworkAccess::None,
                file_access: PluginSandboxFileAccess::ReadOnlyScoped,
                memory_limit_mb: Some(256),
                cpu_limit_millis: Some(1000),
                audit_required_satisfied: true,
                approval_token_present: false,
            },
        })
        .expect("wasm bridge load should succeed");

    let response = bridge
        .invoke(
            &instance,
            PluginInvokeRequest {
                entrypoint: "plugin.echo".to_string(),
                payload: vec![1, 2, 3],
            },
        )
        .expect("wasm invoke should succeed");
    assert_eq!(response.payload, vec![1, 2, 3]);

    let record = RuntimeBridgeRegistry::global()
        .latest_stage_record("plugin.demo.audit")
        .expect("bridge stage record should exist");
    assert_eq!(record.kind.as_deref(), Some("wasm"));
    assert_eq!(record.engine.as_deref(), Some("wasmtime"));
    assert_eq!(record.bundle_hash.as_deref(), bundle.bundle_hash.as_deref());
    let bytes = fs::read(&module_path).expect("module bytes should exist");
    assert_eq!(
        record.module_hash.as_deref(),
        Some(compute_hash(&bytes).as_str())
    );

    let descriptor = CapabilityRegistry::registry()
        .describe("plugin.demo.audit")
        .expect("plugin capability should be registered");
    assert_eq!(
        record.required,
        StageRequirement::Exact(descriptor.stage()),
        "bridge stage requirement should align with capability stage"
    );
    assert_eq!(
        record.actual,
        descriptor.stage(),
        "bridge stage record should match capability stage"
    );
}

#[test]
fn wasm_bridge_rejects_digest_mismatch() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    let _manifest_path = write_plugin_manifest(dir.path());
    let _module_path = write_wasm_module(dir.path());
    let bundle_path = write_bundle(dir.path());

    let loader = PluginLoader::new();
    let bundle = loader
        .load_bundle_manifest(&bundle_path)
        .expect("bundle should load");
    let manifest = bundle
        .plugins
        .first()
        .expect("plugin manifest should exist");
    loader
        .register_manifest(manifest)
        .expect("capabilities should register");
    let module = bundle
        .module_info_for(&manifest.project.name.0)
        .expect("module info should exist");

    let bridge = PluginWasmBridge::new();
    let error = bridge
        .load(PluginLoadRequest {
            manifest,
            bundle_hash: bundle.bundle_hash.as_deref(),
            module_path: Some(module.module_path.as_path()),
            expected_module_digest: Some("sha256:deadbeef"),
            sandbox_constraint: PluginSandboxConstraint {
                capability_class: PluginCapabilityClass::Safe,
                network_access: PluginSandboxNetworkAccess::None,
                file_access: PluginSandboxFileAccess::ReadOnlyScoped,
                memory_limit_mb: Some(256),
                cpu_limit_millis: Some(1000),
                audit_required_satisfied: true,
                approval_token_present: false,
            },
        })
        .expect_err("digest mismatch should fail");
    assert!(
        error.to_string().contains("artifact digest mismatch"),
        "digest mismatch reason should be visible: {error}"
    );
}

#[test]
fn wasm_bridge_loads_bundle_and_invokes_with_runtime_artifacts() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    let module_path = write_wasm_module(dir.path());
    let bytes = fs::read(&module_path).expect("module bytes should exist");
    let module_digest = compute_hash(&bytes);
    let bundle_path = write_runtime_artifacts_bundle(dir.path(), &module_digest);

    let loader = PluginLoader::new();
    let bundle = loader
        .load_bundle_manifest(&bundle_path)
        .expect("bundle should load");
    assert!(
        !bundle.uses_legacy_module_path(),
        "runtime_artifacts 正準入力は legacy 扱いにしない"
    );
    let manifest = bundle
        .plugins
        .first()
        .expect("plugin manifest should exist");
    loader
        .register_manifest(manifest)
        .expect("capabilities should register");
    let module = bundle
        .module_info_for(&manifest.project.name.0)
        .expect("module info should exist");
    assert!(!module.legacy_format, "legacy_format は false であるべき");
    assert_eq!(
        module.expected_digest.as_deref(),
        Some(module_digest.as_str()),
        "runtime_artifacts の digest が引き継がれるべき"
    );

    let bridge = PluginWasmBridge::new();
    let instance = bridge
        .load(PluginLoadRequest {
            manifest,
            bundle_hash: bundle.bundle_hash.as_deref(),
            module_path: Some(module.module_path.as_path()),
            expected_module_digest: module.expected_digest.as_deref(),
            sandbox_constraint: PluginSandboxConstraint {
                capability_class: PluginCapabilityClass::Safe,
                network_access: PluginSandboxNetworkAccess::None,
                file_access: PluginSandboxFileAccess::ReadOnlyScoped,
                memory_limit_mb: Some(256),
                cpu_limit_millis: Some(1000),
                audit_required_satisfied: true,
                approval_token_present: false,
            },
        })
        .expect("wasm bridge load should succeed");

    let response = bridge
        .invoke(
            &instance,
            PluginInvokeRequest {
                entrypoint: "plugin.echo".to_string(),
                payload: vec![9, 8, 7],
            },
        )
        .expect("wasm invoke should succeed");
    assert_eq!(response.payload, vec![9, 8, 7]);

    let record = RuntimeBridgeRegistry::global()
        .latest_stage_record("plugin.demo.audit")
        .expect("bridge stage record should exist");
    assert_eq!(record.kind.as_deref(), Some("wasm"));
    assert_eq!(record.engine.as_deref(), Some("wasmtime"));
    assert_eq!(record.bundle_hash.as_deref(), bundle.bundle_hash.as_deref());
    assert_eq!(record.module_hash.as_deref(), Some(module_digest.as_str()));
}

#[test]
fn wasm_bridge_rejects_undeclared_entrypoint_before_export_lookup() {
    let _guard = reml_runtime::test_support::lock();
    let dir = tempdir().expect("tempdir");
    let (bridge, instance) = try_load_wasm(
        dir.path(),
        r#"(module
  (memory (export "memory") 1)
  (func (export "reml_plugin_abi_version") (result i32) i32.const 1)
  (func (export "plugin.echo") (param i32 i32) (result i32) local.get 1)
  (func (export "plugin.hidden") (param i32 i32) (result i32) local.get 1))"#,
        64,
        100,
    )
    .expect("load");
    let error = bridge
        .invoke(
            &instance,
            PluginInvokeRequest {
                entrypoint: "plugin.hidden".to_string(),
                payload: Vec::new(),
            },
        )
        .expect_err("undeclared export must be rejected");
    assert!(matches!(
        error,
        PluginError::InvocationFailed {
            code: PluginInvokeErrorCode::EntrypointNotAllowed,
            ..
        }
    ));
}

#[test]
fn wasm_bridge_rejects_manifest_declared_missing_export_at_load() {
    let _guard = reml_runtime::test_support::lock();
    let dir = tempdir().expect("tempdir");
    let result = try_load_wasm(
        dir.path(),
        r#"(module
  (memory (export "memory") 1)
  (func (export "reml_plugin_abi_version") (result i32) i32.const 1))"#,
        64,
        100,
    );
    assert!(matches!(
        result,
        Err(PluginError::InvocationFailed {
            code: PluginInvokeErrorCode::MissingExport,
            ..
        })
    ));
}

#[test]
fn wasm_bridge_rejects_negative_and_oversized_response_lengths() {
    let _guard = reml_runtime::test_support::lock();
    let negative_dir = tempdir().expect("tempdir");
    let (bridge, instance) = try_load_wasm(
        negative_dir.path(),
        r#"(module
  (memory (export "memory") 1)
  (func (export "reml_plugin_abi_version") (result i32) i32.const 1)
  (func (export "plugin.echo") (param i32 i32) (result i32) i32.const -1))"#,
        64,
        100,
    )
    .expect("load");
    assert!(matches!(
        invoke_echo(&bridge, &instance, Vec::new()),
        Err(PluginError::InvocationFailed {
            code: PluginInvokeErrorCode::InvalidResponseLength,
            ..
        })
    ));

    let oversized_dir = tempdir().expect("tempdir");
    let (bridge, instance) = try_load_wasm(
        oversized_dir.path(),
        r#"(module
  (memory (export "memory") 1)
  (func (export "reml_plugin_abi_version") (result i32) i32.const 1)
  (func (export "plugin.echo") (param i32 i32) (result i32) i32.const 16777217))"#,
        64,
        100,
    )
    .expect("load");
    assert!(matches!(
        invoke_echo(&bridge, &instance, Vec::new()),
        Err(PluginError::InvocationFailed {
            code: PluginInvokeErrorCode::ResponseTooLarge,
            ..
        })
    ));
}

#[test]
fn wasm_bridge_rejects_out_of_bounds_response_and_oversized_payload() {
    let _guard = reml_runtime::test_support::lock();
    let dir = tempdir().expect("tempdir");
    let (bridge, instance) = try_load_wasm(
        dir.path(),
        r#"(module
  (memory (export "memory") 1)
  (func (export "reml_plugin_abi_version") (result i32) i32.const 1)
  (func (export "plugin.echo") (param i32 i32) (result i32) i32.const 65537))"#,
        64,
        100,
    )
    .expect("load");
    assert!(matches!(
        invoke_echo(&bridge, &instance, Vec::new()),
        Err(PluginError::InvocationFailed {
            code: PluginInvokeErrorCode::MemoryOutOfBounds,
            ..
        })
    ));
    assert!(matches!(
        invoke_echo(&bridge, &instance, vec![0; 16 * 1024 * 1024 + 1]),
        Err(PluginError::InvocationFailed {
            code: PluginInvokeErrorCode::PayloadTooLarge,
            ..
        })
    ));
}

#[test]
fn wasm_bridge_enforces_abi_signature_trap_and_fuel_limits() {
    let _guard = reml_runtime::test_support::lock();

    let abi_dir = tempdir().expect("tempdir");
    let (bridge, instance) = try_load_wasm(
        abi_dir.path(),
        r#"(module
  (memory (export "memory") 1)
  (func (export "reml_plugin_abi_version") (result i32) i32.const 2)
  (func (export "plugin.echo") (param i32 i32) (result i32) local.get 1))"#,
        64,
        100,
    )
    .expect("load");
    assert!(matches!(
        invoke_echo(&bridge, &instance, Vec::new()),
        Err(PluginError::InvocationFailed {
            code: PluginInvokeErrorCode::AbiMismatch,
            ..
        })
    ));

    let signature_dir = tempdir().expect("tempdir");
    let (bridge, instance) = try_load_wasm(
        signature_dir.path(),
        r#"(module
  (memory (export "memory") 1)
  (func (export "reml_plugin_abi_version") (result i32) i32.const 1)
  (func (export "plugin.echo") (param i64) (result i32) i32.const 0))"#,
        64,
        100,
    )
    .expect("load");
    assert!(matches!(
        invoke_echo(&bridge, &instance, Vec::new()),
        Err(PluginError::InvocationFailed {
            code: PluginInvokeErrorCode::SignatureMismatch,
            ..
        })
    ));

    let trap_dir = tempdir().expect("tempdir");
    let (bridge, instance) = try_load_wasm(
        trap_dir.path(),
        r#"(module
  (memory (export "memory") 1)
  (func (export "reml_plugin_abi_version") (result i32) i32.const 1)
  (func (export "plugin.echo") (param i32 i32) (result i32) unreachable))"#,
        64,
        100,
    )
    .expect("load");
    assert!(matches!(
        invoke_echo(&bridge, &instance, Vec::new()),
        Err(PluginError::InvocationFailed {
            code: PluginInvokeErrorCode::Trap,
            ..
        })
    ));

    let fuel_dir = tempdir().expect("tempdir");
    let (bridge, instance) = try_load_wasm(
        fuel_dir.path(),
        r#"(module
  (memory (export "memory") 1)
  (func (export "reml_plugin_abi_version") (result i32) i32.const 1)
  (func (export "plugin.echo") (param i32 i32) (result i32)
    (loop $spin br $spin)
    i32.const 0))"#,
        64,
        1,
    )
    .expect("load");
    let fuel_error = invoke_echo(&bridge, &instance, Vec::new()).expect_err("fuel must exhaust");
    assert!(
        matches!(
            fuel_error,
            PluginError::InvocationFailed {
                code: PluginInvokeErrorCode::ResourceExhausted,
                ..
            }
        ),
        "unexpected fuel error: {fuel_error:?}"
    );
}
