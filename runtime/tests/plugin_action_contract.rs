use std::fs;
use std::path::{Path, PathBuf};

use reml_runtime::{
    capability::registry::{reset_for_tests, CapabilityError, CapabilityRegistry},
    runtime::{
        bridge::RuntimeBridgeRegistry,
        plugin::{take_plugin_audit_events, PluginFailureClass, PluginLoader},
        plugin_bridge::PluginMetadataBridge,
        plugin_contract::{
            PluginActionKind, PluginActionRequest, PluginDecision, PluginDryRunCheck,
            PluginDryRunResponse, PluginInstallResponse, PluginInstalledEntry,
            PluginResolvedRuntimeArtifact, PluginStage, PluginVerificationPolicyContract,
            PluginVerificationResult, PluginVerifyResponse,
        },
        plugin_manager::{PluginRuntimeManager, PluginRuntimeState},
    },
    stage::{StageId, StageRequirement},
};
use serde_json::{json, Map as JsonMap, Value};
use tempfile::tempdir;

fn setup_manager() -> PluginRuntimeManager {
    PluginRuntimeManager::new(PluginLoader::new(), Box::new(PluginMetadataBridge::new()))
}

fn write_plugin_manifest_with_effects(dir: &Path, effects: &[&str]) -> PathBuf {
    let plugin_dir = dir.join("plugin");
    fs::create_dir_all(&plugin_dir).expect("plugin dir");
    let effects_list = effects
        .iter()
        .map(|effect| format!("\"{effect}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let manifest_path = plugin_dir.join("reml.toml");
    fs::write(
        &manifest_path,
        format!(
            r#"
[project]
name = "plugin.contract"
version = "0.1.0"
kind = "plugin"

[run.target]
capabilities = [
  {{ id = "plugin.contract.audit", stage = "beta", declared_effects = [{effects_list}] }}
]
"#
        ),
    )
    .expect("write manifest");
    manifest_path
}

fn write_plugin_manifest(dir: &Path) -> PathBuf {
    write_plugin_manifest_with_effects(dir, &["audit"])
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
  "bundle_id": "bundle.contract",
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
  "bundle_id": "bundle.contract",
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

fn permissive_audit_extensions() -> JsonMap<String, Value> {
    let mut fields = JsonMap::new();
    fields.insert(
        "reason_code".to_string(),
        Value::String("manual_override".to_string()),
    );
    fields.insert(
        "reason_detail".to_string(),
        Value::String("contract dry-run".to_string()),
    );
    fields.insert(
        "actor_id".to_string(),
        Value::String("user:test".to_string()),
    );
    fields.insert("actor_authn".to_string(), Value::String("mfa".to_string()));
    fields.insert(
        "target_plugin".to_string(),
        Value::String("plugin.contract".to_string()),
    );
    fields.insert(
        "target_digest".to_string(),
        Value::String("sha256:contract".to_string()),
    );
    fields.insert(
        "effective_scope".to_string(),
        Value::String("test".to_string()),
    );
    fields.insert(
        "expires_at".to_string(),
        Value::String("2099-01-01T00:00:00Z".to_string()),
    );

    let mut extensions = JsonMap::new();
    extensions.insert("permissive_audit".to_string(), Value::Object(fields));
    extensions
}

fn sample_resolved_runtime_artifact() -> PluginResolvedRuntimeArtifact {
    PluginResolvedRuntimeArtifact {
        abi_version: None,
        kind: "wasm".to_string(),
        target: "native".to_string(),
        path_or_uri: "plugin/plugin.wasm".to_string(),
        digest: Some("sha256:deadbeef".to_string()),
        signature: Some("sig-artifact".to_string()),
        capability_profile: Some("safe".to_string()),
        stage_requirement: Some(StageRequirement::Exact(StageId::Stable)),
    }
}

#[test]
fn plugin_action_request_round_trip_preserves_fields() {
    let mut extensions = JsonMap::new();
    extensions.insert(
        "request_id".to_string(),
        Value::String("req-001".to_string()),
    );
    extensions.insert("caller".to_string(), json!({"source": "cli"}));

    let request = PluginActionRequest {
        action: PluginActionKind::Install,
        request_id: "req-001".to_string(),
        stage: PluginStage::Dev,
        plugin_ref: "registry://demo/plugin".to_string(),
        policy_profile: PluginVerificationPolicyContract::Balanced,
        artifact_digest: Some("sha256:beef".to_string()),
        caller_context: {
            let mut map = JsonMap::new();
            map.insert("source".to_string(), Value::String("cli".to_string()));
            map
        },
        bundle_ref: Some("file:///tmp/bundle.json".to_string()),
        requested_stage: Some(PluginStage::Dev),
        policy: Some(PluginVerificationPolicyContract::Permissive),
        dev_mode: true,
        offline_mode: true,
        legacy_module_path: true,
        extensions,
    };

    let encoded = serde_json::to_string(&request).expect("request serialize");
    let decoded: PluginActionRequest = serde_json::from_str(&encoded).expect("request deserialize");
    assert_eq!(decoded, request);
}

#[test]
fn plugin_action_request_uses_snake_case_contract_keys() {
    let request = PluginActionRequest {
        action: PluginActionKind::Verify,
        request_id: "req-schema".to_string(),
        stage: PluginStage::Staging,
        plugin_ref: "reml:pkg/demo@1.0.0".to_string(),
        policy_profile: PluginVerificationPolicyContract::Strict,
        artifact_digest: Some("sha256:abcd".to_string()),
        caller_context: JsonMap::new(),
        bundle_ref: Some("/tmp/demo.bundle.json".to_string()),
        requested_stage: Some(PluginStage::Prod),
        policy: Some(PluginVerificationPolicyContract::Permissive),
        dev_mode: true,
        offline_mode: false,
        legacy_module_path: true,
        extensions: JsonMap::new(),
    };
    let encoded = serde_json::to_value(&request).expect("request json");
    let object = encoded.as_object().expect("json object");
    assert!(object.contains_key("request_id"));
    assert!(object.contains_key("plugin_ref"));
    assert!(object.contains_key("policy_profile"));
    assert!(object.contains_key("artifact_digest"));
    assert!(object.contains_key("requested_deployment_stage"));
    assert!(object.contains_key("legacy_module_path"));
    assert!(!object.contains_key("requestId"));
    assert!(!object.contains_key("pluginRef"));
    assert!(!object.contains_key("policyProfile"));
    assert!(!object.contains_key("requestedStage"));
    assert!(!object.contains_key("legacyModulePath"));
}

#[test]
fn plugin_action_wire_rejects_retired_stage_field_names() {
    let canonical = serde_json::to_value(PluginActionRequest {
        action: PluginActionKind::Verify,
        request_id: "req-old-stage".to_string(),
        stage: PluginStage::Staging,
        plugin_ref: "reml:pkg/demo@1.0.0".to_string(),
        policy_profile: PluginVerificationPolicyContract::Strict,
        artifact_digest: None,
        caller_context: JsonMap::new(),
        bundle_ref: None,
        requested_stage: Some(PluginStage::Prod),
        policy: None,
        dev_mode: false,
        offline_mode: false,
        legacy_module_path: false,
        extensions: JsonMap::new(),
    })
    .unwrap();
    let mut old_stage = canonical.clone();
    let object = old_stage.as_object_mut().unwrap();
    let stage = object.remove("deployment_stage").unwrap();
    object.insert("stage".into(), stage);
    assert!(serde_json::from_value::<PluginActionRequest>(old_stage).is_err());

    let mut old_requested = canonical;
    let object = old_requested.as_object_mut().unwrap();
    let requested_stage = object.remove("requested_deployment_stage").unwrap();
    object.insert("requested_stage".into(), requested_stage);
    assert!(serde_json::from_value::<PluginActionRequest>(old_requested).is_err());
}

#[test]
fn plugin_install_response_round_trip_preserves_fields() {
    let response = PluginInstallResponse {
        decision: PluginDecision::Allow,
        source: Some("registry".to_string()),
        resolved_artifacts: vec!["registry://demo/plugin@0.1.0".to_string()],
        resolved_runtime_artifacts: vec![sample_resolved_runtime_artifact()],
        audit_event_id: "audit.install.001".to_string(),
        failure_class: None,
        bundle_id: Some("bundle.demo".to_string()),
        bundle_version: Some("0.1.0".to_string()),
        installed_plugins: vec![PluginInstalledEntry {
            plugin_id: "plugin.demo".to_string(),
            capabilities: vec!["plugin.demo.audit".to_string()],
        }],
        integrity_status: Some("integrity_checked".to_string()),
        signature_status: None,
        audit_events: vec!["plugin.resolve".to_string(), "plugin.activate".to_string()],
        extensions: JsonMap::new(),
    };

    let encoded = serde_json::to_vec(&response).expect("install response serialize");
    let decoded: PluginInstallResponse =
        serde_json::from_slice(&encoded).expect("install response deserialize");
    assert_eq!(decoded, response);
}

#[test]
fn plugin_verify_response_round_trip_preserves_fields() {
    let response = PluginVerifyResponse {
        decision: PluginDecision::Allow,
        source: Some("bundle".to_string()),
        resolved_runtime_artifacts: vec![sample_resolved_runtime_artifact()],
        integrity_result: PluginVerificationResult::Pass,
        signature_result: PluginVerificationResult::NotApplicable,
        capability_result: PluginVerificationResult::Pass,
        sandbox_result: PluginVerificationResult::Warn,
        failure_class: None,
        bundle_id: Some("bundle.demo".to_string()),
        bundle_version: Some("0.1.0".to_string()),
        integrity_status: Some("integrity_checked".to_string()),
        signature_status: None,
        bundle_hash: Some("sha256:deadbeef".to_string()),
        manifest_paths: vec!["plugin/reml.toml".to_string()],
        audit_events: vec!["plugin.verify_integrity".to_string()],
        extensions: JsonMap::new(),
    };

    let encoded = serde_json::to_string(&response).expect("verify response serialize");
    let decoded: PluginVerifyResponse =
        serde_json::from_str(&encoded).expect("verify response deserialize");
    assert_eq!(decoded, response);
}

#[test]
fn plugin_dry_run_response_round_trip_preserves_fields() {
    let response = PluginDryRunResponse {
        decision: PluginDecision::Deny,
        source: Some("bundle".to_string()),
        resolved_runtime_artifacts: vec![sample_resolved_runtime_artifact()],
        would_install: false,
        blocking_reasons: vec!["policy_violation".to_string()],
        warnings: vec!["signature_warn".to_string()],
        failure_class: Some("policy_violation".to_string()),
        action: Some(PluginActionKind::DryRun),
        stage: Some(PluginStage::Staging),
        checks: vec![PluginDryRunCheck {
            name: "signature".to_string(),
            passed: true,
            message: Some("ok".to_string()),
        }],
        planned_plugins: vec!["plugin.demo".to_string()],
        audit_events: vec!["plugin.evaluate_sandbox".to_string()],
        extensions: JsonMap::new(),
    };

    let encoded = serde_json::to_vec(&response).expect("dry-run response serialize");
    let decoded: PluginDryRunResponse =
        serde_json::from_slice(&encoded).expect("dry-run response deserialize");
    assert_eq!(decoded, response);
}

#[test]
fn plugin_dry_run_wire_rejects_retired_stage_field_name() {
    let mut value = serde_json::to_value(PluginDryRunResponse {
        decision: PluginDecision::Deny,
        source: None,
        resolved_runtime_artifacts: Vec::new(),
        would_install: false,
        blocking_reasons: Vec::new(),
        warnings: Vec::new(),
        failure_class: None,
        action: None,
        stage: Some(PluginStage::Staging),
        checks: Vec::new(),
        planned_plugins: Vec::new(),
        audit_events: Vec::new(),
        extensions: JsonMap::new(),
    })
    .unwrap();
    let object = value.as_object_mut().unwrap();
    let stage = object.remove("deployment_stage").unwrap();
    object.insert("stage".into(), stage);
    assert!(serde_json::from_value::<PluginDryRunResponse>(value).is_err());
}

#[test]
fn plugin_responses_accept_all_failure_class_variants() {
    let cases = [
        "policy_violation",
        "integrity_failure",
        "compatibility_failure",
        "runtime_failure",
    ];
    for failure_class in cases {
        let install = PluginInstallResponse {
            decision: PluginDecision::Deny,
            source: None,
            resolved_artifacts: Vec::new(),
            resolved_runtime_artifacts: Vec::new(),
            audit_event_id: "audit.install.failure".to_string(),
            failure_class: Some(failure_class.to_string()),
            bundle_id: None,
            bundle_version: None,
            installed_plugins: Vec::new(),
            integrity_status: None,
            signature_status: None,
            audit_events: vec!["plugin.resolve".to_string()],
            extensions: JsonMap::new(),
        };
        let install_decoded: PluginInstallResponse =
            serde_json::from_value(serde_json::to_value(&install).expect("install encode"))
                .expect("install decode");
        assert_eq!(
            install_decoded.failure_class.as_deref(),
            Some(failure_class)
        );

        let verify = PluginVerifyResponse {
            decision: PluginDecision::Deny,
            source: None,
            resolved_runtime_artifacts: Vec::new(),
            integrity_result: PluginVerificationResult::Fail,
            signature_result: PluginVerificationResult::NotApplicable,
            capability_result: PluginVerificationResult::Fail,
            sandbox_result: PluginVerificationResult::Fail,
            failure_class: Some(failure_class.to_string()),
            bundle_id: None,
            bundle_version: None,
            integrity_status: None,
            signature_status: None,
            bundle_hash: None,
            manifest_paths: Vec::new(),
            audit_events: vec!["plugin.verify_integrity".to_string()],
            extensions: JsonMap::new(),
        };
        let verify_decoded: PluginVerifyResponse =
            serde_json::from_value(serde_json::to_value(&verify).expect("verify encode"))
                .expect("verify decode");
        assert_eq!(verify_decoded.failure_class.as_deref(), Some(failure_class));

        let dry_run = PluginDryRunResponse {
            decision: PluginDecision::Deny,
            source: None,
            resolved_runtime_artifacts: Vec::new(),
            would_install: false,
            blocking_reasons: vec![failure_class.to_string()],
            warnings: Vec::new(),
            failure_class: Some(failure_class.to_string()),
            action: Some(PluginActionKind::DryRun),
            stage: Some(PluginStage::Prod),
            checks: Vec::new(),
            planned_plugins: Vec::new(),
            audit_events: vec!["plugin.evaluate_capability".to_string()],
            extensions: JsonMap::new(),
        };
        let dry_run_decoded: PluginDryRunResponse =
            serde_json::from_value(serde_json::to_value(&dry_run).expect("dry-run encode"))
                .expect("dry-run decode");
        assert_eq!(
            dry_run_decoded.failure_class.as_deref(),
            Some(failure_class)
        );
    }
}

#[test]
fn plugin_failure_category_variants_are_exhaustive_and_serializable() {
    let cases = [
        (PluginFailureClass::PolicyViolation, "policy_violation"),
        (PluginFailureClass::IntegrityFailure, "integrity_failure"),
        (
            PluginFailureClass::CompatibilityFailure,
            "compatibility_failure",
        ),
        (PluginFailureClass::RuntimeFailure, "runtime_failure"),
    ];

    for (category, expected) in cases {
        assert_eq!(category.as_str(), expected);

        let encoded = serde_json::to_string(&category).expect("category serialize");
        assert_eq!(encoded, format!("\"{expected}\""));

        let decoded: PluginFailureClass =
            serde_json::from_str(&encoded).expect("category deserialize");
        assert_eq!(decoded, category);
    }
}

#[test]
fn plugin_dry_run_contract_has_no_side_effects_on_runtime_state() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let manager = setup_manager();

    let dry_run_request = PluginActionRequest {
        action: PluginActionKind::DryRun,
        request_id: "req-dry-run-contract".to_string(),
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
        extensions: JsonMap::new(),
    };

    let dry_run = manager
        .execute_dry_run_action(&dry_run_request)
        .expect("dry-run should succeed");
    assert!(dry_run.would_install);
    assert_eq!(manager.state_of("plugin.contract"), None);

    let registry = CapabilityRegistry::registry();
    let err = registry
        .describe("plugin.contract.audit")
        .expect_err("dry-run should not register capabilities");
    assert!(matches!(err, CapabilityError::NotRegistered { .. }));

    let install_request = PluginActionRequest {
        action: PluginActionKind::Install,
        request_id: "req-install-contract".to_string(),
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
        extensions: JsonMap::new(),
    };
    let install = manager
        .execute_install_action(&install_request)
        .expect("install should still succeed after dry-run");
    assert_eq!(install.decision, PluginDecision::Allow);
    assert_eq!(
        manager.state_of("plugin.contract"),
        Some(PluginRuntimeState::Loaded)
    );
}

#[test]
fn plugin_action_contract_rejects_prod_permissive_for_all_actions() {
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
        let request = PluginActionRequest {
            action,
            request_id: format!("req-prod-permissive-{action:?}"),
            stage: PluginStage::Prod,
            plugin_ref: bundle_path.to_string_lossy().to_string(),
            policy_profile: PluginVerificationPolicyContract::Permissive,
            artifact_digest: None,
            caller_context: JsonMap::new(),
            bundle_ref: Some(bundle_path.to_string_lossy().to_string()),
            requested_stage: Some(PluginStage::Prod),
            policy: Some(PluginVerificationPolicyContract::Permissive),
            dev_mode: false,
            offline_mode: true,
            legacy_module_path: false,
            extensions: permissive_audit_extensions(),
        };

        let result = match action {
            PluginActionKind::Install => manager.execute_install_action(&request).map(|_| ()),
            PluginActionKind::Verify => manager.execute_verify_action(&request).map(|_| ()),
            PluginActionKind::DryRun => manager.execute_dry_run_action(&request).map(|_| ()),
        };
        let error = result.expect_err("prod + permissive は fail-closed 拒否されるべき");
        assert!(
            error.to_string().contains("prod + permissive"),
            "action={action:?} の拒否理由が不足: {error}"
        );
    }
}

#[test]
fn plugin_action_contract_rejects_bundle_without_integrity_envelope_in_strict_mode() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let manager = setup_manager();

    let request = PluginActionRequest {
        action: PluginActionKind::Verify,
        request_id: "req-dev-bundle-strict".to_string(),
        stage: PluginStage::Dev,
        plugin_ref: bundle_path.to_string_lossy().to_string(),
        policy_profile: PluginVerificationPolicyContract::Strict,
        artifact_digest: None,
        caller_context: JsonMap::new(),
        bundle_ref: Some(bundle_path.to_string_lossy().to_string()),
        requested_stage: Some(PluginStage::Dev),
        policy: Some(PluginVerificationPolicyContract::Strict),
        dev_mode: true,
        offline_mode: false,
        legacy_module_path: false,
        extensions: JsonMap::new(),
    };

    let error = manager
        .execute_verify_action(&request)
        .expect_err("strict では integrity envelope なし bundle を拒否するべき");
    assert!(
        error.to_string().contains("integrity envelope"),
        "bundle 拒否は integrity エラーであるべき: {error}"
    );
}

