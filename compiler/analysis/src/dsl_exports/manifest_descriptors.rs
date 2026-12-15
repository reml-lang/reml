//! Handles manifest descriptor signatures, fallbacks, normalization, five-field comparisons, and diagnostics.
use super::manifest_diagnostics::manifest_diagnostic;
use super::{
    CONFIG_DSL_EXPORT_CAPABILITY_MISMATCH_CODE, CONFIG_DSL_EXPORT_CATEGORY_MISMATCH_CODE,
    CONFIG_DSL_EXPORT_EFFECT_MISMATCH_CODE, CONFIG_DSL_EXPORT_STAGE_MISMATCH_CODE,
    CONFIG_DSL_EXPORT_VERSION_MISMATCH_CODE,
};
use crate::Span;
use reml_contracts::dsl_export::{
    DslExportDeclarationKind as DslExportKind, DslExportDescriptor, DslExportStageBounds,
    DSL_EXPORT_DESCRIPTOR_SCHEMA_VERSION,
};
use reml_runtime_core::config::{CapabilityId, DslEntry, DslExportRef, ProjectStage};
use serde_json::{json, Value};
use std::{collections::BTreeSet, path::Path};

type DescriptorCheck = (&'static str, &'static str, Value, Value);

pub(super) fn manifest_dsl_export_descriptor(
    entry: &DslEntry,
    export: &DslExportRef,
    declaration_kind: DslExportKind,
) -> DslExportDescriptor {
    let signature = export.signature.as_ref();
    let mut descriptor = DslExportDescriptor {
        schema_version: DSL_EXPORT_DESCRIPTOR_SCHEMA_VERSION.to_string(),
        name: export.name.clone(),
        declaration_kind,
        public: true,
        ty: None,
        category: signature_string(signature, "category")
            .or_else(|| entry.kind.explicit_name().map(str::to_string)),
        version: signature_string(signature, "version"),
        allows_effects: signature_effects(signature, entry.expect_effects.as_ref()),
        requires_capabilities: signature_capabilities(signature, &entry.capabilities),
        stage_bounds: signature_stage_bounds(signature, entry.expect_effects_stage.as_ref()),
    };
    descriptor.canonicalize();
    descriptor
}

fn signature_string(signature: Option<&Value>, field: &str) -> Option<String> {
    signature
        .and_then(|value| value.get(field))
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn signature_effects(
    signature: Option<&Value>,
    fallback: Option<&BTreeSet<String>>,
) -> Vec<String> {
    signature
        .and_then(|value| value.get("allows_effects"))
        .map(json_string_list)
        .unwrap_or_else(|| fallback.into_iter().flatten().cloned().collect())
}

fn signature_capabilities(signature: Option<&Value>, fallback: &[CapabilityId]) -> Vec<String> {
    signature
        .and_then(|value| value.get("requires_capabilities"))
        .map(json_string_list)
        .unwrap_or_else(|| {
            fallback
                .iter()
                .map(|capability| capability.0.clone())
                .collect()
        })
}

fn signature_stage_bounds(
    signature: Option<&Value>,
    fallback: Option<&ProjectStage>,
) -> Option<DslExportStageBounds> {
    signature
        .and_then(|value| value.get("stage_bounds"))
        .map(|bounds| DslExportStageBounds {
            minimum: json_stage_value(bounds.get("minimum")),
            current: json_stage_value(bounds.get("current")),
            maximum: json_stage_value(bounds.get("maximum")),
        })
        .or_else(|| {
            fallback.map(|stage| DslExportStageBounds {
                minimum: None,
                current: Some(stage.to_string()),
                maximum: None,
            })
        })
}

fn json_string_list(value: &Value) -> Vec<String> {
    let mut values = value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect::<Vec<_>>();
    values.sort();
    values.dedup();
    values
}

fn json_stage_value(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(|stage| stage.to_ascii_lowercase())
}

pub(super) fn append_dsl_descriptor_drift_diagnostics(
    diagnostics: &mut Vec<Value>,
    dsl_name: &str,
    source: &DslExportDescriptor,
    manifest: &DslExportDescriptor,
    manifest_path: Option<&Path>,
    (source_path, source_span): (&Path, Span),
    entry: &DslEntry,
    export: &DslExportRef,
) {
    let checks = descriptor_checks(source, manifest);
    for (code, field, actual, expected) in checks {
        let signature_has_field = export
            .signature
            .as_ref()
            .is_some_and(|signature| signature.get(field).is_some());
        let has_condition = signature_has_field
            || (field == "allows_effects" && entry.expect_effects.is_some())
            || (field == "stage_bounds" && entry.expect_effects_stage.is_some());
        let entry_drift = if field == "allows_effects" {
            entry.expect_effects.as_ref().and_then(|effects| {
                let mut effects = effects.iter().cloned().collect();
                reml_analysis_model::effect_row::canonicalize_effect_row(&mut effects);
                (effects != source.allows_effects).then(|| json!(effects))
            })
        } else {
            None
        };
        if (has_condition && actual != expected) || entry_drift.is_some() {
            let key_path = if signature_has_field && entry_drift.is_none() {
                vec![
                    "dsl",
                    dsl_name,
                    "exports",
                    export.name.as_str(),
                    "signature",
                    field,
                ]
            } else {
                let entry_field = match field {
                    "allows_effects" => "expect_effects",
                    "requires_capabilities" => "capabilities",
                    "stage_bounds" => "expect_effects_stage",
                    "category" => "kind",
                    _ => "exports",
                };
                vec!["dsl", dsl_name, entry_field]
            };
            let expected = entry_drift.unwrap_or(expected);
            let mut diagnostic = manifest_diagnostic(
                code,
                format!(
                    "DSL `{dsl_name}` の公開入口 `{}` で `{field}` が一致しません。マニフェストは {expected} を要求し、ソースは {actual} を宣言しています。",
                    source.name
                ),
                manifest_path,
                &key_path,
                vec![format!("source: {actual}"), format!("manifest: {expected}")],
            );
            diagnostic.extensions.insert(
                "manifest.comparison".into(),
                json!({
                    "field": field,
                    "expected": expected,
                    "actual": actual,
                }),
            );
            diagnostic.extensions.insert(
                "manifest.source_declaration".into(),
                json!({
                    "path": source_path,
                    "span": source_span,
                    "export": export.name,
                    "field": field,
                }),
            );
            diagnostics.push(diagnostic.into_json());
        }
    }
}

fn descriptor_checks(
    source: &DslExportDescriptor,
    manifest: &DslExportDescriptor,
) -> [DescriptorCheck; 5] {
    [
        (
            CONFIG_DSL_EXPORT_CATEGORY_MISMATCH_CODE,
            "category",
            json!(source.category),
            json!(manifest.category),
        ),
        (
            CONFIG_DSL_EXPORT_VERSION_MISMATCH_CODE,
            "version",
            json!(source.version),
            json!(manifest.version),
        ),
        (
            CONFIG_DSL_EXPORT_EFFECT_MISMATCH_CODE,
            "allows_effects",
            json!(source.allows_effects),
            json!(manifest.allows_effects),
        ),
        (
            CONFIG_DSL_EXPORT_CAPABILITY_MISMATCH_CODE,
            "requires_capabilities",
            json!(source.requires_capabilities),
            json!(manifest.requires_capabilities),
        ),
        (
            CONFIG_DSL_EXPORT_STAGE_MISMATCH_CODE,
            "stage_bounds",
            json!(source.stage_bounds),
            json!(manifest.stage_bounds),
        ),
    ]
}
