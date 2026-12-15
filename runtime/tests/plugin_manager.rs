use std::fs;
use std::path::{Path, PathBuf};

use ed25519_dalek::{Signer, SigningKey};
use tempfile::tempdir;

use reml_runtime::{
    capability::registry::{reset_for_tests, CapabilityError, CapabilityRegistry},
    config::{
        load_plugin_install_cache, save_plugin_install_cache_atomic, PluginInstallCache,
        PluginInstallCacheCapability, PluginInstallCacheEntry, PLUGIN_INSTALL_CACHE_SCHEMA_VERSION,
    },
    runtime::{
        bridge::RuntimeBridgeRegistry,
        plugin::{
            plugin_signature_payload_v1, take_plugin_audit_events, PluginError, PluginFailureClass,
            PluginLoader, PluginTrustStore, PluginTrustedKey, SandboxRejectReason,
            VerificationPolicy, PLUGIN_AUDIT_EVENT_BUNDLE_REJECTED, PLUGIN_AUDIT_EVENT_PHASES,
        },
        plugin_bridge::PluginMetadataBridge,
        plugin_contract::{
            PluginActionKind, PluginActionRequest, PluginStage, PluginVerificationPolicyContract,
        },
        plugin_manager::{PluginRuntimeManager, PluginRuntimeState},
    },
    stage::StageRequirement,
};
use serde_json::{json, Map as JsonMap, Value};