#[test]
fn plugin_action_contract_rejects_permissive_without_required_audit_fields() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest_with_effects(dir.path(), &["unsafe"]);
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let manager = setup_manager();
    let mut extensions = JsonMap::new();
    extensions.insert(
        "approval_token".to_string(),
        Value::String("token-contract".to_string()),
    );

    let request = PluginActionRequest {
        action: PluginActionKind::Verify,
        request_id: "req-permissive-missing-audit".to_string(),
        stage: PluginStage::Dev,
        plugin_ref: bundle_path.to_string_lossy().to_string(),
        policy_profile: PluginVerificationPolicyContract::Permissive,
        artifact_digest: None,
        caller_context: JsonMap::new(),
        bundle_ref: Some(bundle_path.to_string_lossy().to_string()),
        requested_stage: Some(PluginStage::Dev),
        policy: Some(PluginVerificationPolicyContract::Permissive),
        dev_mode: true,
        offline_mode: true,
        legacy_module_path: false,
        extensions,
    };

    let error = manager
        .execute_verify_action(&request)
        .expect_err("permissive 監査8項目欠落は拒否されるべき");
    assert!(
        error.to_string().contains("permissive 監査必須項目が不足"),
        "監査8項目欠落の拒否理由が不足: {error}"
    );
}

