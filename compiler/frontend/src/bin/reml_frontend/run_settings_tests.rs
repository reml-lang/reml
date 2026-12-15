//! Tests preservation of unknown extensions, conditional updates, and configuration snapshots.
use super::*;
#[test]
fn generated_extensions_preserve_unknown_fields_and_detach_from_settings() {
    let mut settings = RunSettings::default();
    settings.config = settings
        .config
        .clone()
        .with_extension("lex", |_| json!({"profile":"custom","unknown":1}))
        .with_extension("diagnostics", |_| json!({"unknown":2}))
        .with_extension("audit", |_| json!({"unknown":3}))
        .with_extension("effects", |_| json!({"unknown":4}))
        .with_extension("config", |_| json!({"unknown":5}));
    settings.diagnostic_filter = Some(DiagnosticFilter::default());
    settings.audit_policy = Some(AuditPolicy::default());
    settings.experimental_effects = true;
    let mut generated = settings.to_run_config();
    for (key, value) in [
        ("lex", 1),
        ("diagnostics", 2),
        ("audit", 3),
        ("effects", 4),
        ("config", 5),
    ] {
        assert_eq!(generated.extension(key).unwrap()["unknown"], value);
    }
    assert_eq!(generated.extension("lex").unwrap()["profile"], "custom");
    assert_eq!(
        generated.extension("lex").unwrap()["identifier_profile"],
        "unicode"
    );
    assert_eq!(
        generated.extension("diagnostics").unwrap()["filter"],
        settings.diagnostic_filter.as_ref().unwrap().to_value()
    );
    assert_eq!(
        generated.extension("audit").unwrap()["policy"],
        settings.audit_policy.as_ref().unwrap().to_value()
    );
    assert_eq!(
        generated.extension("effects").unwrap()["experimental_effects"],
        true
    );
    assert_eq!(
        generated.extension("config").unwrap()["compatibility"],
        serde_json::to_value(settings.resolve_config_compat().compatibility).unwrap()
    );
    generated.extensions.get_mut("lex").unwrap()["unknown"] = json!(99);
    assert_eq!(settings.config.extension("lex").unwrap()["unknown"], 1);
    assert!(settings
        .config
        .extension("diagnostics")
        .unwrap()
        .get("filter")
        .is_none());
}
#[test]
fn absent_policies_keep_existing_payloads_and_selected_nonobjects_are_replaced() {
    let mut settings = RunSettings::default();
    settings.config = settings
        .config
        .clone()
        .with_extension("lex", |_| json!(1))
        .with_extension("diagnostics", |_| json!(2))
        .with_extension("audit", |_| json!(3))
        .with_extension("effects", |_| json!(4));
    let generated = settings.to_run_config();
    assert_eq!(
        generated.extension("lex").unwrap()["profile"],
        "strict_json"
    );
    assert_eq!(generated.extension("diagnostics"), Some(&json!(2)));
    assert_eq!(generated.extension("audit"), Some(&json!(3)));
    assert_eq!(generated.extension("effects"), Some(&json!(4)));
    settings.diagnostic_filter = Some(DiagnosticFilter::default());
    settings.audit_policy = Some(AuditPolicy::default());
    settings.experimental_effects = true;
    let generated = settings.to_run_config();
    for key in ["diagnostics", "audit", "effects"] {
        assert!(generated.extension(key).unwrap().is_object());
    }
}
