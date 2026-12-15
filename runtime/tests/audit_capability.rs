use once_cell::sync::Lazy;
use reml_runtime::{
    audit::AuditEvent,
    capability::plugin::PluginCapabilityMetadata,
    capability::registry::{self, CapabilityRegistry},
    runtime::{
        bridge::RuntimeBridgeRegistry,
        plugin::{
            take_plugin_audit_events, PluginLoader, PLUGIN_AUDIT_EVENT_BUNDLE_REJECTED,
            PLUGIN_AUDIT_EVENT_PHASES,
        },
        plugin_bridge::PluginMetadataBridge,
        plugin_contract::{
            PluginActionKind, PluginActionRequest, PluginStage, PluginVerificationPolicyContract,
        },
        plugin_manager::PluginRuntimeManager,
    },
    stage::{StageId, StageRequirement},
};
use serde_json::Value;
use std::{collections::BTreeSet, fs, path::PathBuf, sync::Mutex};
use tempfile::tempdir;

static CAPABILITY_TEST_GUARD: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

fn setup_registry() -> &'static CapabilityRegistry {
    registry::reset_for_tests();
    CapabilityRegistry::registry()
}

#[test]
fn capability_check_success_event_contains_required_metadata() {
    let _guard = CAPABILITY_TEST_GUARD.lock().unwrap();
    let registry = setup_registry();
    let required_effects = vec!["io".to_string()];
    registry
        .verify_capability(
            "io.fs.read",
            StageRequirement::AtLeast(StageId::Stable),
            &required_effects,
        )
        .expect("builtin capability should satisfy stable stage");
    let event = latest_capability_event(registry);
    assert_eq!(event.event_kind(), Some("capability_check"));
    event.validate().expect("metadata must satisfy schema");
    let metadata = &event.envelope.metadata;
    assert_eq!(
        metadata.get("capability.result").and_then(Value::as_str),
        Some("success")
    );
    assert_eq!(
        metadata
            .get("effect.required_effects")
            .and_then(Value::as_array)
            .map(|values| values.first().and_then(Value::as_str)),
        Some(Some("io"))
    );
    assert_matches_golden(&event, "capability_check_success.jsonl");
}

#[test]
fn capability_check_stage_violation_is_recorded() {
    let _guard = CAPABILITY_TEST_GUARD.lock().unwrap();
    let registry = setup_registry();
    let error = registry
        .verify_capability(
            "io.fs.read",
            StageRequirement::Exact(StageId::Experimental),
            &[],
        )
        .expect_err("stage mismatch must fail");
    assert_eq!(error.code(), "capability.stage.mismatch");
    let event = latest_capability_event(registry);
    assert_eq!(event.event_kind(), Some("capability_check"));
    event.validate().expect("metadata must satisfy schema");
    let metadata = &event.envelope.metadata;
    assert_eq!(
        metadata.get("capability.result").and_then(Value::as_str),
        Some("error")
    );
    assert_eq!(
        metadata
            .get("capability.error.code")
            .and_then(Value::as_str),
        Some("capability.stage.mismatch")
    );
    assert_matches_golden(&event, "capability_check_stage_violation.jsonl");
}

#[test]
fn capability_check_plugin_manifest_path_is_recorded() {
    let _guard = CAPABILITY_TEST_GUARD.lock().unwrap();
    let registry = setup_registry();
    registry
        .register_plugin_capability(
            "plugin.demo.async",
            StageId::Stable,
            &["io.async"],
            PluginCapabilityMetadata::new(
                "plugin.demo",
                Some("0.1.0"),
                vec!["plugin.demo.async".to_string()],
            ),
            Some(PathBuf::from("plugin/reml.toml")),
        )
        .expect("register plugin capability");
    let required_effects = vec!["io.async".to_string()];
    registry
        .verify_capability(
            "plugin.demo.async",
            StageRequirement::AtLeast(StageId::Stable),
            &required_effects,
        )
        .expect("plugin capability should satisfy stable stage");
    let event = latest_capability_event(registry);
    assert_eq!(event.event_kind(), Some("capability_check"));
    event.validate().expect("metadata must satisfy schema");
    let metadata = &event.envelope.metadata;
    assert_eq!(
        metadata.get("effect.manifest_path").and_then(Value::as_str),
        Some("plugin/reml.toml")
    );
    assert_matches_golden(&event, "capability_check_plugin_manifest_path.jsonl");
}

