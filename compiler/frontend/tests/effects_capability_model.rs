//! Checks that values from the shared runtime registry reach public diagnostics and audit records in the same order.
use reml_frontend::diagnostic::effects::{
    apply_audit_metadata, apply_extensions, EffectAuditContext, StageAuditPayload,
};
use reml_frontend::typeck::{RuntimeCapability, StageContext};
use reml_runtime::capability::{IoCapability, IoCapabilityMetadata};
use reml_runtime::{CapabilityDescriptor, CapabilityProvider, CapabilityRegistry, StageId};
use serde_json::{json, Map, Value};

#[test]
fn capability_values_keep_registered_metadata_fallback_order_and_empty_context() {
    let registry = CapabilityRegistry::registry();
    let registered = "cmr.s02.registered";
    let missing = "cmr.s02.unregistered";
    let descriptor = CapabilityDescriptor::new(
        registered,
        StageId::Beta,
        ["io.read"],
        CapabilityProvider::Plugin {
            package: "cmr.s02.provider".to_string(),
            version: Some("1.0.0".to_string()),
        },
    )
    .with_manifest_path("fixtures/監査/reml.toml");
    let core_descriptor: &reml_runtime_core::capability::CapabilityDescriptor = &descriptor;
    let provider = serde_json::to_value(core_descriptor.metadata().provider.clone()).unwrap();
    registry
        .register(IoCapability::new(descriptor, IoCapabilityMetadata::default()).into())
        .unwrap();
    assert!(registry.describe(missing).is_err());

    let capabilities = [
        RuntimeCapability::parse(&format!("{registered}@experimental")).unwrap(),
        RuntimeCapability::parse(&format!("{missing}@stable")).unwrap(),
        RuntimeCapability::parse(&format!("{registered}@stable")).unwrap(),
    ];
    let stage = StageContext::default();
    let context = EffectAuditContext::from_stage_context(&stage, &capabilities, None);
    let mut extensions = Map::new();
    apply_extensions(&context, &mut extensions);
    let expected_detail = json!([
        {"capability": registered, "stage": "beta", "provider": provider,
         "manifest_path": "fixtures/監査/reml.toml"},
        {"capability": missing, "stage": "stable"},
        {"capability": registered, "stage": "beta", "provider": provider,
         "manifest_path": "fixtures/監査/reml.toml"},
    ]);
    assert_eq!(context.primary_capability(), Some(registered));
    assert_eq!(
        extensions["effect.capabilities"],
        json!([registered, missing, registered])
    );
    assert_eq!(extensions["effect.actual_capabilities"], expected_detail);
    assert_eq!(extensions["effect.provider"], provider);
    assert_eq!(
        extensions["effect.manifest_path"],
        "fixtures/監査/reml.toml"
    );
    assert_eq!(
        extensions["capability"]["providers"],
        json!([provider, null, provider])
    );
    assert_eq!(
        extensions["effects"]["stage"]["actual_capabilities"],
        expected_detail
    );
    assert_eq!(
        extensions["bridge"]["stage"]["actual_capabilities"],
        expected_detail
    );

    let mut metadata = Map::new();
    apply_audit_metadata(&context, &mut metadata);
    let mut payload_metadata = Map::new();
    StageAuditPayload::new(&stage, &capabilities, None).apply_audit_metadata(&mut payload_metadata);
    assert_eq!(metadata, payload_metadata);

    let empty = EffectAuditContext::from_stage_context(&stage, &[], None);
    let mut empty_extensions = Map::new();
    apply_extensions(&empty, &mut empty_extensions);
    assert_eq!(empty.primary_capability(), None);
    assert_eq!(empty_extensions["effect.capabilities"], json!([]));
    assert_eq!(empty_extensions["effect.actual_capabilities"], json!([]));
    assert_eq!(empty_extensions["effect.provider"], Value::Null);
    assert_eq!(empty_extensions["effect.manifest_path"], Value::Null);
    assert!(!empty_extensions.contains_key("effect.capability"));
}