#[test]
fn plugin_action_contract_allows_registry_route_input_and_records_resolve_source() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let manager = setup_manager();
    let request = PluginActionRequest {
        action: PluginActionKind::Verify,
        request_id: "req-registry-route".to_string(),
        stage: PluginStage::Dev,
        plugin_ref: "reml:pkg/plugin.contract@0.1.0".to_string(),
        policy_profile: PluginVerificationPolicyContract::Strict,
        artifact_digest: None,
        caller_context: JsonMap::new(),
        bundle_ref: None,
        requested_stage: Some(PluginStage::Dev),
        policy: Some(PluginVerificationPolicyContract::Strict),
        dev_mode: false,
        offline_mode: false,
        legacy_module_path: false,
        extensions: JsonMap::new(),
    };
    let error = manager
        .execute_verify_action(&request)
        .expect_err("missing registry artifact should fail at runtime layer");
    assert!(
        error.to_string().contains("読み込みに失敗"),
        "registry route should be accepted and resolved by runtime: {error}"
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
        .expect("plugin.resolve should be recorded");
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
fn plugin_action_contract_allows_bundle_route_in_dev_mode() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let manager = setup_manager();
    let request = PluginActionRequest {
        action: PluginActionKind::Verify,
        request_id: "req-dev-bundle-route".to_string(),
        stage: PluginStage::Dev,
        plugin_ref: bundle_path.to_string_lossy().to_string(),
        policy_profile: PluginVerificationPolicyContract::Strict,
        artifact_digest: None,
        caller_context: JsonMap::new(),
        bundle_ref: Some(bundle_path.to_string_lossy().to_string()),
        requested_stage: Some(PluginStage::Dev),
        policy: Some(PluginVerificationPolicyContract::Strict),
        dev_mode: true,
        offline_mode: false,
        legacy_module_path: false,
        extensions: JsonMap::new(),
    };
    let response = manager
        .execute_verify_action(&request)
        .expect("dev mode bundle route should be allowed");
    assert_eq!(response.decision, PluginDecision::Allow);
    assert_eq!(response.source.as_deref(), Some("bundle"));
}