fn write_plugin_manifest_with_effects(dir: &Path, effects: &[&str]) -> PathBuf {
    let plugin_dir = dir.join("plugin");
    fs::create_dir_all(&plugin_dir).expect("plugin dir");
    let manifest_path = plugin_dir.join("reml.toml");
    let effects_list = effects
        .iter()
        .map(|effect| format!("\"{effect}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let manifest = format!(
        r#"
[project]
name = "plugin.demo"
version = "0.1.0"
kind = "plugin"

[run.target]
capabilities = [
  {{ id = "plugin.demo.audit", stage = "beta", declared_effects = [{effects_list}] }}
]
"#
    );
    fs::write(&manifest_path, manifest).expect("write manifest");
    manifest_path
}

fn write_plugin_manifest(dir: &Path) -> PathBuf {
    write_plugin_manifest_with_effects(dir, &["audit"])
}

fn write_plugin_manifest_with_plugin_runtime_artifacts(
    dir: &Path,
    path_or_uri: &str,
    digest: &str,
) -> PathBuf {
    let plugin_dir = dir.join("plugin");
    fs::create_dir_all(&plugin_dir).expect("plugin dir");
    let manifest_path = plugin_dir.join("reml.toml");
    let manifest = format!(
        r#"
[project]
name = "plugin.demo"
version = "0.1.0"
kind = "plugin"

[run.target]
capabilities = [
  {{ id = "plugin.demo.audit", stage = "beta", declared_effects = ["audit"] }}
]

[plugin]
plugin_id = "plugin.demo"
plugin_version = "0.1.0"
capabilities = ["plugin.demo.audit"]
stage = "at_least:beta"
signature = {{ scheme = "ed25519", value = "sig-metadata" }}

[[plugin.runtime_artifacts]]
kind = "wasm"
target = "native"
path_or_uri = "{path_or_uri}"
digest = "{digest}"
signature = "sig-artifact"
capability_profile = "safe"
stage_requirement = {{ Exact = "stable" }}
"#
    );
    fs::write(&manifest_path, manifest).expect("write manifest");
    manifest_path
}

fn write_module(dir: &Path) -> PathBuf {
    let module_path = dir.join("plugin").join("plugin.wasm");
    fs::write(&module_path, b"wasm-demo").expect("write module");
    module_path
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

fn sample_install_cache_entry(manifest_path: impl Into<String>) -> PluginInstallCacheEntry {
    PluginInstallCacheEntry {
        plugin_id: "plugin.demo".to_string(),
        plugin_version: "0.1.0".to_string(),
        bundle_id: Some("bundle.demo".to_string()),
        bundle_version: Some("0.1.0".to_string()),
        bundle_hash: Some("sha256:demo".to_string()),
        install_route: "bundle".to_string(),
        locator: Some("bundle.json".to_string()),
        manifest_path: manifest_path.into(),
        bundle_manifest_path: None,
        capabilities: vec![PluginInstallCacheCapability {
            id: "plugin.demo.audit".to_string(),
            stage: "beta".to_string(),
            declared_effects: vec!["audit".to_string()],
        }],
        runtime_artifacts: vec![json!({
            "kind": "wasm",
            "target": "native",
            "path_or_uri": "plugin/plugin.wasm"
        })],
        entrypoints: Vec::new(),
        abi_version: None,
        policy_stage: "dev".to_string(),
        policy_mode: "strict".to_string(),
        integrity_status: Some("skipped".to_string()),
        signature_status: None,
    }
}

#[test]
fn plugin_install_cache_round_trips_and_emits_bootstrap_payload() {
    let dir = tempdir().expect("tempdir");
    let cache_path = dir.path().join(".reml/plugins/installed.json");
    let cache = PluginInstallCache {
        schema_version: PLUGIN_INSTALL_CACHE_SCHEMA_VERSION.to_string(),
        plugins: vec![sample_install_cache_entry("plugin/reml.toml")],
        created_at: "2026-05-01T00:00:00Z".to_string(),
        updated_at: "2026-05-01T00:00:00Z".to_string(),
    };

    save_plugin_install_cache_atomic(&cache_path, &cache).expect("save cache");
    let loaded = load_plugin_install_cache(&cache_path)
        .expect("load cache")
        .expect("cache exists");
    let payloads = loaded.bootstrap_payloads().expect("bootstrap payloads");
    let contracts = loaded.bootstrap_contracts().expect("bootstrap contracts");

    assert_eq!(loaded.plugins.len(), 1);
    assert_eq!(contracts[0].plugin_id, "plugin.demo");
    assert_eq!(contracts[0].capabilities[0].id, "plugin.demo.audit");
    assert_eq!(
        payloads[0].get("plugin_id").and_then(Value::as_str),
        Some("plugin.demo")
    );
    assert_eq!(
        payloads[0]
            .get("capabilities")
            .and_then(Value::as_array)
            .and_then(|values| values.first())
            .and_then(|value| value.get("id"))
            .and_then(Value::as_str),
        Some("plugin.demo.audit")
    );
}

#[test]
fn plugin_install_cache_v1_verified_migrates_to_integrity_checked() {
    let dir = tempdir().expect("tempdir");
    let cache_path = dir.path().join("installed.json");
    fs::write(
        &cache_path,
        r#"{
  "schema_version": "reml.plugin.install-cache/1",
  "plugins": [{
    "plugin_id": "plugin.demo",
    "plugin_version": "0.1.0",
    "install_route": "bundle",
    "manifest_path": "plugin/reml.toml",
    "capabilities": [{
      "id": "plugin.demo.audit",
      "stage": "beta",
      "declared_effects": ["audit"]
    }],
    "runtime_artifacts": [],
    "policy_stage": "dev",
    "policy_mode": "strict",
    "signature_status": "verified"
  }],
  "created_at": "2026-05-01T00:00:00Z",
  "updated_at": "2026-05-01T00:00:00Z"
}"#,
    )
    .expect("write v1 cache");

    let cache = load_plugin_install_cache(&cache_path)
        .expect("v1 cache should migrate")
        .expect("cache should exist");
    assert_eq!(cache.schema_version, PLUGIN_INSTALL_CACHE_SCHEMA_VERSION);
    assert_eq!(
        cache.plugins[0].integrity_status.as_deref(),
        Some("integrity_checked")
    );
    assert_eq!(cache.plugins[0].signature_status, None);
}

#[test]
fn plugin_install_cache_rejects_invalid_schema() {
    let dir = tempdir().expect("tempdir");
    let cache_path = dir.path().join(".reml/plugins/installed.json");
    fs::create_dir_all(cache_path.parent().expect("cache parent")).expect("cache parent");
    fs::write(
        &cache_path,
        r#"{"schema_version":"wrong","plugins":[],"created_at":"x","updated_at":"x"}"#,
    )
    .expect("write cache");

    let error = load_plugin_install_cache(&cache_path).expect_err("invalid schema");
    assert!(
        error.to_string().contains("schema mismatch"),
        "schema mismatch error が必要です: {error}"
    );
}

fn write_signed_bundle(dir: &Path) -> PathBuf {
    let bundle_path = write_bundle(dir);
    let loader = PluginLoader::new();
    let bundle = loader
        .load_bundle_manifest(&bundle_path)
        .expect("unsigned bundle should be loadable");
    let bundle_hash = bundle
        .bundle_hash
        .expect("bundle hash should be computed for strict integrity");
    fs::write(
        &bundle_path,
        format!(
            r#"
{{
  "bundle_id": "bundle.demo",
  "bundle_version": "0.1.0",
  "plugins": [
    {{ "manifest_path": "plugin/reml.toml", "runtime_artifacts": [{{"kind":"wasm","target":"native","path_or_uri":"plugin/plugin.wasm"}}] }}
  ],
  "signature": {{
    "algorithm": "digest-only-v1",
    "bundle_hash": "{bundle_hash}"
  }}
}}
"#
        ),
    )
    .expect("write signed bundle");
    bundle_path
}

fn write_runtime_artifacts_bundle(dir: &Path, kind: &str, digest: Option<&str>) -> PathBuf {
    let bundle_path = dir.join("bundle_runtime_artifacts.json");
    let digest_line = digest
        .map(|value| format!(r#", "digest": "{value}""#))
        .unwrap_or_default();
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
          "kind": "{kind}",
          "target": "native",
          "path_or_uri": "plugin/plugin.wasm"{digest_line}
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

fn append_bundle_integrity_envelope(bundle_path: &Path) {
    let bundle_hash = PluginLoader::new()
        .load_bundle_manifest(bundle_path)
        .expect("unsigned bundle should be loadable")
        .bundle_hash
        .expect("bundle hash should exist");
    let mut bundle_json: Value = serde_json::from_str(
        fs::read_to_string(bundle_path)
            .expect("bundle json should be readable")
            .as_str(),
    )
    .expect("bundle json should be parseable");
    bundle_json["signature"] = json!({
        "algorithm": "digest-only-v1",
        "bundle_hash": bundle_hash
    });
    fs::write(
        bundle_path,
        serde_json::to_string_pretty(&bundle_json).expect("bundle json should serialize"),
    )
    .expect("signed bundle should be writable");
}

fn setup_manager() -> PluginRuntimeManager {
    PluginRuntimeManager::new(PluginLoader::new(), Box::new(PluginMetadataBridge::new()))
}

fn build_action_request(action: PluginActionKind, bundle_path: &Path) -> PluginActionRequest {
    let mut permissive_audit = JsonMap::new();
    permissive_audit.insert(
        "reason_code".to_string(),
        Value::String("manual_override".to_string()),
    );
    permissive_audit.insert(
        "reason_detail".to_string(),
        Value::String("temporary validation".to_string()),
    );
    permissive_audit.insert(
        "actor_id".to_string(),
        Value::String("user:alice".to_string()),
    );
    permissive_audit.insert("actor_authn".to_string(), Value::String("mfa".to_string()));
    permissive_audit.insert(
        "target_plugin".to_string(),
        Value::String("plugin.demo".to_string()),
    );
    permissive_audit.insert(
        "target_digest".to_string(),
        Value::String("sha256:demo".to_string()),
    );
    permissive_audit.insert(
        "effective_scope".to_string(),
        Value::String("install".to_string()),
    );
    permissive_audit.insert(
        "expires_at".to_string(),
        Value::String("2099-01-01T00:00:00Z".to_string()),
    );
    let mut extensions = JsonMap::new();
    extensions.insert(
        "permissive_audit".to_string(),
        Value::Object(permissive_audit),
    );

    PluginActionRequest {
        action,
        request_id: "req-plugin-manager-test".to_string(),
        stage: PluginStage::Dev,
        plugin_ref: bundle_path.to_string_lossy().to_string(),
        policy_profile: PluginVerificationPolicyContract::Strict,
        artifact_digest: None,
        caller_context: JsonMap::new(),
        bundle_ref: Some(bundle_path.to_string_lossy().to_string()),
        requested_stage: Some(PluginStage::Dev),
        policy: Some(PluginVerificationPolicyContract::Strict),
        dev_mode: true,
        offline_mode: true,
        legacy_module_path: false,
        extensions,
    }
}

fn build_registry_fixture_action_request(
    action: PluginActionKind,
    registry_ref: &str,
    bundle_path: &Path,
    metadata: Value,
) -> PluginActionRequest {
    let mut request = build_action_request(action, bundle_path);
    request.plugin_ref = registry_ref.to_string();
    request.bundle_ref = Some(bundle_path.to_string_lossy().to_string());
    request.extensions.insert(
        "install.route".to_string(),
        Value::String("registry".to_string()),
    );
    request.extensions.insert(
        "install.locator".to_string(),
        Value::String(registry_ref.to_string()),
    );
    request
        .extensions
        .insert("registry.plugin_metadata".to_string(), metadata);
    request
}

fn build_action_request_with_stage_policy(
    action: PluginActionKind,
    bundle_path: &Path,
    stage: PluginStage,
    policy: PluginVerificationPolicyContract,
) -> PluginActionRequest {
    let mut request = build_action_request(action, bundle_path);
    request.stage = stage;
    request.requested_stage = Some(stage);
    request.policy_profile = policy;
    request.policy = Some(policy);
    request
}

#[test]
fn plugin_manager_records_integrity_and_install_audit_with_compat_module_path() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let manager = setup_manager();
    manager
        .load_bundle_and_attach(&bundle_path, VerificationPolicy::Strict)
        .expect("bundle load should succeed");

    let events = take_plugin_audit_events();
    let has_verify_integrity = events.iter().any(|event| {
        event
            .envelope
            .metadata
            .get("event.kind")
            .and_then(|value| value.as_str())
            == Some("plugin.verify_integrity")
    });
    let has_install = events.iter().any(|event| {
        event
            .envelope
            .metadata
            .get("event.kind")
            .and_then(|value| value.as_str())
            == Some("plugin.install")
    });

    assert!(
        has_verify_integrity,
        "plugin.verify_integrity should be recorded"
    );
    assert!(has_install, "plugin.install should be recorded");
    let verify_integrity = events
        .iter()
        .find(|event| {
            event
                .envelope
                .metadata
                .get("event.kind")
                .and_then(|value| value.as_str())
                == Some("plugin.verify_integrity")
        })
        .expect("plugin.verify_integrity event should be recorded");
    assert!(
        verify_integrity
            .envelope
            .metadata
            .get("plugin.modules")
            .is_some(),
        "plugin.modules should be recorded"
    );
    let install = events
        .iter()
        .find(|event| {
            event
                .envelope
                .metadata
                .get("event.kind")
                .and_then(|value| value.as_str())
                == Some("plugin.install")
        })
        .expect("plugin.install event should be recorded");
    assert!(
        install
            .envelope
            .metadata
            .get("plugin.module_hash")
            .is_some(),
        "plugin.module_hash should be recorded"
    );
}

#[test]
fn plugin_manager_stage_record_matches_capability_descriptor_with_compat_module_path() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let manager = setup_manager();
    manager
        .load_bundle_and_attach(&bundle_path, VerificationPolicy::Strict)
        .expect("bundle load should succeed");

    let registry = CapabilityRegistry::registry();
    let descriptor = registry
        .describe("plugin.demo.audit")
        .expect("plugin capability should be registered");
    let record = RuntimeBridgeRegistry::global()
        .latest_stage_record("plugin.demo.audit")
        .expect("bridge stage record should exist");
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
fn plugin_manager_unload_allows_reload_with_compat_module_path() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let manager = setup_manager();
    manager
        .load_bundle_and_attach(&bundle_path, VerificationPolicy::Strict)
        .expect("bundle load should succeed");

    manager
        .unload("plugin.demo")
        .expect("plugin unload should succeed");

    let registry = CapabilityRegistry::registry();
    let err = registry
        .describe("plugin.demo.audit")
        .expect_err("capability should be unregistered");
    match err {
        CapabilityError::NotRegistered { .. } => {}
        other => panic!("unexpected error: {other:?}"),
    }

    manager
        .load_bundle_and_attach(&bundle_path, VerificationPolicy::Strict)
        .expect("reload should succeed");
}

#[test]
fn plugin_manager_action_api_install_and_verify_work_with_same_request_contract() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let manager = setup_manager();

    let verify_request = build_action_request(PluginActionKind::Verify, &bundle_path);
    let verify = manager
        .execute_verify_action(&verify_request)
        .expect("verify action should succeed");
    assert_eq!(
        verify.decision,
        reml_runtime::runtime::plugin_contract::PluginDecision::Allow
    );
    assert_eq!(
        verify.failure_class, None,
        "success verify では failure_class は未設定であるべき"
    );

    let install_request = build_action_request(PluginActionKind::Install, &bundle_path);
    let install = manager
        .execute_install_action(&install_request)
        .expect("install action should succeed");
    assert_eq!(
        install.decision,
        reml_runtime::runtime::plugin_contract::PluginDecision::Allow
    );
    assert_eq!(
        install.failure_class, None,
        "success install では failure_class は未設定であるべき"
    );
    assert_eq!(
        manager.state_of("plugin.demo"),
        Some(PluginRuntimeState::Loaded)
    );
}

#[test]
fn plugin_manager_dry_run_action_has_no_side_effects() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let manager = setup_manager();

    let request = build_action_request(PluginActionKind::DryRun, &bundle_path);
    let response = manager
        .execute_dry_run_action(&request)
        .expect("dry-run action should succeed");

    assert!(response.would_install);
    assert_eq!(response.blocking_reasons.len(), 0);
    assert_eq!(
        response.failure_class, None,
        "success dry-run では failure_class は未設定であるべき"
    );
    assert_eq!(response.action, Some(PluginActionKind::DryRun));
    assert_eq!(response.stage, Some(PluginStage::Dev));
    assert_eq!(manager.state_of("plugin.demo"), None);
    let registry = CapabilityRegistry::registry();
    let err = registry
        .describe("plugin.demo.audit")
        .expect_err("dry-run should not register capabilities");
    assert!(matches!(err, CapabilityError::NotRegistered { .. }));
}