#[test]
fn plugin_signature_policy_violation_event_contains_required_metadata() {
    let _guard = CAPABILITY_TEST_GUARD.lock().unwrap();
    let _runtime_guard = reml_runtime::test_support::lock();
    registry::reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    let bundle_path = write_plugin_bundle(dir.path());
    let manager = PluginRuntimeManager::new(
        reml_runtime::runtime::plugin::PluginLoader::new(),
        Box::new(PluginMetadataBridge::new()),
    );
    let request = PluginActionRequest {
        action: PluginActionKind::Verify,
        request_id: "req-audit-signature-policy-violation".to_string(),
        stage: PluginStage::Prod,
        plugin_ref: bundle_path.to_string_lossy().to_string(),
        policy_profile: PluginVerificationPolicyContract::Permissive,
        artifact_digest: None,
        caller_context: serde_json::Map::new(),
        bundle_ref: Some(bundle_path.to_string_lossy().to_string()),
        requested_stage: Some(PluginStage::Prod),
        policy: Some(PluginVerificationPolicyContract::Permissive),
        dev_mode: false,
        offline_mode: true,
        legacy_module_path: false,
        extensions: permissive_audit_extensions(),
    };

    let _ = manager
        .execute_verify_action(&request)
        .expect_err("prod + permissive は拒否されるべき");

    let events = take_plugin_audit_events();
    let violation = events
        .into_iter()
        .find(|event| event.event_kind() == Some("plugin.signature.policy_violation"))
        .expect("plugin.signature.policy_violation が必要");
    violation
        .validate()
        .expect("signature_policy_violation 監査イベントは schema 準拠であるべき");
    assert_eq!(
        violation
            .envelope
            .metadata
            .get("plugin.failure_class")
            .and_then(Value::as_str),
        Some("policy_violation")
    );
}

#[test]
fn plugin_action_emits_all_phase_events_with_required_metadata() {
    let _guard = CAPABILITY_TEST_GUARD.lock().unwrap();
    let _runtime_guard = reml_runtime::test_support::lock();
    registry::reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    let bundle_path = write_signed_plugin_bundle(dir.path());
    let manager =
        PluginRuntimeManager::new(PluginLoader::new(), Box::new(PluginMetadataBridge::new()));
    let request = PluginActionRequest {
        action: PluginActionKind::Verify,
        request_id: "req-audit-phase-events".to_string(),
        stage: PluginStage::Dev,
        plugin_ref: bundle_path.to_string_lossy().to_string(),
        policy_profile: PluginVerificationPolicyContract::Strict,
        artifact_digest: None,
        caller_context: serde_json::Map::new(),
        bundle_ref: Some(bundle_path.to_string_lossy().to_string()),
        requested_stage: Some(PluginStage::Dev),
        policy: Some(PluginVerificationPolicyContract::Strict),
        dev_mode: true,
        offline_mode: true,
        legacy_module_path: false,
        extensions: serde_json::Map::new(),
    };

    let response = manager
        .execute_verify_action(&request)
        .expect("signed bundle verify should succeed");
    assert_eq!(
        response.source.as_deref(),
        Some("bundle"),
        "source=bundle should be preserved"
    );

    let events = take_plugin_audit_events();
    let event_kinds = events
        .iter()
        .filter_map(|event| event.event_kind().map(ToString::to_string))
        .collect::<BTreeSet<_>>();
    for expected in PLUGIN_AUDIT_EVENT_PHASES {
        assert!(
            event_kinds.contains(expected),
            "plugin 監査イベント6区分 `{expected}` が不足: {event_kinds:?}"
        );
    }

    let resolve = events
        .iter()
        .find(|event| event.event_kind() == Some("plugin.resolve"))
        .expect("plugin.resolve should be recorded");
    resolve
        .validate()
        .expect("plugin.resolve event should satisfy required metadata");
    assert_eq!(
        resolve
            .envelope
            .metadata
            .get("plugin.resolve.source")
            .and_then(Value::as_str),
        Some("bundle")
    );
}