#[test]
fn plugin_action_contract_rejects_prod_bundle_route_with_fail_closed() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    RuntimeBridgeRegistry::global().clear();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let manager = setup_manager();
    let request = PluginActionRequest {
        action: PluginActionKind::Verify,
        request_id: "req-prod-bundle-route".to_string(),
        stage: PluginStage::Prod,
        plugin_ref: bundle_path.to_string_lossy().to_string(),
        policy_profile: PluginVerificationPolicyContract::Strict,
        artifact_digest: None,
        caller_context: JsonMap::new(),
        bundle_ref: Some(bundle_path.to_string_lossy().to_string()),
        requested_stage: Some(PluginStage::Prod),
        policy: Some(PluginVerificationPolicyContract::Strict),
        dev_mode: false,
        offline_mode: true,
        legacy_module_path: false,
        extensions: JsonMap::new(),
    };
    let error = manager
        .execute_verify_action(&request)
        .expect_err("prod bundle route should fail-closed");
    assert!(
        error
            .to_string()
            .contains("bundle 直導線は prod で fail-closed"),
        "prod bundle route rejection reason is required: {error}"
    );

    let events = take_plugin_audit_events();
    assert!(
        events.iter().any(|event| {
            event
                .envelope
                .metadata
                .get("event.kind")
                .and_then(Value::as_str)
                == Some("plugin.install.bundle_rejected")
        }),
        "prod bundle route rejection should emit bundle_rejected audit event"
    );
}