#[test]
fn plugin_manager_verify_action_records_all_phase_audits_with_not_applicable_register_api() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let manager = setup_manager();

    let mut request = build_action_request(PluginActionKind::Verify, &bundle_path);
    request.policy_profile = PluginVerificationPolicyContract::Strict;
    request.policy = Some(PluginVerificationPolicyContract::Strict);
    let response = manager
        .execute_verify_action(&request)
        .expect("verify action should succeed");
    assert_eq!(response.source.as_deref(), Some("bundle"));
    assert!(
        !response.resolved_runtime_artifacts.is_empty(),
        "verify response should include resolved runtime artifacts"
    );
    assert_eq!(
        response
            .extensions
            .get("legacy_format")
            .and_then(Value::as_bool),
        None
    );

    let events = take_plugin_audit_events();
    for event_kind in PLUGIN_AUDIT_EVENT_PHASES {
        let phase = events.iter().find(|event| {
            event
                .envelope
                .metadata
                .get("event.kind")
                .and_then(|value| value.as_str())
                == Some(event_kind)
        });
        assert!(
            phase.is_some(),
            "phase audit event should be recorded: {event_kind}"
        );
    }

    let register_api = events.iter().find(|event| {
        event
            .envelope
            .metadata
            .get("event.kind")
            .and_then(|value| value.as_str())
            == Some("plugin.register_api")
    });
    assert!(register_api.is_some(), "register_api event should exist");
    let register_api = register_api.expect("register_api event");
    assert_eq!(
        register_api
            .envelope
            .metadata
            .get("plugin.ref")
            .and_then(|value| value.as_str()),
        Some(bundle_path.to_string_lossy().as_ref())
    );
    assert_eq!(
        register_api
            .envelope
            .metadata
            .get("plugin.install.route")
            .and_then(|value| value.as_str()),
        Some("bundle")
    );
    assert_eq!(
        register_api
            .envelope
            .metadata
            .get("plugin.install.locator")
            .and_then(|value| value.as_str()),
        Some(bundle_path.to_string_lossy().as_ref())
    );
    assert_eq!(
        register_api
            .envelope
            .metadata
            .get("status")
            .and_then(|value| value.as_str()),
        Some("not_applicable")
    );
    assert_eq!(
        register_api
            .envelope
            .metadata
            .get("plugin.policy.stage_source")
            .and_then(|value| value.as_str()),
        Some("cli")
    );
    assert_eq!(
        register_api
            .envelope
            .metadata
            .get("plugin.policy.mode_source")
            .and_then(|value| value.as_str()),
        Some("cli")
    );
    let resolve = events
        .iter()
        .find(|event| {
            event
                .envelope
                .metadata
                .get("event.kind")
                .and_then(|value| value.as_str())
                == Some("plugin.resolve")
        })
        .expect("plugin.resolve event should exist");
    assert_eq!(
        resolve
            .envelope
            .metadata
            .get("plugin.resolve.source")
            .and_then(Value::as_str),
        Some("bundle")
    );
    assert_eq!(
        resolve
            .envelope
            .metadata
            .get("plugin.resolve.legacy_format")
            .and_then(Value::as_bool),
        Some(false)
    );
}

#[test]
fn plugin_manager_install_action_rejects_legacy_module_path() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let manager = setup_manager();
    let mut request = build_action_request(PluginActionKind::Install, &bundle_path);
    request.policy_profile = PluginVerificationPolicyContract::Strict;
    request.policy = Some(PluginVerificationPolicyContract::Strict);
    request.legacy_module_path = true;

    let error = manager
        .execute_install_action(&request)
        .expect_err("legacy module_path action should be rejected");
    assert!(matches!(error, PluginError::PolicyViolation { .. }));
}