#[test]
fn plugin_evaluate_sandbox_rejection_event_contains_failure_metadata() {
    let _guard = CAPABILITY_TEST_GUARD.lock().unwrap();
    let _runtime_guard = reml_runtime::test_support::lock();
    registry::reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    let bundle_path = write_plugin_bundle(dir.path());
    let manager = PluginRuntimeManager::new(
        reml_runtime::runtime::plugin::PluginLoader::new(),
        Box::new(PluginMetadataBridge::new()),
    );
    let mut request = PluginActionRequest {
        action: PluginActionKind::Verify,
        request_id: "req-audit-evaluate-sandbox".to_string(),
        stage: PluginStage::Dev,
        plugin_ref: bundle_path.to_string_lossy().to_string(),
        policy_profile: PluginVerificationPolicyContract::Strict,
        artifact_digest: None,
        caller_context: serde_json::Map::new(),
        bundle_ref: Some(bundle_path.to_string_lossy().to_string()),
        requested_stage: Some(PluginStage::Dev),
        policy: Some(PluginVerificationPolicyContract::Strict),
        dev_mode: true,
        offline_mode: true,
        legacy_module_path: false,
        extensions: serde_json::Map::new(),
    };
    request.extensions.insert(
        "sandbox.network_access".to_string(),
        Value::String("full".to_string()),
    );

    let _ = manager
        .execute_verify_action(&request)
        .expect_err("safe class + network=full は拒否されるべき");

    let events = take_plugin_audit_events();
    let evaluate_sandbox = events
        .into_iter()
        .find(|event| event.event_kind() == Some("plugin.evaluate_sandbox"))
        .expect("plugin.evaluate_sandbox が必要");
    evaluate_sandbox
        .validate()
        .expect("evaluate_sandbox 監査イベントは schema 準拠であるべき");
    assert_eq!(
        evaluate_sandbox
            .envelope
            .metadata
            .get("plugin.failure_class")
            .and_then(Value::as_str),
        Some("policy_violation")
    );
}

#[test]
fn plugin_bundle_rejected_event_contains_required_metadata() {
    let _guard = CAPABILITY_TEST_GUARD.lock().unwrap();
    let _runtime_guard = reml_runtime::test_support::lock();
    registry::reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    let bundle_path = write_signed_plugin_bundle(dir.path());
    let manager =
        PluginRuntimeManager::new(PluginLoader::new(), Box::new(PluginMetadataBridge::new()));
    let request = PluginActionRequest {
        action: PluginActionKind::Verify,
        request_id: "req-audit-bundle-rejected".to_string(),
        stage: PluginStage::Prod,
        plugin_ref: bundle_path.to_string_lossy().to_string(),
        policy_profile: PluginVerificationPolicyContract::Strict,
        artifact_digest: None,
        caller_context: serde_json::Map::new(),
        bundle_ref: Some(bundle_path.to_string_lossy().to_string()),
        requested_stage: Some(PluginStage::Prod),
        policy: Some(PluginVerificationPolicyContract::Strict),
        dev_mode: false,
        offline_mode: false,
        legacy_module_path: false,
        extensions: serde_json::Map::new(),
    };

    let _ = manager
        .execute_verify_action(&request)
        .expect_err("prod bundle route should be fail-closed rejected");

    let events = take_plugin_audit_events();
    let bundle_rejected = events
        .into_iter()
        .find(|event| event.event_kind() == Some(PLUGIN_AUDIT_EVENT_BUNDLE_REJECTED))
        .expect("plugin.install.bundle_rejected should be recorded");
    bundle_rejected
        .validate()
        .expect("bundle_rejected event should satisfy required metadata");
    assert_eq!(
        bundle_rejected
            .envelope
            .metadata
            .get("plugin.failure_class")
            .and_then(Value::as_str),
        Some("policy_violation")
    );
    assert_eq!(
        bundle_rejected
            .envelope
            .metadata
            .get("plugin.install.route")
            .and_then(Value::as_str),
        Some("bundle")
    );
}

