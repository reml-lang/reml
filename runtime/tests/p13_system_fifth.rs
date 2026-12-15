use std::collections::BTreeSet;
use std::path::PathBuf;

use reml_runtime::{
    capability::{CapabilityRequirement, CapabilityRequirementSet},
    runtime::{
        bridge::{
            RuntimeBridgeAuditSpec, RuntimeBridgeDescriptor, RuntimeBridgeError,
            RuntimeBridgeRegistry,
        },
        plugin::{PluginError, PluginInvokeError, PluginInvokeErrorCode},
    },
    stage::{StageId, StageRequirement},
};

fn strings(values: &[&str]) -> BTreeSet<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

#[test]
fn public_requirement_adapter_deduplicates_sets_and_preserves_required_spans() {
    let requirement = CapabilityRequirement::try_from_public(
        "io.fs.read",
        StageRequirement::AtLeast(StageId::Stable),
        strings(&["io", "fs.read", "io"]),
        4,
        19,
    )
    .unwrap();
    assert_eq!(requirement.declared_effects, ["fs.read", "io"]);
    assert_eq!(requirement.source_span.as_ref().unwrap().start, 4);

    let contract = CapabilityRequirementSet::from_public(
        vec![requirement],
        Some(PathBuf::from("plugin/reml.toml")),
    );
    assert_eq!(contract.requirements.len(), 1);
    assert_eq!(
        contract.manifest_path.unwrap(),
        PathBuf::from("plugin/reml.toml")
    );
}

#[test]
fn public_requirement_adapter_rejects_invalid_spans() {
    let error = CapabilityRequirement::try_from_public(
        "io.fs.read",
        StageRequirement::AtLeast(StageId::Stable),
        strings(&["io"]),
        20,
        10,
    )
    .unwrap_err();
    assert_eq!(error.code(), "runtime.source_span.reversed_range");
}

#[test]
fn public_bridge_adapter_retains_nested_owners_independently() {
    let descriptor = RuntimeBridgeDescriptor::from_public(
        "bridge.demo".into(),
        StageId::Stable,
        strings(&["io.fs.read", "io.fs.read"]),
        strings(&["io", "fs.read"]),
        strings(&["macos-aarch64"]),
        None,
        RuntimeBridgeAuditSpec {
            audit_domain: "runtime.bridge".into(),
            mandatory_events: strings(&["bridge.acquire"]),
            requires_audit_effect: true,
            rollout_checklist: vec!["owner-balanced".into()],
        },
        Some(PathBuf::from("bridge/reml.toml")),
    );
    let mut cloned = descriptor.clone();
    cloned.audit.rollout_checklist.push("clone-only".into());

    assert_eq!(descriptor.required_capabilities, ["io.fs.read"]);
    assert_eq!(descriptor.target_profiles, ["macos-aarch64"]);
    assert_eq!(descriptor.audit.rollout_checklist, ["owner-balanced"]);
    assert_eq!(
        descriptor.manifest_path,
        Some(PathBuf::from("bridge/reml.toml"))
    );
}

#[test]
fn bridge_registry_reports_success_duplicates_missing_entries_and_absent_reload() {
    let registry = RuntimeBridgeRegistry::global();
    registry.clear();
    let descriptor = RuntimeBridgeDescriptor::from_public(
        "bridge.empty".into(),
        StageId::Stable,
        BTreeSet::new(),
        BTreeSet::new(),
        BTreeSet::new(),
        None,
        RuntimeBridgeAuditSpec::default(),
        None,
    );
    registry.register_bridge(descriptor.clone()).unwrap();
    assert!(matches!(
        registry.register_bridge(descriptor),
        Err(RuntimeBridgeError::AlreadyRegistered { .. })
    ));
    let handle = registry.acquire_bridge("bridge.empty").unwrap();
    assert_eq!(handle.id, "bridge.empty");
    assert!(handle.reload.is_none());
    assert!(matches!(
        registry.acquire_bridge("bridge.missing"),
        Err(RuntimeBridgeError::NotFound { .. })
    ));
    registry.clear();
}

#[test]
fn plugin_invoke_error_preserves_the_stable_code_and_owned_message() {
    let invocation = PluginError::InvocationFailed {
        code: PluginInvokeErrorCode::EntrypointNotAllowed,
        message: "entrypoint denied".into(),
    };
    let public = PluginInvokeError::from(&invocation);
    assert_eq!(public.code, "runtime.plugin.invoke.entrypoint_not_allowed");
    assert!(public.message.contains("entrypoint denied"));

    let not_loaded = PluginInvokeError::from(&PluginError::NotLoaded {
        plugin_id: "plugin.demo".into(),
    });
    assert_eq!(not_loaded.code, "runtime.plugin.not_loaded");
    assert!(not_loaded.message.contains("plugin.demo"));
}
