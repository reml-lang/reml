//! Tests extension and audit copying and the handling of paths, keys, and notes through the original manifest diagnostic implementation.
use super::manifest_diagnostic;
use reml_runtime_core::ensure::DiagnosticSeverity;
use serde_json::json;
use std::path::Path;
#[test]
fn missing_path_and_empty_keys_leave_only_manifest_source() {
    let d = manifest_diagnostic("config.test", "message".into(), None, &[], vec![]);
    assert_eq!(d.code, "config.test");
    assert_eq!(d.domain, "config");
    assert!(matches!(d.severity, DiagnosticSeverity::Error));
    assert_eq!(d.message, "message");
    assert!(d.notes.is_empty());
    assert_eq!(
        serde_json::to_value(d.extensions).unwrap(),
        json!({"config":{"source":"manifest"}})
    );
    assert_eq!(
        serde_json::to_value(d.audit_metadata).unwrap(),
        json!({"config.source":"manifest"})
    );
}
#[test]
fn present_path_keys_and_notes_keep_exact_values_and_order() {
    let d = manifest_diagnostic(
        "config.test",
        "日本語".into(),
        Some(Path::new("設定/../reml.toml")),
        &["dsl", "", "demo"],
        vec!["後".into(), "前".into()],
    );
    assert_eq!(
        d.notes
            .iter()
            .map(|n| n.message.as_str())
            .collect::<Vec<_>>(),
        ["後", "前"]
    );
    assert_eq!(
        serde_json::to_value(d.extensions).unwrap(),
        json!({"config":{"source":"manifest","path":"設定/../reml.toml","key_path":["dsl","","demo"]}})
    );
    assert_eq!(
        serde_json::to_value(d.audit_metadata).unwrap(),
        json!({"config.source":"manifest","config.path":"設定/../reml.toml","config.key_path":["dsl","","demo"]})
    );
}
