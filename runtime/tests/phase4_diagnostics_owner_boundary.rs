const RUNTIME_ROOT: &str = include_str!("../src/lib.rs");
const DIAGNOSTICS_OWNER: &str = include_str!("../src/diagnostics/diagnostic_api.rs");
const DIAGNOSTICS_MODULE: &str = include_str!("../src/diagnostics/mod.rs");
const INSPECT_OWNER: &str = include_str!("../src/inspect_abi.rs");
const OBSERVATIONS_OWNER: &str = include_str!("../src/inspect_abi/observations.rs");

const ABI_ENTRY_POINTS: &[&str] = &[
    "reml_runtime_diag_builder",
    "reml_runtime_diag_with_code",
    "reml_runtime_diag_add_hint",
    "reml_runtime_diag_attach_audit",
    "reml_runtime_diag_attach_audit_parts",
    "reml_runtime_diag_finish",
    "reml_runtime_diag_emit",
    "reml_runtime_diagnostics_builder_checked_v1",
    "reml_runtime_diagnostics_with_code_checked_v1",
    "reml_runtime_diagnostics_finish_checked_v1",
    "reml_runtime_diagnostics_builder_release_v1",
    "reml_runtime_diagnostics_emit_checked_v1",
    "reml_runtime_diagnostics_release_v1",
];

#[test]
fn phase4_diagnostics_has_one_private_owner_for_both_feature_lanes() {
    // Both feature lanes share the `diagnostics` module, which keeps the ABI owner private.
    assert!(RUNTIME_ROOT.contains("pub mod diagnostics;"));
    assert!(!RUNTIME_ROOT.contains("diagnostics_fallback"));
    assert!(DIAGNOSTICS_MODULE.contains("mod diagnostic_api;"));
    assert!(!DIAGNOSTICS_MODULE.contains("pub mod diagnostic_api;"));
    assert!(DIAGNOSTICS_MODULE.contains("pub use diagnostic_api::*;"));
    assert!(DIAGNOSTICS_OWNER.contains("pub use crate::RuntimeAbiString;"));

    assert!(!RUNTIME_ROOT.contains("struct RuntimeAbiDiagnosticBuilderState"));
    assert_eq!(
        DIAGNOSTICS_OWNER
            .matches("struct RuntimeAbiDiagnosticBuilderState")
            .count(),
        1
    );
    for entry in ABI_ENTRY_POINTS {
        assert_eq!(
            DIAGNOSTICS_OWNER.matches(&format!("fn {entry}(")).count(),
            1,
            "single diagnostics ABI owner: {entry}"
        );
        assert_eq!(
            RUNTIME_ROOT.matches(&format!("fn {entry}(")).count(),
            0,
            "crate root is only a stable re-export facade: {entry}"
        );
    }
}

#[test]
fn phase4_diagnostics_emit_preserves_feature_specific_registry_ownership() {
    let compact: String = DIAGNOSTICS_OWNER
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    assert!(compact.contains("#[cfg(feature=\"metrics\")]GATE5_DIAGNOSTICS"));
    assert!(compact
        .contains("#[cfg(not(feature=\"metrics\"))]crate::record_observed_diagnostic(diagnostic)"));
    assert!(!DIAGNOSTICS_OWNER.contains("crate::GATE14_DIAGNOSTIC_EMITS"));
    let inspect_compact: String = INSPECT_OWNER
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    assert!(inspect_compact.contains("#[cfg(not(feature=\"metrics\"))]modobservations;"));
    assert_eq!(
        OBSERVATIONS_OWNER
            .matches("static OBSERVED_DIAGNOSTICS")
            .count(),
        1
    );
    assert_eq!(
        OBSERVATIONS_OWNER
            .matches("fn record_observed_diagnostic(")
            .count(),
        1
    );
    let observations_compact: String = OBSERVATIONS_OWNER
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    assert!(observations_compact
        .contains("OBSERVED_DIAGNOSTICS.lock().unwrap().push(diagnostic.clone());"));
    assert!(!RUNTIME_ROOT.contains("static GATE14_DIAGNOSTIC_EMITS"));
    assert!(RUNTIME_ROOT.contains("pub use diagnostics::{"));
    assert!(RUNTIME_ROOT.contains("take_runtime_abi_diagnostics,"));
}
