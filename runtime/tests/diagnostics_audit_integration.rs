use reml_runtime::audit::AuditEnvelope;
use reml_runtime::prelude::ensure::GuardDiagnostic;
use reml_runtime::{
    reml_runtime_diag_attach_audit, reml_runtime_diag_builder, reml_runtime_diag_finish,
    reml_runtime_diag_with_code, RuntimeAbiString,
};
use serde_json::Value;

#[test]
fn diagnostics_attach_audit_forwards_message_code_audit_id_capability_and_change_set_items_subset()
{
    let builder = reml_runtime_diag_builder(RuntimeAbiString {
        data: "attach audit bridge".as_ptr() as *const i8,
        length: "attach audit bridge".len() as i64,
    });
    let builder = reml_runtime_diag_with_code(
        builder,
        RuntimeAbiString {
            data: "diagnostics.attach_audit".as_ptr() as *const i8,
            length: "diagnostics.attach_audit".len() as i64,
        },
    );
    let diagnostic = reml_runtime_diag_finish(reml_runtime_diag_attach_audit(
        builder,
        std::ptr::null_mut(),
    ));
    let diagnostic = unsafe { Box::from_raw(diagnostic as *mut GuardDiagnostic) };
    assert_eq!(diagnostic.message, "attach audit bridge");
    assert_eq!(diagnostic.code, "diagnostics.attach_audit");
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("audit.id")
            .and_then(Value::as_str),
        Some("diag-audit-1")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("audit.id.uuid")
            .and_then(Value::as_str),
        Some("diag-audit-1")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("audit.source")
            .and_then(Value::as_str),
        Some("diagnostic.attach_audit")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("capability")
            .and_then(Value::as_str),
        Some("audit")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.kind")
            .and_then(Value::as_str),
        Some("config.patch")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.target")
            .and_then(Value::as_str),
        Some("diagnostics.attach_audit")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.summary.total")
            .and_then(Value::as_i64),
        Some(1)
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.summary.updated")
            .and_then(Value::as_i64),
        Some(1)
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.items.0.kind")
            .and_then(Value::as_str),
        Some("collections.diff.updated")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.items.0.key")
            .and_then(Value::as_str),
        Some("diagnostics.attach_audit")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.items.0.previous")
            .and_then(Value::as_str),
        Some("runtime_bridge")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.items.0.current")
            .and_then(Value::as_str),
        Some("runtime_abi")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.items.1.kind")
            .and_then(Value::as_str),
        Some("collections.diff.added")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.items.1.key")
            .and_then(Value::as_str),
        Some("diagnostics.attach_audit.summary.updated")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.items.1.previous")
            .and_then(Value::as_str),
        Some("0")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.items.1.current")
            .and_then(Value::as_str),
        Some("1")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.items.2.kind")
            .and_then(Value::as_str),
        Some("collections.diff.added")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.items.2.key")
            .and_then(Value::as_str),
        Some("diagnostics.attach_audit.summary.total")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.items.2.previous")
            .and_then(Value::as_str),
        Some("0")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.items.2.current")
            .and_then(Value::as_str),
        Some("1")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.items.3.kind")
            .and_then(Value::as_str),
        Some("collections.diff.added")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.items.3.key")
            .and_then(Value::as_str),
        Some("diagnostics.attach_audit.audit_id")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.items.3.previous")
            .and_then(Value::as_str),
        Some("none")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.items.3.current")
            .and_then(Value::as_str),
        Some("diag-audit-1")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.items.4.kind")
            .and_then(Value::as_str),
        Some("collections.diff.added")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.items.4.key")
            .and_then(Value::as_str),
        Some("diagnostics.attach_audit.audit.source")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.items.4.previous")
            .and_then(Value::as_str),
        Some("none")
    );
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("change_set.items.4.current")
            .and_then(Value::as_str),
        Some("diagnostic.attach_audit")
    );
    let envelope_value = diagnostic
        .extensions
        .get("audit.envelope")
        .cloned()
        .expect("serialized audit envelope should exist");
    let envelope = AuditEnvelope::from_value(envelope_value.clone())
        .expect("serialized audit envelope should reconstruct");
    assert_eq!(envelope.audit_id.as_deref(), Some("diag-audit-1"));
    assert_eq!(envelope.capability.as_deref(), Some("audit"));
    assert_eq!(
        envelope
            .metadata
            .get("audit.source")
            .and_then(Value::as_str),
        Some("diagnostic.attach_audit")
    );
    assert_eq!(
        envelope
            .change_set
            .as_ref()
            .and_then(|change_set| change_set.get("items"))
            .and_then(Value::as_array)
            .map(Vec::len),
        Some(5)
    );
    assert_eq!(
        envelope_value,
        serde_json::json!({
            "audit_id": "diag-audit-1",
            "change_set": {
                "kind": "config.patch",
                "target": "diagnostics.attach_audit",
                "summary": {
                    "total": 1,
                    "updated": 1
                },
                "items": [
                    {
                        "kind": "collections.diff.updated",
                        "key": "diagnostics.attach_audit",
                        "previous": "runtime_bridge",
                        "current": "runtime_abi"
                    },
                    {
                        "kind": "collections.diff.added",
                        "key": "diagnostics.attach_audit.summary.updated",
                        "previous": "0",
                        "current": "1"
                    },
                    {
                        "kind": "collections.diff.added",
                        "key": "diagnostics.attach_audit.summary.total",
                        "previous": "0",
                        "current": "1"
                    },
                    {
                        "kind": "collections.diff.added",
                        "key": "diagnostics.attach_audit.audit_id",
                        "previous": "none",
                        "current": "diag-audit-1"
                    },
                    {
                        "kind": "collections.diff.added",
                        "key": "diagnostics.attach_audit.audit.source",
                        "previous": "none",
                        "current": "diagnostic.attach_audit"
                    }
                ]
            },
            "capability": "audit",
            "metadata": {
                "audit.id": "diag-audit-1",
                "audit.source": "diagnostic.attach_audit",
                "gate": "runtime_abi",
                "source": "std.errors.diagnostic"
            }
        })
    );
}
