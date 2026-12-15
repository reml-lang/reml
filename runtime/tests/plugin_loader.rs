use ed25519_dalek::{Signer, SigningKey};
use reml_runtime::{
    capability::{
        registry::reset_for_tests, CapabilityProvider, CapabilityRegistry, PluginCapabilityClass,
    },
    config::manifest::{
        CapabilityId, Manifest, PackageName, ProjectKind, ProjectSection, RunCapabilityEntry,
        RunSection, RunTargetSection, SemanticVersion,
    },
    runtime::plugin::{
        plugin_signature_payload_v1, take_plugin_audit_events, IntegrityStatus,
        PluginBundleManifest, PluginLoader, PluginSignature, PluginTrustStore, PluginTrustedKey,
        SignatureAlgorithm, SignatureStatus, VerificationPolicy,
    },
};
use std::fs;
use std::path::PathBuf;
use tempfile::tempdir;

fn sample_manifest() -> Manifest {
    sample_manifest_with_effects(&["audit"])
}

fn sample_manifest_with_effects(effects: &[&str]) -> Manifest {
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
                declared_effects: effects.iter().map(|effect| (*effect).to_string()).collect(),
                source_span: None,
                provider: None,
            }],
        },
    };
    manifest
}

fn write_plugin_manifest(dir: &std::path::Path) -> PathBuf {
    let plugin_dir = dir.join("plugin");
    fs::create_dir_all(&plugin_dir).expect("plugin dir");
    let manifest_path = plugin_dir.join("reml.toml");
    let manifest = r#"
[project]
name = "plugin.demo"
version = "0.1.0"
kind = "plugin"

[run.target]
capabilities = [
  { id = "plugin.demo.audit", stage = "beta", declared_effects = ["audit"] }
]
"#;
    fs::write(&manifest_path, manifest).expect("write manifest");
    manifest_path
}

fn write_module(dir: &std::path::Path) -> PathBuf {
    let module_path = dir.join("plugin").join("plugin.wasm");
    fs::write(&module_path, b"wasm-demo").expect("write module");
    module_path
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn write_ed25519_bundle(
    dir: &std::path::Path,
    signing_key: &SigningKey,
    key_id: &str,
    expires_at: Option<&str>,
) -> (PathBuf, String) {
    write_plugin_manifest(dir);
    write_module(dir);
    let bundle_path = dir.join("bundle-ed25519.json");
    fs::write(
        &bundle_path,
        r#"{
  "bundle_id": "bundle.demo",
  "bundle_version": "0.1.0",
  "plugins": [{
    "manifest_path": "plugin/reml.toml",
    "runtime_artifacts": [{
      "kind": "wasm",
      "target": "native",
      "path_or_uri": "plugin/plugin.wasm"
    }]
  }]
}"#,
    )
    .expect("write unsigned bundle");
    let bundle_hash = PluginLoader::new()
        .load_bundle_manifest(&bundle_path)
        .expect("load unsigned bundle")
        .bundle_hash
        .expect("bundle hash");
    let signature = signing_key.sign(&plugin_signature_payload_v1(
        "bundle.demo",
        "0.1.0",
        &bundle_hash,
    ));
    let mut envelope = serde_json::json!({
        "version": "reml.plugin.signature/1",
        "algorithm": "ed25519",
        "key_id": key_id,
        "bundle_hash": bundle_hash,
        "signature": bytes_to_hex(&signature.to_bytes()),
    });
    if let Some(expires_at) = expires_at {
        envelope["expires_at"] = serde_json::Value::String(expires_at.to_string());
    }
    let mut bundle: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&bundle_path).expect("read unsigned bundle"))
            .expect("parse unsigned bundle");
    bundle["signature"] = envelope;
    fs::write(
        &bundle_path,
        serde_json::to_string_pretty(&bundle).expect("serialize signed bundle"),
    )
    .expect("write signed bundle");
    (bundle_path, bundle_hash)
}