#[test]
fn plugin_manager_action_audit_can_identify_registry_route_from_plugin_ref() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let manager = setup_manager();

    let mut request = build_action_request(
        PluginActionKind::Verify,
        dir.path().join("missing.json").as_path(),
    );
    request.plugin_ref = "reml:pkg/demo.plugin@1.2.3".to_string();
    request.bundle_ref = None;

    let result = manager.execute_verify_action(&request);
    assert!(result.is_err(), "missing artifact should fail verify");

    let events = take_plugin_audit_events();
    let register_api = events
        .iter()
        .find(|event| {
            event
                .envelope
                .metadata
                .get("event.kind")
                .and_then(|value| value.as_str())
                == Some("plugin.register_api")
        })
        .expect("register_api event");
    assert_eq!(
        register_api
            .envelope
            .metadata
            .get("plugin.ref")
            .and_then(Value::as_str),
        Some("reml:pkg/demo.plugin@1.2.3")
    );
    assert_eq!(
        register_api
            .envelope
            .metadata
            .get("plugin.install.route")
            .and_then(Value::as_str),
        Some("registry")
    );
    assert_eq!(
        register_api
            .envelope
            .metadata
            .get("plugin.install.locator")
            .and_then(Value::as_str),
        Some("reml:pkg/demo.plugin@1.2.3")
    );
    let resolve = events
        .iter()
        .find(|event| {
            event
                .envelope
                .metadata
                .get("event.kind")
                .and_then(Value::as_str)
                == Some("plugin.resolve")
        })
        .expect("plugin.resolve event");
    assert_eq!(
        resolve
            .envelope
            .metadata
            .get("plugin.resolve.source")
            .and_then(Value::as_str),
        Some("registry")
    );
    assert_eq!(
        resolve
            .envelope
            .metadata
            .get("plugin.resolve.legacy_format")
            .and_then(Value::as_bool),
        Some(false)
    );
}

#[test]
fn plugin_manager_prefers_registry_metadata_and_rejects_bundle_mismatch() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let manager = setup_manager();

    let mut request = build_action_request(PluginActionKind::Verify, &bundle_path);
    request.extensions.insert(
        "registry.plugin_metadata".to_string(),
        json!({
            "plugin": {
                "plugin_id": "plugin.demo",
                "plugin_version": "0.1.0",
                "capabilities": ["plugin.demo.audit"],
                "stage": "at_least:beta",
                "signature": {"scheme": "ed25519", "value": "sig-metadata"},
                "runtime_artifacts": [{
                    "kind": "wasm",
                    "target": "native",
                    "path_or_uri": "plugin/mismatch.wasm",
                    "digest": "sha256:deadbeef",
                    "signature": "sig-artifact",
                    "capability_profile": "safe",
                    "stage_requirement": {"Exact": "stable"}
                }],
                "signature": {"scheme": "ed25519", "value": "sig-metadata"}
            }
        }),
    );

    let error = manager
        .execute_verify_action(&request)
        .expect_err("registry 優先で bundle 差分を拒否するべき");
    assert!(
        error
            .to_string()
            .contains("bundle metadata mismatch: plugin=plugin.demo"),
        "差分拒否理由が必要: {error}"
    );
}

#[test]
fn plugin_manager_matching_registry_metadata_does_not_trigger_bundle_mismatch_error() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let bundle = PluginLoader::new()
        .load_bundle_manifest(&bundle_path)
        .expect("bundle load");
    let module_info = bundle
        .module_info_for("plugin.demo")
        .expect("plugin module info");
    let module_hash = module_info.module_hash.clone();
    let module_path = module_info.module_path.to_string_lossy().to_string();
    let manager = setup_manager();

    let mut request = build_action_request(PluginActionKind::Verify, &bundle_path);
    request.extensions.insert(
        "registry.plugin_metadata".to_string(),
        json!({
            "plugin": {
                "plugin_id": "plugin.demo",
                "plugin_version": "0.1.0",
                "capabilities": ["plugin.demo.audit"],
                "stage": "at_least:beta",
                "signature": {"scheme": "ed25519", "value": "sig-metadata"},
                "runtime_artifacts": [{
                    "kind": "wasm",
                    "target": "native",
                    "path_or_uri": module_path,
                    "digest": module_hash,
                    "signature": "sig-artifact",
                    "capability_profile": "safe",
                    "stage_requirement": {"Exact": "stable"}
                }],
                "signature": {"scheme": "ed25519", "value": "sig-metadata"}
            }
        }),
    );

    let error = manager
        .execute_verify_action(&request)
        .expect_err("現状の verify 制約では class/profile 由来で失敗する");
    assert!(
        !error.to_string().contains("bundle metadata mismatch"),
        "一致時は bundle mismatch で失敗してはならない: {error}"
    );
}

#[test]
fn plugin_manager_registry_route_requires_runtime_artifact_digest() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let bundle = PluginLoader::new()
        .load_bundle_manifest(&bundle_path)
        .expect("bundle load");
    let module_path = bundle
        .module_info_for("plugin.demo")
        .expect("plugin module info")
        .module_path
        .to_string_lossy()
        .to_string();
    let manager = setup_manager();
    let request = build_registry_fixture_action_request(
        PluginActionKind::Verify,
        "reml:pkg/demo.plugin@0.1.0",
        &bundle_path,
        json!({
            "plugin": {
                "plugin_id": "plugin.demo",
                "plugin_version": "0.1.0",
                "capabilities": ["plugin.demo.audit"],
                "stage": "at_least:beta",
                "signature": {"scheme": "ed25519", "value": "sig-metadata"},
                "runtime_artifacts": [{
                    "kind": "wasm",
                    "target": "native",
                    "path_or_uri": module_path,
                    "signature": "sig-artifact",
                    "capability_profile": "safe",
                    "stage_requirement": {"Exact": "stable"}
                }]
            }
        }),
    );

    let error = manager
        .execute_verify_action(&request)
        .expect_err("registry route は runtime_artifacts[].digest 必須");
    assert!(
        error.to_string().contains("digest"),
        "registry metadata の digest missing を明示する必要があります: {error}"
    );
    assert_eq!(
        PluginFailureClass::from(&error),
        PluginFailureClass::IntegrityFailure
    );
}

#[test]
fn plugin_manager_registry_route_rejects_runtime_artifact_digest_mismatch() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let bundle = PluginLoader::new()
        .load_bundle_manifest(&bundle_path)
        .expect("bundle load");
    let module_path = bundle
        .module_info_for("plugin.demo")
        .expect("plugin module info")
        .module_path
        .to_string_lossy()
        .to_string();
    let manager = setup_manager();
    let request = build_registry_fixture_action_request(
        PluginActionKind::Verify,
        "reml:pkg/demo.plugin@0.1.0",
        &bundle_path,
        json!({
            "plugin": {
                "plugin_id": "plugin.demo",
                "plugin_version": "0.1.0",
                "capabilities": ["plugin.demo.audit"],
                "stage": "at_least:beta",
                "signature": {"scheme": "ed25519", "value": "sig-metadata"},
                "runtime_artifacts": [{
                    "kind": "wasm",
                    "target": "native",
                    "path_or_uri": module_path,
                    "digest": "sha256:deadbeef",
                    "signature": "sig-artifact",
                    "capability_profile": "safe",
                    "stage_requirement": {"Exact": "stable"}
                }]
            }
        }),
    );

    let error = manager
        .execute_verify_action(&request)
        .expect_err("registry route は digest mismatch を拒否する");
    assert!(
        error
            .to_string()
            .contains("registry metadata digest mismatch"),
        "digest mismatch を明示する必要があります: {error}"
    );
    assert_eq!(
        PluginFailureClass::from(&error),
        PluginFailureClass::IntegrityFailure
    );
}

