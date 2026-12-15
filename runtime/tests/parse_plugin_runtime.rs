//! Runtime conformance tests for `parse_plugin`.
//!
//! The parser, plugin action contracts, and plugin execution bridge
//! are implemented in their respective modules. These tests cover the integration
//! boundary; source path changes and further separation are deferred.
//! Wave A Patch K-2 limits these tests to evidence for manifest, parser,
//! and runtime plugin audit behavior.

use reml_runtime::{
    capability::{registry::reset_for_tests, CapabilityRegistry, PluginCapabilityClass},
    config::manifest::{
        CapabilityId, Manifest, PackageName, ProjectKind, ProjectSection, RunCapabilityEntry,
        RunSection, RunTargetSection, SemanticVersion,
    },
    parse::{
        plugin_error_diagnostic_code, register_bundle, register_plugin, with_capabilities,
        PluginCapabilityRequirement,
    },
    runtime::plugin::{
        missing_plugin_register_capability_metadata, take_plugin_audit_events,
        PluginBundleManifest, VerificationPolicy,
        PLUGIN_REGISTER_CAPABILITY_REQUIRED_METADATA_KEYS,
    },
    stage::{StageId, StageRequirement},
};

fn sample_manifest() -> Manifest {
    let mut manifest = Manifest::default();
    manifest.project = ProjectSection {
        name: PackageName("plugin.demo".to_string()),
        version: SemanticVersion("1.2.3".to_string()),
        kind: ProjectKind::Plugin,
        ..ProjectSection::default()
    };
    manifest = manifest.with_manifest_path("tmp/plugin.demo/reml.toml");
    manifest.run = RunSection {
        target: RunTargetSection {
            capabilities: vec![RunCapabilityEntry {
                id: CapabilityId("plugin.demo.audit".to_string()),
                stage: Some("beta".to_string()),
                declared_effects: vec!["audit".to_string()],
                source_span: None,
                provider: None,
            }],
        },
    };
    manifest
}

#[test]
fn parse_plugin_phase_b_register_plugin_and_with_capabilities_pass() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    let _ = take_plugin_audit_events();

    let manifest = sample_manifest();
    let registration = register_plugin(&manifest).expect("plugin registration should succeed");
    assert_eq!(registration.plugin_id, "plugin.demo");

    let required = vec![PluginCapabilityRequirement::new(
        "plugin.demo.audit",
        StageRequirement::AtLeast(StageId::Beta),
        vec!["audit".to_string()],
    )];
    let parser = "dummy-parser".to_string();
    let returned = with_capabilities(&required, parser.clone())
        .expect("with_capabilities should pass when StageRequirement matches");
    assert_eq!(returned, parser);
}

#[test]
fn parse_plugin_phase_b_with_capabilities_is_fail_closed() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    let _ = take_plugin_audit_events();

    register_plugin(&sample_manifest()).expect("plugin registration should succeed");
    let required = vec![PluginCapabilityRequirement::new(
        "plugin.demo.audit",
        StageRequirement::Exact(StageId::Stable),
        vec!["audit".to_string()],
    )];
    let error = with_capabilities(&required, ()).expect_err("stage mismatch should fail closed");
    assert_eq!(
        plugin_error_diagnostic_code(&error),
        "runtime.plugin.failure.policy_violation"
    );
}

#[test]
fn parse_plugin_phase_b_bundle_emits_minimum_audit_events() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    let _ = take_plugin_audit_events();

    let bundle = PluginBundleManifest {
        bundle_id: "bundle.demo".to_string(),
        bundle_version: "0.1.0".to_string(),
        plugins: vec![sample_manifest()],
        plugin_capability_classes: vec![PluginCapabilityClass::Safe],
        signature: None,
        bundle_hash: Some("sha256:demo".to_string()),
        modules: Vec::new(),
        manifest_paths: Vec::new(),
    };
    register_bundle(bundle, VerificationPolicy::Permissive)
        .expect("permissive bundle registration should succeed");

    let events = take_plugin_audit_events();
    assert!(
        events
            .iter()
            .any(|event| event.event_kind() == Some("plugin.verify_integrity")),
        "plugin.verify_integrity を最小監査イベントとして記録すること"
    );
    assert!(
        events
            .iter()
            .any(|event| event.event_kind() == Some("plugin.install")),
        "plugin.install を最小監査イベントとして記録すること"
    );
    let register_event = events
        .iter()
        .find(|event| event.event_kind() == Some("plugin.register_capability"))
        .expect("plugin.register_capability を最小監査イベントとして記録すること");
    let missing = missing_plugin_register_capability_metadata(&register_event.envelope.metadata);
    assert!(
        missing.is_empty(),
        "plugin.register_capability metadata に必須 key が不足している: {missing:?}"
    );
    assert_eq!(
        PLUGIN_REGISTER_CAPABILITY_REQUIRED_METADATA_KEYS.len(),
        6,
        "必須 metadata key の最小契約を固定する"
    );
}