fn trust_store(
    key_id: &str,
    signing_key: &SigningKey,
    expires_at: Option<&str>,
    revoked_at: Option<&str>,
) -> PluginTrustStore {
    PluginTrustStore {
        schema_version: "reml.plugin.trust-store/1".to_string(),
        keys: vec![PluginTrustedKey {
            key_id: key_id.to_string(),
            public_key: bytes_to_hex(signing_key.verifying_key().as_bytes()),
            plugin_ids: Vec::new(),
            expires_at: expires_at.map(str::to_string),
            revoked_at: revoked_at.map(str::to_string),
        }],
    }
}

#[test]
fn plugin_loader_registers_manifest_capabilities() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    let _ = take_plugin_audit_events();
    let loader = PluginLoader::new();
    let manifest = sample_manifest();
    let registration = loader
        .register_manifest(&manifest)
        .expect("plugin manifest registration should succeed");
    assert_eq!(registration.plugin_id, "plugin.demo");
    assert_eq!(registration.capabilities, vec!["plugin.demo.audit"]);

    let descriptor = CapabilityRegistry::registry()
        .describe("plugin.demo.audit")
        .expect("plugin capability should be registered");
    match &descriptor.metadata().provider {
        CapabilityProvider::Plugin { package, version } => {
            assert_eq!(package, "plugin.demo");
            assert_eq!(version.as_deref(), Some("1.2.3"));
        }
        other => panic!("unexpected provider: {other:?}"),
    }
    assert_eq!(
        descriptor.metadata().manifest_path.as_deref(),
        Some(PathBuf::from("tmp/plugin.demo/reml.toml").as_path())
    );
}

#[test]
fn plugin_bundle_requires_integrity_envelope_in_strict_mode() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    let _ = take_plugin_audit_events();
    let loader = PluginLoader::new();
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
    let err = loader
        .register_bundle(bundle, VerificationPolicy::Strict)
        .expect_err("strict policy should reject missing integrity envelope");
    assert!(matches!(
        err,
        reml_runtime::runtime::plugin::PluginLoadError::IntegrityMissing
    ));
    let events = take_plugin_audit_events();
    assert!(events.iter().any(|event| {
        event
            .envelope
            .metadata
            .get("event.kind")
            .and_then(|value| value.as_str())
            == Some("plugin.integrity.failure")
    }));
    assert!(!events.iter().any(|event| {
        event
            .envelope
            .metadata
            .get("event.kind")
            .and_then(|value| value.as_str())
            == Some("plugin.signature.failure")
    }));
}

#[test]
fn plugin_bundle_accepts_matching_integrity_envelope_in_strict_mode() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    let _ = take_plugin_audit_events();
    let loader = PluginLoader::new();
    let bundle = PluginBundleManifest {
        bundle_id: "bundle.demo".to_string(),
        bundle_version: "0.1.0".to_string(),
        plugins: vec![sample_manifest()],
        plugin_capability_classes: vec![PluginCapabilityClass::Safe],
        signature: Some(PluginSignature {
            algorithm: SignatureAlgorithm::DigestOnlyV1,
            envelope_version: None,
            key_id: None,
            signature_bytes: None,
            expires_at: None,
            certificate: None,
            issued_to: None,
            valid_until: None,
            bundle_hash: Some("sha256:demo".to_string()),
        }),
        bundle_hash: Some("sha256:demo".to_string()),
        modules: Vec::new(),
        manifest_paths: Vec::new(),
    };
    let registration = loader
        .register_bundle(bundle, VerificationPolicy::Strict)
        .expect("bundle integrity check and registration should succeed");
    assert_eq!(registration.bundle_id, "bundle.demo");
    assert_eq!(registration.plugins.len(), 1);
    assert_eq!(registration.integrity_status, IntegrityStatus::Checked);
    assert_eq!(registration.signature_status, None);

    let events = take_plugin_audit_events();
    assert!(
        events.len() >= 2,
        "bundle registration should record at least integrity/install audit events"
    );
    assert!(events.iter().any(|event| {
        event
            .envelope
            .metadata
            .get("event.kind")
            .and_then(|value| value.as_str())
            == Some("plugin.verify_integrity")
    }));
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
    assert_eq!(
        install
            .envelope
            .metadata
            .get("plugin.bundle_id")
            .and_then(|value| value.as_str()),
        Some("bundle.demo")
    );
}

