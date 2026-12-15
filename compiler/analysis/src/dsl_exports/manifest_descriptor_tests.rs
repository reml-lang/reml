//! Tests signature overrides, fallbacks, value types, and the order of drift checks for five fields through the original helper.
use super::manifest_descriptors::append_dsl_descriptor_drift_diagnostics;
use super::manifest_descriptors::manifest_dsl_export_descriptor;
use reml_contracts::dsl_export::DslExportDeclarationKind;
use reml_runtime_core::config::{DslEntry, DslExportRef};
use serde_json::json;

fn entry() -> DslEntry {
    serde_json::from_value(json!({
        "entry": "main.reml", "kind": "config", "expect_effects": ["z", "a", "a"],
        "expect_effects_stage": "stable", "capabilities": ["z", "a", "z"]
    }))
    .unwrap()
}
fn descriptor(
    signature: Option<serde_json::Value>,
) -> reml_contracts::dsl_export::DslExportDescriptor {
    manifest_dsl_export_descriptor(
        &entry(),
        &DslExportRef {
            name: "Demo".into(),
            signature,
        },
        DslExportDeclarationKind::Function,
    )
}

#[test]
fn missing_signature_fields_use_entry_fallback_then_canonicalize() {
    let d = descriptor(None);
    assert_eq!(d.category.as_deref(), Some("config"));
    assert_eq!(d.version, None);
    assert_eq!(d.allows_effects, ["a", "z"]);
    assert_eq!(d.requires_capabilities, ["a", "z"]);
    let stage = d.stage_bounds.unwrap();
    assert_eq!(stage.current.as_deref(), Some("stable"));
    assert_eq!(stage.minimum, None);
    assert_eq!(stage.maximum, None);
}

#[test]
fn signature_overrides_and_present_invalid_values_do_not_trigger_list_or_stage_fallback() {
    let d = descriptor(Some(
        json!({"category": "language", "version": "0.1", "allows_effects": ["b", 1, "a", "b"], "requires_capabilities": ["b", "a", "b"], "stage_bounds": {"minimum": "BETA", "current": "STABLE", "maximum": 1}}),
    ));
    assert_eq!(d.category.as_deref(), Some("language"));
    assert_eq!(d.version.as_deref(), Some("0.1"));
    assert_eq!(d.allows_effects, ["a", "b"]);
    assert_eq!(d.requires_capabilities, ["a", "b"]);
    let stage = d.stage_bounds.unwrap();
    assert_eq!(stage.minimum.as_deref(), Some("beta"));
    assert_eq!(stage.current.as_deref(), Some("stable"));
    assert_eq!(stage.maximum, None);
    let invalid = descriptor(Some(
        json!({"category": 1, "version": false, "allows_effects": null, "requires_capabilities": "ignored", "stage_bounds": null}),
    ));
    assert_eq!(invalid.category.as_deref(), Some("config"));
    assert_eq!(invalid.version, None);
    assert!(invalid.allows_effects.is_empty());
    assert!(invalid.requires_capabilities.is_empty());
    let stage = invalid.stage_bounds.unwrap();
    assert_eq!(stage.minimum, None);
    assert_eq!(stage.current, None);
    assert_eq!(stage.maximum, None);
}

#[test]
fn all_five_descriptor_drifts_append_in_original_field_order() {
    let source = descriptor(Some(json!({"version": "0.1"})));
    let mut manifest = source.clone();
    manifest.category = Some("language".into());
    manifest.version = None;
    manifest.allows_effects.clear();
    manifest.requires_capabilities.clear();
    manifest.stage_bounds = None;
    let mut diagnostics = Vec::new();
    append_dsl_descriptor_drift_diagnostics(
        &mut diagnostics,
        "demo",
        &source,
        &manifest,
        None,
        (
            std::path::Path::new("main.reml"),
            crate::Span::new(0, 12),
        ),
        &DslEntry::default(),
        &DslExportRef {
            name: "Demo".into(),
            signature: Some(json!({
                "category": "language",
                "version": null,
                "allows_effects": [],
                "requires_capabilities": [],
                "stage_bounds": null,
            })),
        },
    );
    let codes: Vec<_> = diagnostics
        .iter()
        .map(|d| d["code"].as_str().unwrap())
        .collect();
    assert_eq!(
        codes,
        [
            "config.dsl.export.category_mismatch",
            "manifest.dsl.version_mismatch",
            "manifest.dsl.effect_mismatch",
            "manifest.dsl.capability_mismatch",
            "manifest.dsl.stage_mismatch"
        ]
    );
}