#[test]
fn parse_plugin_bundle_keeps_existing_registry_on_late_conflict() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    let _ = take_plugin_audit_events();
    let registry = CapabilityRegistry::registry();
    let installed = sample_manifest();
    register_plugin(&installed).unwrap();
    let existing = registry.describe("plugin.demo.audit").unwrap();

    let mut first = sample_manifest();
    first.project.name = PackageName("plugin.first".into());
    first.run.target.capabilities[0].id = CapabilityId("plugin.first.audit".into());
    let mut second = installed;
    second.project.name = PackageName("plugin.second".into());
    let bundle = PluginBundleManifest {
        bundle_id: "bundle.atomic-registration".into(),
        bundle_version: "0.1.0".into(),
        plugins: vec![first, second],
        plugin_capability_classes: vec![PluginCapabilityClass::Safe; 2],
        signature: None,
        bundle_hash: None,
        modules: Vec::new(),
        manifest_paths: Vec::new(),
    };
    assert!(register_bundle(bundle, VerificationPolicy::Permissive).is_err());
    assert!(
        registry.describe("plugin.first.audit").is_err(),
        "後続の衝突で失敗したバンドルの権限が公開されている"
    );
    assert_eq!(registry.describe("plugin.demo.audit").unwrap(), existing);
    let rollback = take_plugin_audit_events()
        .into_iter()
        .find(|event| event.event_kind() == Some("plugin.registration.rollback"))
        .unwrap();
    assert_eq!(rollback.envelope.metadata["plugin.id"], "plugin.second");
    assert_eq!(
        rollback.envelope.metadata["plugin.registration.operation"],
        "publish"
    );
    assert_eq!(
        rollback.envelope.metadata["plugin.registration.applied"],
        false
    );
}

#[test]
fn bundle_capabilities_are_invisible_during_load_and_published_together() {
    use reml_runtime::runtime::{
        plugin::{PluginError, PluginLoader},
        plugin_bridge::{
            PluginExecutionBridge, PluginInstance, PluginInvokeRequest, PluginInvokeResponse,
            PluginLoadRequest,
        },
        plugin_manager::PluginRuntimeManager,
    };
    use serde_json::json;
    use std::{
        fs,
        sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        },
    };
    use tempfile::tempdir;

    struct Observer {
        fail_second: bool,
        unloaded: Arc<AtomicUsize>,
    }
    impl PluginExecutionBridge for Observer {
        fn load(&self, request: PluginLoadRequest<'_>) -> Result<PluginInstance, PluginError> {
            assert!(CapabilityRegistry::registry()
                .describe("plugin.alpha.register")
                .is_err());
            assert!(CapabilityRegistry::registry()
                .describe("plugin.beta.register")
                .is_err());
            let plugin_id = request.manifest.project.name.0.clone();
            if self.fail_second && plugin_id == "plugin.beta" {
                return Err(PluginError::Bridge {
                    message: "beta load failed".into(),
                });
            }
            Ok(PluginInstance { plugin_id })
        }

        fn invoke(
            &self,
            _: &PluginInstance,
            _: PluginInvokeRequest,
        ) -> Result<PluginInvokeResponse, PluginError> {
            unreachable!("登録時の読み込みだけを対照する")
        }

        fn unload(&self, _: PluginInstance) -> Result<(), PluginError> {
            self.unloaded.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
    }

    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    let dir = tempdir().unwrap();
    let mut plugins = Vec::new();
    for (id, file) in [("plugin.alpha", "alpha.toml"), ("plugin.beta", "beta.toml")] {
        fs::write(
            dir.path().join(file),
            format!(
                r#"
[project]
name = "{id}"
version = "0.1.0"
kind = "plugin"

[run.target]
capabilities = [{{id = "{id}.register", stage = "beta", declared_effects = ["audit"]}}]
"#
            ),
        )
        .unwrap();
        plugins.push(json!({"manifest_path":file}));
    }
    let bundle = dir.path().join("bundle.json");
    fs::write(
        &bundle,
        serde_json::to_vec(&json!({
            "bundle_id":"bundle.observed", "bundle_version":"0.1.0", "plugins":plugins,
        }))
        .unwrap(),
    )
    .unwrap();
    let loader = PluginLoader::new();
    let hash = loader
        .load_bundle_manifest(&bundle)
        .unwrap()
        .bundle_hash
        .unwrap();
    let mut declaration: serde_json::Value =
        serde_json::from_slice(&fs::read(&bundle).unwrap()).unwrap();
    declaration["signature"] = json!({"algorithm":"digest-only-v1", "bundle_hash":hash});
    fs::write(&bundle, serde_json::to_vec(&declaration).unwrap()).unwrap();
    let unloaded = Arc::new(AtomicUsize::new(0));
    let manager = |fail_second| {
        PluginRuntimeManager::new(
            PluginLoader::new(),
            Box::new(Observer {
                fail_second,
                unloaded: unloaded.clone(),
            }),
        )
    };
    let error = manager(true)
        .load_bundle_and_attach(&bundle, VerificationPolicy::Strict)
        .unwrap_err();
    assert!(error.to_string().contains("beta load failed"), "{error}");
    assert_eq!(unloaded.load(Ordering::Relaxed), 1);
    assert!(CapabilityRegistry::registry()
        .describe("plugin.alpha.register")
        .is_err());
    let result = manager(false)
        .load_bundle_and_attach(&bundle, VerificationPolicy::Strict)
        .unwrap();
    assert_eq!(result.plugins.len(), 2);
    for id in ["plugin.alpha.register", "plugin.beta.register"] {
        assert!(CapabilityRegistry::registry().describe(id).is_ok());
    }
}