#[test]
fn plugin_bundle_verifies_ed25519_envelope_with_trusted_key() {
    let _guard = reml_runtime::test_support::lock();
    let _ = take_plugin_audit_events();
    let dir = tempdir().expect("tempdir");
    let signing_key = SigningKey::from_bytes(&[7_u8; 32]);
    let (bundle_path, _) = write_ed25519_bundle(
        dir.path(),
        &signing_key,
        "publisher.example/2026",
        Some("2027-01-01T00:00:00Z"),
    );
    let loader = PluginLoader::new()
        .with_trust_store(trust_store(
            "publisher.example/2026",
            &signing_key,
            Some("2027-06-01T00:00:00Z"),
            None,
        ))
        .expect("valid trust store")
        .with_verification_time("2026-08-26T00:00:00Z")
        .expect("valid verification time");
    let verification = loader
        .verify_bundle_path(&bundle_path, VerificationPolicy::Strict)
        .expect("trusted signature should verify");
    assert_eq!(verification.integrity_status, IntegrityStatus::Checked);
    assert_eq!(
        verification.signature_status,
        Some(SignatureStatus::Verified)
    );
    let events = take_plugin_audit_events();
    assert!(events.iter().any(|event| {
        event
            .envelope
            .metadata
            .get("event.kind")
            .and_then(|value| value.as_str())
            == Some("plugin.verify_signature")
    }));
}

#[test]
fn plugin_bundle_rejects_ed25519_signature_from_wrong_key() {
    let _guard = reml_runtime::test_support::lock();
    let dir = tempdir().expect("tempdir");
    let signing_key = SigningKey::from_bytes(&[7_u8; 32]);
    let wrong_key = SigningKey::from_bytes(&[8_u8; 32]);
    let (bundle_path, _) =
        write_ed25519_bundle(dir.path(), &signing_key, "publisher.example/2026", None);
    let loader = PluginLoader::new()
        .with_trust_store(trust_store(
            "publisher.example/2026",
            &wrong_key,
            None,
            None,
        ))
        .expect("valid trust store");
    let error = loader
        .verify_bundle_path(bundle_path, VerificationPolicy::Strict)
        .expect_err("wrong key must fail");
    assert!(error.to_string().contains("plugin.signature.mismatch"));
}

#[test]
fn plugin_bundle_rejects_tampered_ed25519_signature_bytes() {
    let _guard = reml_runtime::test_support::lock();
    let dir = tempdir().expect("tempdir");
    let signing_key = SigningKey::from_bytes(&[7_u8; 32]);
    let (bundle_path, _) =
        write_ed25519_bundle(dir.path(), &signing_key, "publisher.example/2026", None);
    let mut bundle: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&bundle_path).expect("read signed bundle"))
            .expect("parse signed bundle");
    let signature = bundle["signature"]["signature"]
        .as_str()
        .expect("signature")
        .to_string();
    bundle["signature"]["signature"] = serde_json::Value::String(format!(
        "{}{}",
        if &signature[..1] == "0" { "1" } else { "0" },
        &signature[1..]
    ));
    fs::write(
        &bundle_path,
        serde_json::to_string_pretty(&bundle).expect("serialize tampered bundle"),
    )
    .expect("write tampered bundle");
    let loader = PluginLoader::new()
        .with_trust_store(trust_store(
            "publisher.example/2026",
            &signing_key,
            None,
            None,
        ))
        .expect("valid trust store");
    let error = loader
        .verify_bundle_path(bundle_path, VerificationPolicy::Strict)
        .expect_err("tampered signature must fail");
    assert!(error.to_string().contains("plugin.signature.mismatch"));
}

