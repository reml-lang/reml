#![cfg(feature = "runtime_support")]

use reml_runtime_ffi::{
    audited_bridge_call, AuditSink, BridgeAuditMetadata, BridgeError, BridgeReturnAuditMetadata,
    BridgeStatus, CallOptions, CapabilityDescriptor, CapabilityError, CapabilityHandle,
    CapabilityProvider, CapabilityRegistry, Ownership, SecurityPolicy, Span, StageId,
    StageRequirement,
};
use serde_json::json;
use std::time::{SystemTime, UNIX_EPOCH};

fn unique_capability_id(label: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock should be after unix epoch")
        .as_nanos();
    format!("ffi.runtime_support.integration.{label}.{nanos}")
}

fn register_gc_capability(id: &str, stage: StageId, effects: &[&str]) {
    let descriptor =
        CapabilityDescriptor::new(id, stage, effects.iter().copied(), CapabilityProvider::Core);
    let handle = CapabilityHandle::gc(descriptor);
    let registry = CapabilityRegistry::registry();
    match registry.register(handle) {
        Ok(()) => {}
        Err(CapabilityError::AlreadyRegistered { .. }) => {}
        Err(error) => panic!("capability registration failed: {error}"),
    }
}

fn bridge_metadata() -> BridgeAuditMetadata<'static> {
    BridgeAuditMetadata {
        status: BridgeStatus::Ok,
        ownership: Ownership::Borrowed,
        span: Span::new(0, 4),
        target: "integration-test",
        arch: "aarch64",
        platform: "macos",
        abi: "sysv",
        expected_abi: "sysv",
        symbol: "ffi.integration.symbol",
        extern_symbol: "ffi.integration.symbol",
        extern_name: "ffi_integration_symbol",
        link_name: "ffi_integration_symbol",
        return_info: BridgeReturnAuditMetadata::pending(Ownership::Borrowed),
    }
}

#[test]
fn runtime_support_integration_success_records_bridge_lifecycle() {
    let capability_id = unique_capability_id("success");
    register_gc_capability(&capability_id, StageId::Beta, &["ffi", "audit"]);

    let sink = AuditSink::new();
    let options = CallOptions::new(
        sink.clone(),
        SecurityPolicy::new(StageRequirement::Exact(StageId::Beta), vec!["ffi".into()]),
        StageRequirement::Exact(StageId::Beta),
    );

    let result = audited_bridge_call(
        &options,
        &capability_id,
        "ffi.integration.symbol",
        &bridge_metadata(),
        |ctx, descriptor| {
            ctx.log(
                "ffi.integration.body",
                json!({ "capability": descriptor.id.clone() }),
            )
            .map_err(BridgeError::Audit)?;
            Ok(descriptor.id.clone())
        },
    )
    .expect("audited bridge call should succeed");

    assert_eq!(result, capability_id);

    let entries = sink.entries();
    assert!(entries.iter().any(|entry| entry.event == "ffi.call.start"));
    assert!(entries
        .iter()
        .any(|entry| entry.event == "ffi.integration.body"));
    assert!(entries.iter().any(|entry| entry.event == "ffi.call.end"));
    assert!(entries.iter().any(|entry| entry.event == "ffi.call.result"));
}

#[test]
fn runtime_support_integration_stage_violation_records_mismatch_audit() {
    let capability_id = unique_capability_id("stage-mismatch");
    register_gc_capability(&capability_id, StageId::Experimental, &["ffi"]);

    let sink = AuditSink::new();
    let options = CallOptions::new(
        sink.clone(),
        SecurityPolicy::new(StageRequirement::Exact(StageId::Beta), vec!["ffi".into()]),
        StageRequirement::Exact(StageId::Beta),
    );

    let result = audited_bridge_call(
        &options,
        &capability_id,
        "ffi.integration.symbol",
        &bridge_metadata(),
        |_ctx, descriptor| Ok(descriptor.id.clone()),
    );

    assert!(matches!(
        result,
        Err(BridgeError::Capability(
            CapabilityError::StageViolation { .. }
        ))
    ));

    let entries = sink.entries();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].event, "effects.contract.stage_mismatch");
    assert_eq!(entries[0].payload["effect.capability"], capability_id);
}