#[test]
fn plugin_manager_registry_route_keeps_registry_source_when_fixture_bundle_matches() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let bundle = PluginLoader::new()
        .load_bundle_manifest(&bundle_path)
        .expect("bundle load");
    let module_info = bundle
        .module_info_for("plugin.demo")
        .expect("plugin module info");
    let module_path = module_info.module_path.to_string_lossy().to_string();
    let module_hash = module_info.module_hash.clone();
    let signer = SigningKey::from_bytes(&[7; 32]);
    let hash = bundle.bundle_hash.as_deref().unwrap();
    let signature = signer.sign(&plugin_signature_payload_v1(
        &bundle.bundle_id,
        &bundle.bundle_version,
        hash,
    ));
    let hex = |bytes: &[u8]| {
        bytes
            .iter()
            .map(|value| format!("{value:02x}"))
            .collect::<String>()
    };
    let mut signed: Value = serde_json::from_slice(&fs::read(&bundle_path).unwrap()).unwrap();
    signed["signature"] = json!({
        "version": "reml.plugin.signature/1",
        "algorithm": "ed25519",
        "key_id": "test-publisher",
        "bundle_hash": hash,
        "signature": hex(&signature.to_bytes())
    });
    fs::write(&bundle_path, signed.to_string()).unwrap();
    let loader = PluginLoader::new()
        .with_trust_store(PluginTrustStore {
            schema_version: "reml.plugin.trust-store/1".into(),
            keys: vec![PluginTrustedKey {
                key_id: "test-publisher".into(),
                public_key: hex(signer.verifying_key().as_bytes()),
                plugin_ids: vec!["plugin.demo".into()],
                expires_at: None,
                revoked_at: None,
            }],
        })
        .unwrap();
    let manager = PluginRuntimeManager::new(loader, Box::new(PluginMetadataBridge::new()));
    let request = build_registry_fixture_action_request(
        PluginActionKind::Verify,
        "reml:pkg/demo.plugin@0.1.0",
        &bundle_path,
        json!({
            "plugin": {
                "plugin_id": "plugin.demo",
                "plugin_version": "0.1.0",
                "capabilities": ["plugin.demo.audit"],
                "stage": "at_least:beta",
                "signature": {"scheme": "ed25519", "value": "sig-metadata"},
                "runtime_artifacts": [{
                    "kind": "wasm",
                    "target": "native",
                    "path_or_uri": module_path,
                    "digest": module_hash,
                    "signature": "sig-artifact",
                    "capability_profile": "safe",
                    "stage_requirement": {"Exact": "stable"}
                }]
            }
        }),
    );

    let response = manager
        .execute_verify_action(&request)
        .expect("fixture bundle と registry metadata が一致する場合は verify 成功");
    assert_eq!(response.source.as_deref(), Some("registry"));
    assert_eq!(
        response
            .resolved_runtime_artifacts
            .first()
            .and_then(|artifact| artifact.digest.as_deref()),
        Some(module_hash.as_str())
    );

    let events = take_plugin_audit_events();
    let resolve = events
        .iter()
        .find(|event| {
            event
                .envelope
                .metadata
                .get("event.kind")
                .and_then(Value::as_str)
                == Some("plugin.resolve")
        })
        .expect("plugin.resolve event");
    assert_eq!(
        resolve
            .envelope
            .metadata
            .get("plugin.resolve.source")
            .and_then(Value::as_str),
        Some("registry")
    );
}

#[test]
fn plugin_manager_prefers_manifest_metadata_and_rejects_bundle_mismatch() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest_with_plugin_runtime_artifacts(
        dir.path(),
        "plugin/mismatch.wasm",
        "sha256:deadbeef",
    );
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let manager = setup_manager();

    let request = build_action_request(PluginActionKind::Verify, &bundle_path);
    let error = manager
        .execute_verify_action(&request)
        .expect_err("manifest 優先で bundle 差分を拒否するべき");
    assert!(
        error
            .to_string()
            .contains("bundle metadata mismatch: plugin=plugin.demo"),
        "差分拒否理由が必要: {error}"
    );
}

#[test]
fn plugin_manager_accepts_manifest_bundle_path_representation_match() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest_with_plugin_runtime_artifacts(
        dir.path(),
        "plugin/plugin.wasm",
        "sha256:deadbeef",
    );
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    append_bundle_integrity_envelope(&bundle_path);
    let manager = setup_manager();

    let request = build_action_request(PluginActionKind::Verify, &bundle_path);
    let response = manager.execute_verify_action(&request).expect(
        "relative manifest path and resolved bundle path should be treated as the same artifact",
    );
    assert_eq!(response.source.as_deref(), Some("bundle"));
    assert!(
        response.failure_class.is_none(),
        "path representation match should not become a metadata mismatch"
    );
}

#[test]
fn plugin_manager_rejects_digest_mismatch_as_integrity_failure() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_runtime_artifacts_bundle(dir.path(), "wasm", Some("sha256:deadbeef"));
    let manager = setup_manager();

    let error = manager
        .load_bundle_and_attach(&bundle_path, VerificationPolicy::Permissive)
        .expect_err("digest mismatch は拒否されるべき");
    assert!(
        error.to_string().contains("artifact digest mismatch"),
        "digest mismatch を含むべき: {error}"
    );
    assert_eq!(
        PluginFailureClass::from(&error),
        PluginFailureClass::IntegrityFailure
    );
}

#[test]
fn plugin_manager_rejects_runtime_artifacts_missing_required_field() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = dir
        .path()
        .join("bundle_runtime_artifacts_missing_kind.json");
    fs::write(
        &bundle_path,
        r#"
{
  "bundle_id": "bundle.demo",
  "bundle_version": "0.1.0",
  "plugins": [
    {
      "manifest_path": "plugin/reml.toml",
      "runtime_artifacts": [
        {
          "target": "native",
          "path_or_uri": "plugin/plugin.wasm"
        }
      ]
    }
  ]
}
"#,
    )
    .expect("write invalid bundle");

    let manager = setup_manager();
    let request = build_action_request(PluginActionKind::Verify, &bundle_path);
    let error = manager
        .execute_verify_action(&request)
        .expect_err("missing canonical field should be rejected");
    assert!(
        error.to_string().contains("missing field `kind`"),
        "required canonical field error should be surfaced: {error}"
    );
}

#[test]
fn plugin_manager_routes_native_artifact_without_module_load() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_runtime_artifacts_bundle(dir.path(), "native", None);
    let bundle_hash = PluginLoader::new()
        .load_bundle_manifest(&bundle_path)
        .expect("native bundle should load")
        .bundle_hash
        .expect("bundle hash should exist");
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
          "kind": "native",
          "target": "native",
          "path_or_uri": "plugin/plugin.wasm"
        }}
      ]
    }}
  ],
  "signature": {{
    "algorithm": "digest-only-v1",
    "bundle_hash": "{bundle_hash}"
  }}
}}
"#
        ),
    )
    .expect("write signed native bundle");
    let manager = setup_manager();

    manager
        .load_bundle_and_attach(&bundle_path, VerificationPolicy::Strict)
        .expect("native artifact は module_path なしで導入できるべき");
    assert_eq!(
        manager.state_of("plugin.demo"),
        Some(PluginRuntimeState::Loaded)
    );
}