#[test]
fn plugin_bundle_rejects_revoked_trusted_key() {
    let _guard = reml_runtime::test_support::lock();
    let dir = tempdir().expect("tempdir");
    let signing_key = SigningKey::from_bytes(&[7_u8; 32]);
    let (bundle_path, _) =
        write_ed25519_bundle(dir.path(), &signing_key, "publisher.example/2026", None);
    let loader = PluginLoader::new()
        .with_trust_store(trust_store(
            "publisher.example/2026",
            &signing_key,
            None,
            Some("2026-08-25T00:00:00Z"),
        ))
        .expect("valid trust store")
        .with_verification_time("2026-08-26T00:00:00Z")
        .expect("valid verification time");
    let error = loader
        .verify_bundle_path(bundle_path, VerificationPolicy::Strict)
        .expect_err("revoked key must fail");
    assert!(error.to_string().contains("plugin.signature.key_revoked"));
}

#[test]
fn plugin_bundle_rejects_expired_envelope_and_key() {
    let _guard = reml_runtime::test_support::lock();
    let signing_key = SigningKey::from_bytes(&[7_u8; 32]);
    for (case, envelope_expiry, key_expiry, expected) in [
        (
            "envelope",
            Some("2026-08-25T00:00:00Z"),
            None,
            "plugin.signature.envelope_expired",
        ),
        (
            "key",
            None,
            Some("2026-08-25T00:00:00Z"),
            "plugin.signature.key_expired",
        ),
    ] {
        let dir = tempdir().expect("tempdir");
        let (bundle_path, _) = write_ed25519_bundle(
            dir.path(),
            &signing_key,
            "publisher.example/2026",
            envelope_expiry,
        );
        let loader = PluginLoader::new()
            .with_trust_store(trust_store(
                "publisher.example/2026",
                &signing_key,
                key_expiry,
                None,
            ))
            .expect("valid trust store")
            .with_verification_time("2026-08-26T00:00:00Z")
            .expect("valid verification time");
        let error = loader
            .verify_bundle_path(bundle_path, VerificationPolicy::Strict)
            .expect_err("expired signature state must fail");
        assert!(error.to_string().contains(expected), "case={case}: {error}");
    }
}

#[test]
fn plugin_bundle_rejects_unknown_signature_algorithm() {
    let _guard = reml_runtime::test_support::lock();
    let dir = tempdir().expect("tempdir");
    let signing_key = SigningKey::from_bytes(&[7_u8; 32]);
    let (bundle_path, _) =
        write_ed25519_bundle(dir.path(), &signing_key, "publisher.example/2026", None);
    let mut bundle: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&bundle_path).expect("read signed bundle"))
            .expect("parse signed bundle");
    bundle["signature"]["algorithm"] = serde_json::Value::String("rsa".to_string());
    fs::write(
        &bundle_path,
        serde_json::to_string_pretty(&bundle).expect("serialize bundle"),
    )
    .expect("write bundle");
    let error = PluginLoader::new()
        .verify_bundle_path(bundle_path, VerificationPolicy::Permissive)
        .expect_err("unknown algorithm must fail even in permissive mode");
    assert!(error
        .to_string()
        .contains("plugin.signature.algorithm_unknown"));
}

#[test]
fn plugin_loader_infers_capability_class_from_manifest_effects() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    let _ = take_plugin_audit_events();
    let loader = PluginLoader::new();
    let mut manifest = sample_manifest();
    manifest.run.target.capabilities[0]
        .declared_effects
        .push("unsafe".to_string());

    loader
        .register_manifest(&manifest)
        .expect("manifest registration should succeed");

    let handle = CapabilityRegistry::registry()
        .get("plugin.demo.audit")
        .expect("plugin capability should be registered");
    let plugin = handle
        .as_plugin()
        .expect("capability handle should be plugin");
    assert_eq!(
        plugin.metadata().capability_class,
        PluginCapabilityClass::Unsafe
    );
}

