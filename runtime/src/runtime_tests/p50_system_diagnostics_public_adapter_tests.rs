use super::*;

#[test]
fn emit_converts_twenty_three_field_public_diagnostic_to_guard_transport() {
    GATE14_DIAGNOSTIC_EMITS.lock().unwrap().clear();
    let source = crate::prelude::ensure::GuardDiagnostic {
        code: "system.diagnostics.public-adapter",
        domain: "config",
        severity: crate::prelude::ensure::DiagnosticSeverity::Warning,
        message: "public adapter".into(),
        notes: Vec::new(),
        extensions: serde_json::Map::new(),
        audit_metadata: serde_json::Map::new(),
    };
    let public = unsafe { runtime_build_guard_diagnostic_payload(&source) };
    assert_eq!(
        unsafe { p50_errors_record_fields(public, 23) }
            .expect("public Diagnostic")
            .len(),
        23
    );
    assert!(reml_runtime_diag_emit(public).is_null());
    let emitted = GATE14_DIAGNOSTIC_EMITS.lock().unwrap();
    let observed = emitted.last().expect("diagnostic emission");
    assert_eq!(observed.code, source.code);
    assert_eq!(observed.domain, source.domain);
    assert_eq!(observed.message, source.message);
    assert_eq!(observed.severity, source.severity);
    drop(emitted);
    unsafe { dec_ref(public) };
}