#[cfg(feature = "wasm_plugin_host")]
mod register_enabled {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use reml_runtime::{
        parse::plugin::{
            lookup_plugin_definition, register_bundle_with_approval, registered_literal_parser,
            PluginDefinitionKind, PluginRegistrationApproval, PluginRegistrationGrant,
            PluginRegistrationScope,
        },
        runtime::plugin::{
            plugin_signature_payload_v1, PluginLoader, PluginTrustStore, PluginTrustedKey,
        },
    };
    use serde_json::{json, Value};
    use std::{
        fs,
        path::{Path, PathBuf},
    };
    use tempfile::tempdir;

    fn fixture(
        root: &Path,
        contents: [Vec<Value>; 2],
        external_import: Option<&str>,
    ) -> (PathBuf, PluginLoader, PluginRegistrationApproval) {
        fs::write(
            root.join("reml.toml"),
            "[project]\nname = \"app.registration\"\n",
        )
        .unwrap();
        let mut entries = Vec::new();
        let mut grants = Vec::new();
        let plugins = ["plugin.alpha", "plugin.beta"];
        for (index, (plugin, operations)) in plugins.iter().zip(contents).enumerate() {
            let dir = root.join(plugin);
            fs::create_dir_all(&dir).unwrap();
            let cap = format!("{plugin}.register");
            fs::write(
                dir.join("reml.toml"),
                format!(
                    r#"
[project]
name = "{plugin}"
version = "0.1.0"
kind = "plugin"

[run.target]
capabilities = [{{ id = "{cap}", stage = "beta", declared_effects = ["audit"] }}]

[plugin]
entrypoints = ["plugin.register"]
abi_version = "reml.bytes.v1"
"#
                ),
            )
            .unwrap();
            let payload = serde_json::to_vec(&operations).unwrap();
            let data: String = payload.iter().map(|byte| format!("\\{byte:02x}")).collect();
            let import = external_import
                .filter(|_| index == 1)
                .map(|name| format!(r#"(import "reml.host" "{name}" (func $external))"#))
                .unwrap_or_default();
            let module = format!(
                r#"
(module
  {import}
  (memory (export "memory") 1)
  (data (i32.const 4096) "{data}")
  (func (export "reml_plugin_abi_version") (result i32) i32.const 1)
  (func (export "plugin.register") (param $ptr i32) (param i32) (result i32)
    local.get $ptr
    i32.const 4096
    i32.const {length}
    memory.copy
    i32.const {length}))
"#,
                length = payload.len()
            );
            fs::write(dir.join("plugin.wasm"), wat::parse_str(module).unwrap()).unwrap();
            entries.push(json!({
                "manifest_path": format!("{plugin}/reml.toml"),
                "runtime_artifacts": [{
                    "kind": "wasm", "target": "native", "path_or_uri": format!("{plugin}/plugin.wasm"),
                    "capability_profile": "safe"
                }]
            }));
            grants.push(PluginRegistrationGrant {
                plugin_id: (*plugin).into(),
                version: "0.1.0".into(),
                reviewed: true,
                required_capability: cap,
                required_stage: StageRequirement::AtLeast(StageId::Beta),
                scopes: operations
                    .into_iter()
                    .map(|operation| PluginRegistrationScope {
                        operation: operation["operation"].as_str().unwrap().into(),
                        name: operation["name"].as_str().unwrap().into(),
                    })
                    .collect(),
            });
        }
        let path = root.join("bundle.json");
        let mut bundle =
            json!({"bundle_id":"bundle.registration", "bundle_version":"0.1.0", "plugins":entries});
        fs::write(&path, serde_json::to_vec(&bundle).unwrap()).unwrap();
        let loaded = PluginLoader::new().load_bundle_manifest(&path).unwrap();
        let hash = loaded.bundle_hash.as_deref().unwrap();
        let signing_key = SigningKey::from_bytes(&[19; 32]);
        let signature = signing_key.sign(&plugin_signature_payload_v1(
            &loaded.bundle_id,
            &loaded.bundle_version,
            hash,
        ));
        let hex = |bytes: &[u8]| {
            bytes
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        };
        bundle["signature"] = json!({
            "algorithm":"ed25519", "version":"reml.plugin.signature/1",
            "key_id":"registration-fixture", "bundle_hash":hash, "signature":hex(&signature.to_bytes()),
        });
        fs::write(&path, serde_json::to_vec(&bundle).unwrap()).unwrap();
        let loader = loader_for_fixture();
        (
            path,
            loader,
            PluginRegistrationApproval {
                project_root: root.to_path_buf(),
                grants,
            },
        )
    }

    fn loader_for_fixture() -> PluginLoader {
        let key = SigningKey::from_bytes(&[19; 32]);
        let public_key = key
            .verifying_key()
            .as_bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        PluginLoader::new()
            .with_trust_store(PluginTrustStore {
                schema_version: "reml.plugin.trust-store/1".into(),
                keys: vec![PluginTrustedKey {
                    key_id: "registration-fixture".into(),
                    public_key,
                    plugin_ids: vec!["plugin.alpha".into(), "plugin.beta".into()],
                    expires_at: None,
                    revoked_at: None,
                }],
            })
            .unwrap()
    }

    fn parser(name: &str) -> Value {
        json!({"operation":"parser", "name":name, "definition":{"literal":"word"}})
    }

    #[test]
    fn opt_in_checks_project_version_stage_and_scope_then_publishes_the_bundle() {
        let _guard = reml_runtime::test_support::lock();
        reset_for_tests();
        let _ = take_plugin_audit_events();
        let dir = tempdir().unwrap();
        let project = dir.path();
        let (bundle, loader, approval) = fixture(
            project,
            [
                vec![
                    parser("dsl.word"),
                    json!({"operation":"capability","name":"plugin.alpha.register"}),
                ],
                vec![
                    json!({"operation":"schema","name":"dsl.word","definition":{"type":"string"}}),
                    json!({"operation":"diagnostic","name":"dsl.word.missing","definition":{"message":"word を指定してください"}}),
                ],
            ],
            None,
        );
        let static_bundle = loader.load_bundle_manifest(&bundle).unwrap();
        loader
            .register_bundle(static_bundle, VerificationPolicy::Strict)
            .unwrap();
        assert!(
            lookup_plugin_definition(project, PluginDefinitionKind::Parser, "dsl.word").is_none()
        );
        reset_for_tests();
        let loader = loader_for_fixture();
        let other = tempdir().unwrap();
        fs::write(
            other.path().join("reml.toml"),
            "[project]\nname = \"app.other\"\n",
        )
        .unwrap();
        assert!(
            register_bundle_with_approval(&bundle, other.path(), &loader, &approval)
                .unwrap_err()
                .to_string()
                .contains("project_mismatch")
        );
        let mut denied = approval.clone();
        denied.grants[1].reviewed = false;
        assert!(
            register_bundle_with_approval(&bundle, project, &loader, &denied)
                .unwrap_err()
                .to_string()
                .contains("approval_required")
        );
        denied = approval.clone();
        denied.grants[1].version = "0.2.0".into();
        assert!(
            register_bundle_with_approval(&bundle, project, &loader, &denied)
                .unwrap_err()
                .to_string()
                .contains("approval_required")
        );
        denied = approval.clone();
        denied.grants[1].required_stage = StageRequirement::Exact(StageId::Stable);
        assert!(
            register_bundle_with_approval(&bundle, project, &loader, &denied)
                .unwrap_err()
                .to_string()
                .contains("capability_or_stage_denied")
        );
        denied = approval.clone();
        denied.grants[1].scopes.clear();
        assert!(
            register_bundle_with_approval(&bundle, project, &loader, &denied)
                .unwrap_err()
                .to_string()
                .contains("scope_denied")
        );
        assert!(
            lookup_plugin_definition(project, PluginDefinitionKind::Parser, "dsl.word").is_none()
        );
        assert!(CapabilityRegistry::registry()
            .describe("plugin.alpha.register")
            .is_err());
        let registered =
            register_bundle_with_approval(&bundle, project, &loader, &approval).unwrap();
        assert_eq!(registered.plugins.len(), 2);
        let parser = registered_literal_parser(project, "dsl.word").unwrap();
        assert!(reml_runtime::parse::run_with_default(&parser, "word")
            .value
            .is_some());
        assert!(reml_runtime::parse::run_with_default(&parser, "other")
            .value
            .is_none());
        assert!(registered_literal_parser(other.path(), "dsl.word").is_none());
        assert_eq!(
            lookup_plugin_definition(project, PluginDefinitionKind::Parser, "dsl.word")
                .unwrap()
                .plugin_id,
            "plugin.alpha"
        );
        assert!(
            lookup_plugin_definition(project, PluginDefinitionKind::Schema, "dsl.word").is_some()
        );
        assert!(lookup_plugin_definition(
            project,
            PluginDefinitionKind::Diagnostic,
            "dsl.word.missing"
        )
        .is_some());
        assert!(CapabilityRegistry::registry()
            .describe("plugin.alpha.register")
            .is_ok());
        assert!(take_plugin_audit_events().into_iter().any(|event| {
            event.event_kind() == Some("plugin.install")
                && event.envelope.metadata.get("plugin.api_mode")
                    == Some(&json!("register_enabled"))
        }));
    }

    #[test]
    fn callback_conflicts_and_host_effects_leave_no_partial_registrations() {
        let _guard = reml_runtime::test_support::lock();
        for (import, expected) in [
            (None, "parser:dsl.word"),
            (Some("filesystem_write"), "callback"),
            (Some("network_request"), "callback"),
        ] {
            reset_for_tests();
            let _ = take_plugin_audit_events();
            register_plugin(&sample_manifest()).unwrap();
            let existing = CapabilityRegistry::registry()
                .describe("plugin.demo.audit")
                .unwrap();
            let project = tempdir().unwrap();
            let (bundle, loader, approval) = fixture(
                project.path(),
                [vec![parser("dsl.word")], vec![parser("dsl.word")]],
                import,
            );
            let error = register_bundle_with_approval(&bundle, project.path(), &loader, &approval)
                .unwrap_err();
            assert!(error.to_string().contains(expected), "{error}");
            assert!(lookup_plugin_definition(
                project.path(),
                PluginDefinitionKind::Parser,
                "dsl.word"
            )
            .is_none());
            assert!(CapabilityRegistry::registry()
                .describe("plugin.alpha.register")
                .is_err());
            assert_eq!(
                CapabilityRegistry::registry()
                    .describe("plugin.demo.audit")
                    .unwrap(),
                existing
            );
            let rollback = take_plugin_audit_events()
                .into_iter()
                .find(|event| event.event_kind() == Some("plugin.registration.rollback"))
                .unwrap();
            assert_eq!(rollback.envelope.metadata["plugin.id"], "plugin.beta");
            assert_eq!(
                rollback.envelope.metadata["plugin.registration.applied"],
                false
            );
        }
    }
}