#[test]
fn plugin_loader_prefers_bundle_capability_profile_when_more_privileged() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    let _ = take_plugin_audit_events();
    let loader = PluginLoader::new();
    let bundle = PluginBundleManifest {
        bundle_id: "bundle.demo".to_string(),
        bundle_version: "0.1.0".to_string(),
        plugins: vec![sample_manifest()],
        plugin_capability_classes: vec![PluginCapabilityClass::Privileged],
        signature: None,
        bundle_hash: Some("sha256:demo".to_string()),
        modules: Vec::new(),
        manifest_paths: Vec::new(),
    };

    loader
        .register_bundle(bundle, VerificationPolicy::Permissive)
        .expect("bundle registration should succeed");

    let handle = CapabilityRegistry::registry()
        .get("plugin.demo.audit")
        .expect("plugin capability should be registered");
    let plugin = handle
        .as_plugin()
        .expect("capability handle should be plugin");
    assert_eq!(
        plugin.metadata().capability_class,
        PluginCapabilityClass::Privileged
    );
}

#[test]
fn plugin_loader_uses_bundle_capability_profile_when_less_privileged() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    let _ = take_plugin_audit_events();
    let loader = PluginLoader::new();
    let bundle = PluginBundleManifest {
        bundle_id: "bundle.demo".to_string(),
        bundle_version: "0.1.0".to_string(),
        plugins: vec![sample_manifest_with_effects(&["unsafe"])],
        plugin_capability_classes: vec![PluginCapabilityClass::Safe],
        signature: None,
        bundle_hash: Some("sha256:demo".to_string()),
        modules: Vec::new(),
        manifest_paths: Vec::new(),
    };

    loader
        .register_bundle(bundle, VerificationPolicy::Permissive)
        .expect("bundle registration should succeed");

    let handle = CapabilityRegistry::registry()
        .get("plugin.demo.audit")
        .expect("plugin capability should be registered");
    let plugin = handle
        .as_plugin()
        .expect("capability handle should be plugin");
    assert_eq!(
        plugin.metadata().capability_class,
        PluginCapabilityClass::Safe
    );
}

#[test]
fn plugin_loader_allows_missing_integrity_envelope_in_permissive_mode() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    let _ = take_plugin_audit_events();
    let loader = PluginLoader::new();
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

    let registration = loader
        .register_bundle(bundle, VerificationPolicy::Permissive)
        .expect("permissive policy should allow missing integrity envelope");
    assert_eq!(registration.bundle_id, "bundle.demo");
    assert_eq!(registration.integrity_status, IntegrityStatus::Skipped);
    assert_eq!(registration.signature_status, None);
}

#[test]
fn canonical_bundle_digest_is_independent_from_bundle_root() {
    let _guard = reml_runtime::test_support::lock();
    let left = tempdir().expect("left tempdir");
    let right = tempdir().expect("right tempdir");
    for root in [left.path(), right.path()] {
        write_plugin_manifest(root);
        write_module(root);
        fs::write(
            root.join("bundle.json"),
            r#"{
  "bundle_id": "bundle.demo",
  "bundle_version": "0.1.0",
  "plugins": [{
    "manifest_path": "plugin/reml.toml",
    "runtime_artifacts": [{
      "kind": "wasm",
      "target": "native",
      "path_or_uri": "plugin/plugin.wasm"
    }]
  }]
}"#,
        )
        .expect("write bundle");
    }

    let loader = PluginLoader::new();
    let left_hash = loader
        .load_bundle_manifest(left.path().join("bundle.json"))
        .expect("load left")
        .bundle_hash;
    let right_hash = loader
        .load_bundle_manifest(right.path().join("bundle.json"))
        .expect("load right")
        .bundle_hash;
    assert_eq!(left_hash, right_hash);
    assert_eq!(
        left_hash.as_deref(),
        Some("sha256:30f4d14fb072c964ce39b57ff38d3414f8df9eb9b2e8f560949758084cd637f5")
    );
}