#[test]
fn plugin_manager_rejects_prod_permissive_with_fail_closed() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let manager = setup_manager();
    let request = build_action_request_with_stage_policy(
        PluginActionKind::Verify,
        &bundle_path,
        PluginStage::Prod,
        PluginVerificationPolicyContract::Permissive,
    );

    let result = manager.execute_verify_action(&request);
    assert!(
        result.is_err(),
        "prod+permissive は fail-closed で拒否されるべき"
    );
    let message = result.expect_err("must fail").to_string();
    assert!(
        message.contains("fail-closed"),
        "error message should mention fail-closed: {message}"
    );

    let events = take_plugin_audit_events();
    let has_signature_policy_violation = events.iter().any(|event| {
        event
            .envelope
            .metadata
            .get("event.kind")
            .and_then(Value::as_str)
            == Some("plugin.signature.policy_violation")
    });
    assert!(
        has_signature_policy_violation,
        "prod+permissive 拒否時は signature.policy_violation が監査に残るべき"
    );
    let any_policy_violation = events.iter().any(|event| {
        event
            .envelope
            .metadata
            .get("plugin.failure_class")
            .and_then(Value::as_str)
            == Some("integrity_failure")
            || event
                .envelope
                .metadata
                .get("plugin.failure_class")
                .and_then(Value::as_str)
                == Some("policy_violation")
    });
    assert!(
        any_policy_violation,
        "fail-closed 拒否時に failure_class が監査に残るべき"
    );
}

#[test]
fn plugin_manager_rejects_bundle_route_in_prod_with_bundle_rejected_audit() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let manager = setup_manager();
    let request = build_action_request_with_stage_policy(
        PluginActionKind::Verify,
        &bundle_path,
        PluginStage::Prod,
        PluginVerificationPolicyContract::Strict,
    );

    let error = manager
        .execute_verify_action(&request)
        .expect_err("prod では bundle 直導線が拒否されるべき");
    assert!(
        error
            .to_string()
            .contains("bundle 直導線は prod で fail-closed"),
        "prod bundle 拒否理由が必要: {error}"
    );

    let events = take_plugin_audit_events();
    let rejected = events
        .iter()
        .find(|event| {
            event
                .envelope
                .metadata
                .get("event.kind")
                .and_then(Value::as_str)
                == Some(PLUGIN_AUDIT_EVENT_BUNDLE_REJECTED)
        })
        .expect("bundle_rejected audit event");
    assert_eq!(
        rejected
            .envelope
            .metadata
            .get("plugin.install.route")
            .and_then(Value::as_str),
        Some("bundle")
    );
}

#[test]
fn plugin_manager_rejects_bundle_route_without_dev_mode_even_offline() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let manager = setup_manager();
    let mut request = build_action_request_with_stage_policy(
        PluginActionKind::Verify,
        &bundle_path,
        PluginStage::Dev,
        PluginVerificationPolicyContract::Strict,
    );
    request.dev_mode = false;
    request.offline_mode = true;

    let error = manager
        .execute_verify_action(&request)
        .expect_err("オフラインでも開発モードの指定が必要");
    assert!(
        error.to_string().contains("dev 環境で --dev と --bundle"),
        "bundle mode 制約エラーが必要: {error}"
    );
}

#[test]
fn plugin_manager_emits_signature_policy_violation_for_all_actions() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let manager = setup_manager();

    for action in [
        PluginActionKind::Install,
        PluginActionKind::Verify,
        PluginActionKind::DryRun,
    ] {
        let _ = take_plugin_audit_events();
        let request = build_action_request_with_stage_policy(
            action,
            &bundle_path,
            PluginStage::Prod,
            PluginVerificationPolicyContract::Permissive,
        );

        let result = match action {
            PluginActionKind::Install => manager.execute_install_action(&request).map(|_| ()),
            PluginActionKind::Verify => manager.execute_verify_action(&request).map(|_| ()),
            PluginActionKind::DryRun => manager.execute_dry_run_action(&request).map(|_| ()),
        };
        assert!(
            result.is_err(),
            "prod+permissive は action={action:?} で fail-closed 拒否されるべき"
        );

        let events = take_plugin_audit_events();
        let has_signature_policy_violation = events.iter().any(|event| {
            event
                .envelope
                .metadata
                .get("event.kind")
                .and_then(Value::as_str)
                == Some("plugin.signature.policy_violation")
        });
        assert!(
            has_signature_policy_violation,
            "action={action:?} で signature.policy_violation が必須"
        );
    }
}

#[test]
fn plugin_manager_rejects_permissive_without_required_audit_fields_for_all_actions() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest_with_effects(dir.path(), &["unsafe"]);
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let manager = setup_manager();

    for action in [
        PluginActionKind::Install,
        PluginActionKind::Verify,
        PluginActionKind::DryRun,
    ] {
        let _ = take_plugin_audit_events();
        let mut request = build_action_request_with_stage_policy(
            action,
            &bundle_path,
            PluginStage::Dev,
            PluginVerificationPolicyContract::Permissive,
        );
        request.extensions.insert(
            "approval_token".to_string(),
            Value::String("token-missing-audit".to_string()),
        );
        request.extensions = JsonMap::new();
        request.extensions.insert(
            "approval_token".to_string(),
            Value::String("token-missing-audit".to_string()),
        );

        let result = match action {
            PluginActionKind::Install => manager.execute_install_action(&request).map(|_| ()),
            PluginActionKind::Verify => manager.execute_verify_action(&request).map(|_| ()),
            PluginActionKind::DryRun => manager.execute_dry_run_action(&request).map(|_| ()),
        };
        assert!(
            result.is_err(),
            "permissive 監査項目欠落時は action={action:?} を拒否すべき"
        );
        let error = result.expect_err("should fail");
        assert!(
            error.to_string().contains("permissive 監査必須項目が不足"),
            "policy violation message should mention missing fields"
        );

        let events = take_plugin_audit_events();
        let has_policy_violation = events.iter().any(|event| {
            event
                .envelope
                .metadata
                .get("plugin.failure_class")
                .and_then(Value::as_str)
                == Some("policy_violation")
        });
        assert!(
            has_policy_violation,
            "action={action:?} で policy_violation が監査へ残るべき"
        );
    }
}

#[test]
fn plugin_manager_rejects_permissive_with_invalid_audit_field_values() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest_with_effects(dir.path(), &["unsafe"]);
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let manager = setup_manager();

    let mut request = build_action_request_with_stage_policy(
        PluginActionKind::Verify,
        &bundle_path,
        PluginStage::Dev,
        PluginVerificationPolicyContract::Permissive,
    );
    request.extensions.insert(
        "approval_token".to_string(),
        Value::String("token-invalid-audit".to_string()),
    );
    let permissive_audit = request
        .extensions
        .get_mut("permissive_audit")
        .and_then(Value::as_object_mut)
        .expect("permissive_audit object");
    permissive_audit.insert("reason_detail".to_string(), Value::String(String::new()));
    permissive_audit.insert("expires_at".to_string(), Value::Bool(true));

    let error = manager
        .execute_verify_action(&request)
        .expect_err("不正値を含む permissive 監査は拒否されるべき");
    assert!(
        error
            .to_string()
            .contains("permissive 監査必須項目が不足しています"),
        "policy violation メッセージが必要: {error}"
    );
    assert!(
        error.to_string().contains("不正値"),
        "不正値検出を含むべき: {error}"
    );
}

