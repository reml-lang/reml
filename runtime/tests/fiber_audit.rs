use once_cell::sync::Lazy;
use reml_runtime::{
    audit::AuditEvent,
    capability::registry::{reset_for_tests, CapabilityRegistry},
    runtime::fiber::{
        reml_fiber_audit_completed, reml_fiber_audit_spawned, reml_fiber_mark_started, FiberStatus,
    },
};
use serde_json::Value;
use std::sync::Mutex;

static FIBER_AUDIT_GUARD: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

fn setup_registry() -> &'static CapabilityRegistry {
    reset_for_tests();
    CapabilityRegistry::registry()
}

fn latest_event(registry: &CapabilityRegistry, kind: &str) -> AuditEvent {
    registry
        .capability_checks()
        .into_iter()
        .rev()
        .find(|event| event.event_kind() == Some(kind))
        .unwrap_or_else(|| panic!("{kind} event not found"))
}

#[test]
fn fiber_spawned_includes_effect_stack_metadata() {
    let _guard = FIBER_AUDIT_GUARD.lock().unwrap();
    let registry = setup_registry();

    reml_fiber_audit_spawned(10, 0, 11, 12, 0xabc);

    let event = latest_event(registry, "fiber.spawned");
    let metadata = &event.envelope.metadata;
    assert_eq!(
        metadata.get("fiber.effect_stack").and_then(Value::as_str),
        Some("0xabc")
    );
    assert_eq!(
        metadata.get("fiber.scheduler").and_then(Value::as_u64),
        Some(11)
    );
    assert_eq!(
        metadata.get("fiber.resume_id").and_then(Value::as_u64),
        Some(12)
    );
}

#[test]
fn fiber_completed_includes_status_result_kind_and_elapsed() {
    let _guard = FIBER_AUDIT_GUARD.lock().unwrap();
    let registry = setup_registry();

    reml_fiber_mark_started(20);
    reml_fiber_audit_completed(20, 2, 3, FiberStatus::Done, 1);

    let event = latest_event(registry, "fiber.completed");
    let metadata = &event.envelope.metadata;
    assert_eq!(
        metadata.get("fiber.status").and_then(Value::as_str),
        Some("done")
    );
    assert_eq!(
        metadata.get("fiber.result_kind").and_then(Value::as_str),
        Some("value")
    );
    assert!(
        metadata
            .get("fiber.elapsed_ms")
            .and_then(Value::as_u64)
            .is_some(),
        "fiber.elapsed_ms must be recorded"
    );
}
