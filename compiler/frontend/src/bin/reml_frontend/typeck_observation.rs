//! Type-checking observability artifacts for borrowed metrics, residual effects, and implementation registry state and order.
use reml_frontend::{
    diagnostic::{effects, StageAuditPayload},
    semantics::typed,
    span::Span,
    typeck::{TypecheckMetrics, TypecheckViolation, TypecheckViolationKind, TypedFunctionSummary},
};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
#[derive(Serialize)]
/// Type-checking metrics output payload.
pub(super) struct TypecheckMetricsPayload<'a> {
    metrics: &'a TypecheckMetrics,
    typed_functions: &'a [TypedFunctionSummary],
    extensions: Map<String, Value>,
    audit_metadata: Map<String, Value>,
}

impl<'a> TypecheckMetricsPayload<'a> {
    /// Builds the metrics output from a `TypecheckReport`.
    pub(super) fn new(
        metrics: &'a TypecheckMetrics,
        typed_functions: &'a [TypedFunctionSummary],
        violations: &[TypecheckViolation],
        stage_payload: &StageAuditPayload,
    ) -> Self {
        let mut extensions = Map::new();
        stage_payload.apply_extensions(&mut extensions);
        apply_residual_extension(&mut extensions, violations);
        let mut audit_metadata = Map::new();
        stage_payload.apply_audit_metadata(&mut audit_metadata);
        apply_residual_audit_metadata(&mut audit_metadata, violations);
        Self {
            metrics,
            typed_functions,
            extensions,
            audit_metadata,
        }
    }
}

/// Records residual effect leaks in the extension data.
fn apply_residual_extension(
    extensions: &mut Map<String, Value>,
    violations: &[TypecheckViolation],
) {
    let residuals = collect_residual_leaks(violations);
    if residuals.is_empty() {
        return;
    }
    let effects_entry = extensions
        .entry("effects".to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    let effects_obj = effects::ensure_object(effects_entry);
    effects_obj.insert(
        "residual".to_string(),
        json!({
            "leaks": residuals,
            "count": residuals.len(),
        }),
    );
}

/// Records residual effect leaks in audit metadata.
pub(super) fn apply_residual_audit_metadata(
    metadata: &mut Map<String, Value>,
    violations: &[TypecheckViolation],
) {
    let residuals = collect_residual_leaks(violations);
    if residuals.is_empty() {
        return;
    }
    metadata.insert(
        "effects.residual".to_string(),
        json!({
            "leaks": residuals,
            "count": residuals.len(),
        }),
    );
}

/// Collects capabilities associated with residual leaks.
fn collect_residual_leaks(violations: &[TypecheckViolation]) -> Vec<String> {
    violations
        .iter()
        .filter_map(|violation| match violation.kind {
            TypecheckViolationKind::ResidualLeak => Some(
                violation
                    .capability
                    .clone()
                    .unwrap_or_else(|| "unknown".to_string()),
            ),
            _ => None,
        })
        .collect()
}

#[derive(Clone, Serialize)]
/// One entry in the implementation registry.
struct ImplRegistryEntry {
    index: usize,
    impl_id: String,
    span: Span,
    requirements: Vec<String>,
    ty: String,
    functions: Vec<String>,
}

#[derive(Clone, Serialize)]
/// JSON output format for the implementation registry.
pub(super) struct ImplRegistryFile {
    schema_version: &'static str,
    frontend: &'static str,
    run_label: Option<String>,
    case_label: Option<String>,
    used_impls: Vec<String>,
    entries: Vec<ImplRegistryEntry>,
}

/// Builds the implementation registry JSON payload.
pub(super) fn build_impl_registry_payload(
    module: &typed::TypedModule,
    used_impls: &[String],
    run_label: Option<&str>,
    case_label: Option<&str>,
) -> ImplRegistryFile {
    let owners = collect_registry_owners(&module.functions);
    let entries = build_registry_entries(&module.dict_refs, &owners);
    ImplRegistryFile {
        schema_version: "w3-typeck-impl-registry/0.1",
        frontend: "rust",
        run_label: run_label.map(|value| value.to_string()),
        case_label: case_label.map(|value| value.to_string()),
        used_impls: used_impls.to_vec(),
        entries,
    }
}

fn collect_registry_owners(
    functions: &[typed::TypedFunction],
) -> HashMap<typed::DictRefId, Vec<String>> {
    let mut owners: HashMap<typed::DictRefId, Vec<String>> = HashMap::new();
    for function in functions {
        for &dict_ref_id in &function.dict_ref_ids {
            owners
                .entry(dict_ref_id)
                .or_default()
                .push(function.name.clone());
        }
    }
    owners
}
fn build_registry_entries(
    dict_refs: &[typed::DictRef],
    owners: &HashMap<typed::DictRefId, Vec<String>>,
) -> Vec<ImplRegistryEntry> {
    dict_refs
        .iter()
        .enumerate()
        .map(|(index, dict_ref)| ImplRegistryEntry {
            index,
            impl_id: dict_ref.impl_id.clone(),
            span: dict_ref.span,
            requirements: dict_ref.requirements.clone(),
            ty: dict_ref.ty.clone(),
            functions: owners.get(&index).cloned().unwrap_or_else(Vec::new),
        })
        .collect()
}

#[cfg(test)]
#[path = "typeck_observation_tests.rs"]
mod tests;