#[test]
fn canonical_bundle_digest_preserves_manifest_byte_differences() {
    let _guard = reml_runtime::test_support::lock();
    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_body = r#"{
  "bundle_id": "bundle.demo",
  "bundle_version": "0.1.0",
  "plugins": [{
    "manifest_path": "plugin/reml.toml",
    "runtime_artifacts": [{
      "kind": "wasm",
      "target": "native",
      "path_or_uri": "plugin/plugin.wasm"
    }]
  }]
}"#;
    fs::write(dir.path().join("bundle.json"), bundle_body).expect("write bundle");
    let loader = PluginLoader::new();
    let before = loader
        .load_bundle_manifest(dir.path().join("bundle.json"))
        .expect("load before")
        .bundle_hash;
    let manifest_path = dir.path().join("plugin/reml.toml");
    let mut manifest = fs::read(&manifest_path).expect("read manifest");
    manifest.push(b'\n');
    fs::write(&manifest_path, manifest).expect("append newline");
    let after = loader
        .load_bundle_manifest(dir.path().join("bundle.json"))
        .expect("load after")
        .bundle_hash;
    assert_ne!(
        before, after,
        "manifest byte changes must change the digest"
    );
}

#[test]
fn canonical_bundle_digest_is_independent_from_entry_order() {
    let _guard = reml_runtime::test_support::lock();
    let dir = tempdir().expect("tempdir");
    for (folder, plugin_id) in [("a", "plugin.demo-a"), ("b", "plugin.demo-b")] {
        let plugin_dir = dir.path().join(folder);
        fs::create_dir_all(&plugin_dir).expect("plugin dir");
        fs::write(
            plugin_dir.join("reml.toml"),
            format!("[project]\nname = \"{plugin_id}\"\nversion = \"0.1.0\"\nkind = \"plugin\"\n"),
        )
        .expect("write manifest");
    }
    let bundle = |first: &str, second: &str| {
        format!(
            r#"{{
  "bundle_id": "bundle.demo",
  "bundle_version": "0.1.0",
  "plugins": [
    {{"manifest_path": "{first}/reml.toml", "runtime_artifacts": []}},
    {{"manifest_path": "{second}/reml.toml", "runtime_artifacts": []}}
  ]
}}"#
        )
    };
    fs::write(dir.path().join("ab.json"), bundle("a", "b")).expect("write ab bundle");
    fs::write(dir.path().join("ba.json"), bundle("b", "a")).expect("write ba bundle");

    let loader = PluginLoader::new();
    let ab_hash = loader
        .load_bundle_manifest(dir.path().join("ab.json"))
        .expect("load ab")
        .bundle_hash;
    let ba_hash = loader
        .load_bundle_manifest(dir.path().join("ba.json"))
        .expect("load ba")
        .bundle_hash;
    assert_eq!(ab_hash, ba_hash);
}

#[test]
fn plugin_loader_rejects_manifest_path_traversal_before_read() {
    let _guard = reml_runtime::test_support::lock();
    let dir = tempdir().expect("tempdir");
    fs::write(
        dir.path().join("bundle.json"),
        r#"{
  "bundle_id": "bundle.demo",
  "bundle_version": "0.1.0",
  "plugins": [{"manifest_path": "../reml.toml", "runtime_artifacts": []}]
}"#,
    )
    .expect("write bundle");

    let error = PluginLoader::new()
        .load_bundle_manifest(dir.path().join("bundle.json"))
        .expect_err("path traversal must fail closed");
    assert!(error.to_string().contains("plugin.integrity.path_invalid"));
}

#[test]
fn plugin_loader_rejects_case_insensitive_path_collisions() {
    let _guard = reml_runtime::test_support::lock();
    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    fs::write(
        dir.path().join("bundle.json"),
        r#"{
  "bundle_id": "bundle.demo",
  "bundle_version": "0.1.0",
  "plugins": [
    {"manifest_path": "plugin/reml.toml", "runtime_artifacts": []},
    {"manifest_path": "Plugin/reml.toml", "runtime_artifacts": []}
  ]
}"#,
    )
    .expect("write bundle");

    let error = PluginLoader::new()
        .load_bundle_manifest(dir.path().join("bundle.json"))
        .expect_err("duplicate path must fail closed");
    assert!(error
        .to_string()
        .contains("plugin.integrity.path_duplicate"));
}