fn latest_capability_event(registry: &CapabilityRegistry) -> AuditEvent {
    let mut events = registry.capability_checks();
    events
        .pop()
        .expect("a capability check event must be recorded")
}

fn write_signed_plugin_bundle(dir: &std::path::Path) -> PathBuf {
    let bundle_path = write_plugin_bundle(dir);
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
  "bundle_id": "bundle.audit",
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

fn write_plugin_bundle(dir: &std::path::Path) -> PathBuf {
    let plugin_dir = dir.join("plugin");
    fs::create_dir_all(&plugin_dir).expect("plugin dir");
    fs::write(
        plugin_dir.join("reml.toml"),
        r#"
[project]
name = "plugin.audit"
version = "0.1.0"
kind = "plugin"

[run.target]
capabilities = [
  { id = "plugin.audit.cap", stage = "beta", declared_effects = ["audit"] }
]
"#,
    )
    .expect("manifest");
    fs::write(plugin_dir.join("plugin.wasm"), b"wasm-demo").expect("module");
    let bundle_path = dir.join("bundle.json");
    fs::write(
        &bundle_path,
        r#"
{
  "bundle_id": "bundle.audit",
  "bundle_version": "0.1.0",
  "plugins": [
    { "manifest_path": "plugin/reml.toml", "runtime_artifacts": [{"kind":"wasm","target":"native","path_or_uri":"plugin/plugin.wasm"}] }
  ]
}
"#,
    )
    .expect("bundle");
    bundle_path
}

fn permissive_audit_extensions() -> serde_json::Map<String, Value> {
    let mut fields = serde_json::Map::new();
    fields.insert(
        "reason_code".to_string(),
        Value::String("manual_override".to_string()),
    );
    fields.insert(
        "reason_detail".to_string(),
        Value::String("audit test".to_string()),
    );
    fields.insert(
        "actor_id".to_string(),
        Value::String("user:test".to_string()),
    );
    fields.insert("actor_authn".to_string(), Value::String("mfa".to_string()));
    fields.insert(
        "target_plugin".to_string(),
        Value::String("plugin.audit".to_string()),
    );
    fields.insert(
        "target_digest".to_string(),
        Value::String("sha256:audit".to_string()),
    );
    fields.insert(
        "effective_scope".to_string(),
        Value::String("test".to_string()),
    );
    fields.insert(
        "expires_at".to_string(),
        Value::String("2099-01-01T00:00:00Z".to_string()),
    );
    let mut extensions = serde_json::Map::new();
    extensions.insert("permissive_audit".to_string(), Value::Object(fields));
    extensions
}

fn assert_matches_golden(event: &AuditEvent, golden_name: &str) {
    let mut normalized = event.clone();
    normalized.timestamp = "1970-01-01T00:00:00Z".into();
    let json = serde_json::to_string(&normalized).expect("serialize capability audit log");
    let path = golden_path(golden_name);
    let expected =
        fs::read_to_string(&path).unwrap_or_else(|err| panic!("missing golden {:?}: {err}", path));
    let expected = expected.trim_end_matches(['\n', '\r']);
    assert_eq!(
        json, expected,
        "capability audit event differed from golden {:?}",
        path
    );
}

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/audit")
        .join(name)
}