#[test]
fn plugin_manager_treats_expired_permissive_as_strict_for_all_actions() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest_with_effects(dir.path(), &["unsafe"]);
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let manager = setup_manager();

    for action in [
        PluginActionKind::Install,
        PluginActionKind::Verify,
        PluginActionKind::DryRun,
    ] {
        let _ = take_plugin_audit_events();
        let mut request = build_action_request_with_stage_policy(
            action,
            &bundle_path,
            PluginStage::Dev,
            PluginVerificationPolicyContract::Permissive,
        );
        request.extensions.insert(
            "approval_token".to_string(),
            Value::String("token-expired-audit".to_string()),
        );
        let permissive_audit = request
            .extensions
            .get_mut("permissive_audit")
            .and_then(Value::as_object_mut)
            .expect("permissive_audit object");
        permissive_audit.insert(
            "expires_at".to_string(),
            Value::String("2000-01-01T00:00:00Z".to_string()),
        );

        let result = match action {
            PluginActionKind::Install => manager.execute_install_action(&request).map(|_| ()),
            PluginActionKind::Verify => manager.execute_verify_action(&request).map(|_| ()),
            PluginActionKind::DryRun => manager.execute_dry_run_action(&request).map(|_| ()),
        };
        let error = result.expect_err("期限切れ permissive は strict 再評価で拒否されるべき");
        assert!(
            error.to_string().contains("integrity envelope")
                || error
                    .to_string()
                    .contains(SandboxRejectReason::UnsafeApprovalTokenRequired.code()),
            "strict 再評価時の拒否理由（integrity または approval token）が必要: {error}"
        );

        let events = take_plugin_audit_events();
        let has_strict_mode = events.iter().any(|event| {
            event
                .envelope
                .metadata
                .get("plugin.policy.mode")
                .and_then(Value::as_str)
                == Some("strict")
        });
        assert!(
            has_strict_mode,
            "action={action:?} で期限切れ permissive は strict mode で監査されるべき"
        );
    }
}

#[test]
fn plugin_manager_rejects_permissive_with_invalid_expires_at_format() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest_with_effects(dir.path(), &["unsafe"]);
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let manager = setup_manager();

    let mut request = build_action_request_with_stage_policy(
        PluginActionKind::Verify,
        &bundle_path,
        PluginStage::Dev,
        PluginVerificationPolicyContract::Permissive,
    );
    request.extensions.insert(
        "approval_token".to_string(),
        Value::String("token-invalid-expires".to_string()),
    );
    let permissive_audit = request
        .extensions
        .get_mut("permissive_audit")
        .and_then(Value::as_object_mut)
        .expect("permissive_audit object");
    permissive_audit.insert(
        "expires_at".to_string(),
        Value::String("invalid-expires-at".to_string()),
    );

    let error = manager
        .execute_verify_action(&request)
        .expect_err("expires_at 不正形式は拒否されるべき");
    assert!(
        error.to_string().contains("RFC3339"),
        "expires_at 形式エラーを明示するべき: {error}"
    );
}

#[test]
fn plugin_manager_policy_precedence_uses_config_over_env_when_cli_absent() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    std::env::set_var("REML_PLUGIN_POLICY", "permissive");
    std::env::set_var("REML_PLUGIN_STAGE", "prod");

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let manager = setup_manager();
    let mut request = build_action_request(PluginActionKind::Verify, &bundle_path);
    request
        .extensions
        .insert("install.route".into(), Value::String("registry".into()));
    request.policy = None;
    request.requested_stage = None;
    request.extensions.insert(
        "config.policy".to_string(),
        Value::String("strict".to_string()),
    );
    request.extensions.insert(
        "config.stage".to_string(),
        Value::String("staging".to_string()),
    );

    let error = manager
        .execute_verify_action(&request)
        .expect_err("config strict policy should override env permissive");
    assert!(
        error.to_string().contains("integrity envelope"),
        "strict 検証による integrity エラーになるべき: {error}"
    );

    let events = take_plugin_audit_events();
    let register_api = events
        .iter()
        .find(|event| {
            event
                .envelope
                .metadata
                .get("event.kind")
                .and_then(|value| value.as_str())
                == Some("plugin.register_api")
        })
        .expect("register_api event");
    assert_eq!(
        register_api
            .envelope
            .metadata
            .get("plugin.policy.stage_source")
            .and_then(|value| value.as_str()),
        Some("config")
    );
    assert_eq!(
        register_api
            .envelope
            .metadata
            .get("plugin.policy.mode_source")
            .and_then(|value| value.as_str()),
        Some("config")
    );

    std::env::remove_var("REML_PLUGIN_POLICY");
    std::env::remove_var("REML_PLUGIN_STAGE");
}

#[test]
fn plugin_manager_policy_precedence_uses_env_over_default_when_cli_and_config_absent() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    std::env::set_var("REML_PLUGIN_POLICY", "strict");
    std::env::set_var("REML_PLUGIN_STAGE", "staging");

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let manager = setup_manager();
    let mut request = build_action_request(PluginActionKind::Verify, &bundle_path);
    request.policy_profile = PluginVerificationPolicyContract::Permissive;
    request
        .extensions
        .insert("install.route".into(), Value::String("registry".into()));
    request.policy = None;
    request.requested_stage = None;
    request.extensions.remove("config.policy");
    request.extensions.remove("config.stage");

    let error = manager
        .execute_verify_action(&request)
        .expect_err("env strict は default(dev permissive) より優先されるべき");
    assert!(
        error.to_string().contains("integrity envelope"),
        "strict 検証による integrity エラーになるべき: {error}"
    );

    let events = take_plugin_audit_events();
    let register_api = events
        .iter()
        .find(|event| {
            event
                .envelope
                .metadata
                .get("event.kind")
                .and_then(|value| value.as_str())
                == Some("plugin.register_api")
        })
        .expect("register_api event");
    assert_eq!(
        register_api
            .envelope
            .metadata
            .get("plugin.policy.stage_source")
            .and_then(|value| value.as_str()),
        Some("env")
    );
    assert_eq!(
        register_api
            .envelope
            .metadata
            .get("plugin.policy.mode_source")
            .and_then(|value| value.as_str()),
        Some("env")
    );

    std::env::remove_var("REML_PLUGIN_POLICY");
    std::env::remove_var("REML_PLUGIN_STAGE");
}

#[test]
fn plugin_manager_rejects_safe_class_when_network_access_is_full() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest_with_effects(dir.path(), &["audit"]);
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let manager = setup_manager();
    let mut request = build_action_request_with_stage_policy(
        PluginActionKind::Verify,
        &bundle_path,
        PluginStage::Dev,
        PluginVerificationPolicyContract::Strict,
    );
    request.extensions.insert(
        "sandbox.network_access".to_string(),
        Value::String("full".to_string()),
    );

    let result = manager.execute_verify_action(&request);
    assert!(
        result.is_err(),
        "safe class + network=full は拒否されるべき"
    );
    let error = result.expect_err("must fail");
    assert!(
        error.to_string().contains("safe class"),
        "safe class violation を含むべき: {error}"
    );
    assert!(
        error
            .to_string()
            .contains(SandboxRejectReason::SafeNetworkMustBeNone.code()),
        "拒否理由コードが含まれるべき: {error}"
    );

    let events = take_plugin_audit_events();
    let has_evaluate_sandbox = events.iter().any(|event| {
        event
            .envelope
            .metadata
            .get("event.kind")
            .and_then(Value::as_str)
            == Some("plugin.evaluate_sandbox")
    });
    assert!(
        has_evaluate_sandbox,
        "class 不一致拒否時は plugin.evaluate_sandbox が記録されるべき"
    );
    let has_policy_violation = events.iter().any(|event| {
        event
            .envelope
            .metadata
            .get("plugin.failure_class")
            .and_then(Value::as_str)
            == Some("policy_violation")
    });
    assert!(
        has_policy_violation,
        "class 不一致拒否時は policy_violation が記録されるべき"
    );
}