#[test]
fn plugin_loader_accepts_runtime_artifacts_canonical_input() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = dir.path().join("bundle_runtime_artifacts.json");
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
          "kind": "wasm",
          "target": "native",
          "path_or_uri": "plugin/plugin.wasm"
        }
      ]
    }
  ]
}
"#,
    )
    .expect("write runtime_artifacts bundle");

    let loader = PluginLoader::new();
    let bundle = loader
        .load_bundle_manifest(&bundle_path)
        .expect("canonical runtime_artifacts bundle should load");
    let module = bundle
        .module_info_for("plugin.demo")
        .expect("wasm artifact should resolve into module info");
    assert_eq!(
        module.module_path,
        dir.path().join("plugin").join("plugin.wasm")
    );
    assert!(!module.legacy_format);
    assert!(!bundle.uses_legacy_module_path());
}

#[test]
fn plugin_loader_rejects_runtime_artifacts_missing_required_field() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    let _ = take_plugin_audit_events();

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
    .expect("write invalid runtime_artifacts bundle");

    let loader = PluginLoader::new();
    let error = loader
        .load_bundle_manifest(&bundle_path)
        .expect_err("missing kind should be rejected");
    assert!(
        error.to_string().contains("missing field `kind`"),
        "missing required canonical field should be reported: {error}"
    );
}

#[test]
fn plugin_loader_accepts_native_runtime_artifact_without_module_load() {
    let _guard = reml_runtime::test_support::lock();
    reset_for_tests();
    let _ = take_plugin_audit_events();

    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    fs::write(dir.path().join("plugin/plugin.native"), b"native-demo")
        .expect("write native artifact");
    let bundle_path = dir.path().join("bundle_runtime_artifacts_native.json");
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
          "kind": "native",
          "target": "native",
          "path_or_uri": "plugin/plugin.native"
        }
      ]
    }
  ]
}
"#,
    )
    .expect("write native runtime_artifacts bundle");

    let loader = PluginLoader::new();
    let bundle = loader
        .load_bundle_manifest(&bundle_path)
        .expect("native artifact bundle should load");
    assert!(
        bundle.module_info_for("plugin.demo").is_none(),
        "native artifact should skip wasm module loading"
    );
}

#[test]
fn plugin_bundle_hash_covers_unselected_artifacts() {
    let _guard = reml_runtime::test_support::lock();
    let dir = tempdir().unwrap();
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let native = dir.path().join("plugin/plugin.native");
    fs::write(&native, b"native candidate").unwrap();
    let path = dir.path().join("bundle.json");
    let mut declaration = serde_json::json!({
        "bundle_id": "bundle.demo",
        "bundle_version": "0.1.0",
        "plugins": [{
            "manifest_path": "plugin/reml.toml",
            "runtime_artifacts": [
                {
                    "kind": "native",
                    "target": "native",
                    "path_or_uri": "plugin/plugin.native"
                },
                {
                    "kind": "wasm",
                    "target": "native",
                    "path_or_uri": "plugin/plugin.wasm"
                }
            ]
        }]
    });
    fs::write(&path, serde_json::to_vec(&declaration).unwrap()).unwrap();
    let loader = PluginLoader::new();
    let bundle = loader.load_bundle_manifest(&path).unwrap();
    assert!(bundle
        .module_info_for("plugin.demo")
        .unwrap()
        .module_path
        .ends_with("plugin.wasm"));
    declaration["signature"] = serde_json::json!({
        "algorithm": "digest-only-v1",
        "bundle_hash": bundle.bundle_hash.unwrap()
    });
    fs::write(&path, serde_json::to_vec(&declaration).unwrap()).unwrap();
    loader
        .verify_bundle_path(&path, VerificationPolicy::Strict)
        .unwrap();
    fs::write(&native, b"changed native candidate").unwrap();
    assert!(loader
        .verify_bundle_path(&path, VerificationPolicy::Strict)
        .unwrap_err()
        .to_string()
        .contains("bundle_hash が一致しません"));
}
