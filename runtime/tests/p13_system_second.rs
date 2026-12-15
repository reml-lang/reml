use reml_runtime::{
    audit::{apply_policy, AuditEnvelope, AuditEvent, AuditLevel, AuditPolicy},
    config::{
        resolve_compat, CompatibilityLayer, ConfigCompatibility, ConfigCompatibilitySource,
        ConfigFormat, ConfigSource, ResolveCompatOptions,
    },
    stage::StageId,
};
use serde_json::Value;

#[test]
fn audit_policy_preserves_five_fields_and_applies_them_to_filtering() {
    let policy = AuditPolicy {
        level: AuditLevel::Info,
        include_patterns: vec!["doc".into()],
        exclude_patterns: vec!["private".into()],
        retention_days: Some(14),
        anonymize_pii: true,
    };
    assert_eq!(policy.retention_days, Some(14));
    assert!(policy.anonymize_pii);

    let mut envelope = AuditEnvelope::new();
    envelope.insert_metadata("event.kind", Value::String("doc.doctest".into()));
    let event = AuditEvent::new("2026-09-08T00:00:00Z", envelope);
    let filtered = apply_policy(event, &policy).expect("include pattern should retain event");
    assert_eq!(filtered.event_kind(), Some("doc.doctest"));

    let cloned = policy.clone();
    drop(policy);
    assert_eq!(cloned.include_patterns, ["doc"]);
    assert_eq!(cloned.exclude_patterns, ["private"]);
}

#[test]
fn config_source_round_trips_all_public_and_provider_variants() {
    for public in [
        ConfigSource::Cli,
        ConfigSource::Env,
        ConfigSource::Manifest,
        ConfigSource::Default,
    ] {
        let internal: ConfigCompatibilitySource = public.into();
        assert_eq!(ConfigSource::from(internal), public);
    }
}

#[test]
fn compatibility_layer_retains_nested_owners_and_resolution_priority() {
    let mut compatibility = ConfigCompatibility::strict_json();
    compatibility.feature_guard.insert("nested-owner".into());
    let cli = CompatibilityLayer::new(compatibility, Some("cli-profile".into()));
    let resolved = resolve_compat(ResolveCompatOptions {
        format: ConfigFormat::Json,
        stage: StageId::Stable,
        cli: Some(cli),
        env: Some(CompatibilityLayer::new(
            ConfigCompatibility::relaxed_json(),
            Some("env-profile".into()),
        )),
        manifest: None,
    });
    assert_eq!(resolved.public_source(), ConfigSource::Cli);
    assert_eq!(resolved.profile_label.as_deref(), Some("cli-profile"));
    assert!(resolved
        .compatibility
        .feature_guard
        .contains("nested-owner"));

    let cloned = resolved.clone();
    drop(resolved);
    assert!(cloned.compatibility.feature_guard.contains("nested-owner"));
}

#[cfg(feature = "metrics")]
#[test]
fn diagnostic_sink_preserves_diagnostics_and_failures_and_releases_closures() {
    use reml_runtime::{
        audit::{emit, AuditErrorKind, DiagnosticAuditSinkAdapter},
        diagnostics,
    };
    use std::sync::Arc;

    let mut envelope = AuditEnvelope::new();
    envelope.insert_metadata("event.kind", Value::String("doc.doctest".into()));
    let mut event = AuditEvent::new("2026-09-08T00:00:00Z", envelope);
    event.category = Some("docs".into());
    event
        .extensions
        .insert("trace".into(), Value::String("kept".into()));
    let expected_extensions = event.extensions.clone();

    let owner = Arc::new(());
    let captured_owner = Arc::clone(&owner);
    let sink = move |diagnostic: &diagnostics::Diagnostic| {
        assert_eq!(diagnostic.code.as_deref(), Some("runtime.audit.event"));
        assert_eq!(
            diagnostic.audit_metadata.get("event.kind"),
            Some(&Value::String("doc.doctest".into()))
        );
        assert_eq!(diagnostic.audit.event_kind(), Some("doc.doctest"));
        assert_eq!(
            diagnostic.extensions.get("audit.event.extensions"),
            Some(&Value::Object(expected_extensions.clone()))
        );
        let _ = &captured_owner;
        Err(diagnostics::AuditError::new(
            diagnostics::AuditErrorKind::PolicyViolation,
            "sink rejected",
        ))
    };
    let mut adapter = DiagnosticAuditSinkAdapter::new(sink);
    let error = emit(event.clone(), &mut adapter).expect_err("sink failure must propagate");
    assert_eq!(error.kind, AuditErrorKind::PolicyViolation);
    assert_eq!(error.message, "sink rejected");
    assert_eq!(Arc::strong_count(&owner), 2);
    drop(adapter);
    assert_eq!(Arc::strong_count(&owner), 1);
}