#[test]
fn plugin_manager_requires_approval_token_for_unsafe_class() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest_with_effects(dir.path(), &["unsafe"]);
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let manager = setup_manager();

    let request = build_action_request(PluginActionKind::Verify, &bundle_path);
    let result = manager.execute_verify_action(&request);
    assert!(
        result.is_err(),
        "unsafe class は承認トークンなしで拒否されるべき"
    );
    let error = result.expect_err("must fail");
    assert!(
        error.to_string().contains("approval token"),
        "approval token 必須エラーを含むべき: {error}"
    );

    let mut allowed_request = build_action_request(PluginActionKind::Verify, &bundle_path);
    allowed_request.extensions.insert(
        "approval_token".to_string(),
        Value::String("token-unsafe-allow".to_string()),
    );
    let response = manager
        .execute_verify_action(&allowed_request)
        .expect("approval token ありなら verify が通るべき");
    assert_eq!(
        response.decision,
        reml_runtime::runtime::plugin_contract::PluginDecision::Allow
    );
}

#[test]
fn plugin_manager_installs_unsafe_class_when_approval_token_present() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest_with_effects(dir.path(), &["unsafe"]);
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let manager = setup_manager();

    let mut request = build_action_request(PluginActionKind::Install, &bundle_path);
    request.extensions.insert(
        "approval_token".to_string(),
        Value::String("token-unsafe-install".to_string()),
    );

    let response = manager
        .execute_install_action(&request)
        .expect("approval token ありなら unsafe install が通るべき");
    assert_eq!(
        response.decision,
        reml_runtime::runtime::plugin_contract::PluginDecision::Allow
    );
    assert_eq!(
        manager.state_of("plugin.demo"),
        Some(PluginRuntimeState::Loaded)
    );
}

#[test]
fn plugin_manager_rejects_safe_class_with_balanced_profile() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest_with_effects(dir.path(), &["audit"]);
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let manager = setup_manager();
    let request = build_action_request_with_stage_policy(
        PluginActionKind::Verify,
        &bundle_path,
        PluginStage::Dev,
        PluginVerificationPolicyContract::Balanced,
    );

    let result = manager.execute_verify_action(&request);
    assert!(
        result.is_err(),
        "safe class は balanced profile で拒否されるべき"
    );
    let error = result.expect_err("must fail");
    assert!(
        error.to_string().contains("最低 `strict`"),
        "profile 下限制約エラーを含むべき: {error}"
    );
}

#[test]
fn plugin_manager_rejects_privileged_class_with_permissive_profile() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest_with_effects(dir.path(), &["security"]);
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let manager = setup_manager();
    let request = build_action_request_with_stage_policy(
        PluginActionKind::Verify,
        &bundle_path,
        PluginStage::Dev,
        PluginVerificationPolicyContract::Permissive,
    );

    let result = manager.execute_verify_action(&request);
    assert!(
        result.is_err(),
        "privileged class は permissive profile で拒否されるべき"
    );
    let error = result.expect_err("must fail");
    assert!(
        error.to_string().contains("最低 `balanced`"),
        "profile 下限制約エラーを含むべき: {error}"
    );
}

#[test]
fn plugin_manager_allows_privileged_class_with_strict_or_balanced_profile() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest_with_effects(dir.path(), &["security"]);
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let manager = setup_manager();

    for policy in [
        PluginVerificationPolicyContract::Strict,
        PluginVerificationPolicyContract::Balanced,
    ] {
        let request = build_action_request_with_stage_policy(
            PluginActionKind::Verify,
            &bundle_path,
            PluginStage::Dev,
            policy,
        );
        let error = manager
            .execute_verify_action(&request)
            .expect_err("integrity envelope なし bundle の strict/balanced verify は失敗するべき");
        assert!(
            error.to_string().contains("integrity envelope"),
            "policy={policy:?} は class/profile を通過し integrity エラーへ到達するべき: {error}"
        );
    }
}

#[test]
fn plugin_manager_allows_unsafe_class_with_strict_or_balanced_profile_when_token_present() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest_with_effects(dir.path(), &["unsafe"]);
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let manager = setup_manager();

    for policy in [
        PluginVerificationPolicyContract::Strict,
        PluginVerificationPolicyContract::Balanced,
    ] {
        let mut request = build_action_request_with_stage_policy(
            PluginActionKind::Verify,
            &bundle_path,
            PluginStage::Dev,
            policy,
        );
        request.extensions.insert(
            "approval_token".to_string(),
            Value::String("token-for-profile-check".to_string()),
        );
        let error = manager
            .execute_verify_action(&request)
            .expect_err("integrity envelope なし bundle の strict/balanced verify は失敗するべき");
        assert!(
            error.to_string().contains("integrity envelope"),
            "policy={policy:?} は class/profile を通過し integrity エラーへ到達するべき: {error}"
        );
    }
}

#[test]
fn plugin_manager_rejects_non_numeric_memory_limit_override() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest_with_effects(dir.path(), &["audit"]);
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let manager = setup_manager();
    let mut request = build_action_request(PluginActionKind::Verify, &bundle_path);
    request.extensions.insert(
        "sandbox.memory_limit_mb".to_string(),
        Value::String("128".to_string()),
    );

    let error = manager
        .execute_verify_action(&request)
        .expect_err("文字列 memory_limit は拒否されるべき");
    assert!(
        error
            .to_string()
            .contains("sandbox.memory_limit_mb must be unsigned integer"),
        "型不正理由を含むべき: {error}"
    );
}

#[test]
fn plugin_manager_rejects_non_numeric_cpu_limit_override() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest_with_effects(dir.path(), &["audit"]);
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let manager = setup_manager();
    let mut request = build_action_request(PluginActionKind::Verify, &bundle_path);
    request.extensions.insert(
        "sandbox.cpu_limit_millis".to_string(),
        Value::String("500".to_string()),
    );

    let error = manager
        .execute_verify_action(&request)
        .expect_err("文字列 cpu_limit は拒否されるべき");
    assert!(
        error
            .to_string()
            .contains("sandbox.cpu_limit_millis must be unsigned integer"),
        "型不正理由を含むべき: {error}"
    );
}

#[test]
fn plugin_manager_supports_runtime_artifacts_canonical_path() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_runtime_artifacts_bundle(dir.path(), "wasm", None);
    append_bundle_integrity_envelope(&bundle_path);

    let manager = setup_manager();
    manager
        .load_bundle_and_attach(&bundle_path, VerificationPolicy::Strict)
        .expect("canonical runtime_artifacts bundle should be installable");
    assert_eq!(
        manager.state_of("plugin.demo"),
        Some(PluginRuntimeState::Loaded)
    );
}
