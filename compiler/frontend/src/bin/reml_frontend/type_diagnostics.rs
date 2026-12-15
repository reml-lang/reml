//! Handles type diagnostic recovery, effects, auditing, locations, and JSON serialization.
use super::diagnostic_audit::build_audit_metadata;
use super::diagnostic_context::DiagnosticBuildContext;
use super::diagnostic_policy::recoverability_label;
use super::frontend_phases::CompilationSource;
use super::typeck_observation::apply_residual_audit_metadata;
use super::SCHEMA_VERSION;
use reml_frontend::diagnostic::{
    effects,
    filter::should_downgrade_experimental,
    formatter::{self, FormatterContext},
    json as diag_json, messages, StageAuditPayload,
};
use reml_frontend::{
    effects::diagnostics::EffectDiagnostic,
    error::Recoverability,
    typeck::{
        IteratorStageViolationInfo, TypecheckReport, TypecheckViolation, TypecheckViolationKind,
    },
};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, path::Path};
use uuid::Uuid;
/// Returns the original audit locals to the caller without extra clones so they stay in the diagnostic scope.
struct TypeAudit<'a> {
    metadata: Map<String, Value>,
    formatter_context: FormatterContext<'a>,
    envelope_metadata: Map<String, Value>,
    payload_metadata: Map<String, Value>,
    audit_object: Map<String, Value>,
}
struct DiagnosticPosition {
    primary: Value,
    location: Value,
    fixits: Vec<Value>,
    recoverability: &'static str,
}
struct TypeDiagnosticSource<'a> {
    path: &'a Path,
    text: &'a str,
    lines: diag_json::LineIndex,
}

impl<'a> TypeDiagnosticSource<'a> {
    fn new(path: &'a Path, text: &'a str) -> Self {
        Self {
            path,
            text,
            lines: diag_json::LineIndex::new(text),
        }
    }
}
/// Owned values passed to the final JSON in the same order. Settings and report ownership stays with the caller.
struct DiagnosticPayload {
    expected_value: Value,
    extensions: Map<String, Value>,
    payload_metadata: Map<String, Value>,
    audit_object: Map<String, Value>,
    notes: Vec<Value>,
    secondary: Vec<Value>,
    primary: Value,
    location: Value,
    fixits: Vec<Value>,
    recoverability: &'static str,
    source_sha256: String,
}
struct IteratorLabels<'a> {
    required_label: &'a String,
    actual_label: &'a String,
    capability: &'a String,
}
/// Converts a type-checking violation to CLI JSON.
pub(super) fn build_type_diagnostics(
    report: &TypecheckReport,
    context: &DiagnosticBuildContext<'_>,
    source_set: Option<&CompilationSource<'_>>,
) -> Vec<Value> {
    if report.violations.is_empty() {
        return Vec::new();
    }
    let entry = TypeDiagnosticSource::new(context.input_path, context.source);
    let other_sources = source_set
        .into_iter()
        .flat_map(|source| {
            source
                .additional
                .iter()
                .zip(source.additional_texts)
                .zip(source.source_modules)
                .map(|(((name, _), text), path)| {
                    (name.as_str(), TypeDiagnosticSource::new(path, text))
                })
        })
        .collect::<HashMap<_, _>>();
    report
        .violations
        .iter()
        .enumerate()
        .map(|(index, violation)| {
            let document = report
                .violation_source_module(index)
                .and_then(|module| other_sources.get(module))
                .unwrap_or(&entry);
            build_type_diagnostic(violation, report, context, document, &other_sources, &entry)
        })
        .collect()
}

fn build_type_diagnostic(
    violation: &TypecheckViolation,
    report: &TypecheckReport,
    context: &DiagnosticBuildContext<'_>,
    document: &TypeDiagnosticSource<'_>,
    other_sources: &HashMap<&str, TypeDiagnosticSource<'_>>,
    entry: &TypeDiagnosticSource<'_>,
) -> Value {
    let DiagnosticBuildContext {
        args,
        run_config,
        runconfig_summary,
        flow,
        stage_payload,
        ..
    } = context;
    let timestamp = formatter::current_timestamp();
    let mut extensions = serde_json::Map::new();
    extensions.insert(
        "diagnostic.v2".to_string(),
        json!({
            "timestamp": timestamp,
            "codes": [violation.code],
        }),
    );
    stage_payload.apply_extensions(&mut extensions);
    let expected_value = append_expected_recovery(violation, &mut extensions);
    extensions.insert("runconfig".to_string(), (*runconfig_summary).clone());
    extensions.insert("cfg".to_string(), args.target_cfg_extension.clone());
    append_pattern(violation, &mut extensions);
    let mut severity_label = append_message(violation, &mut extensions);
    let mut metadata = build_audit_metadata(
        &timestamp,
        &args.metadata,
        run_config,
        stage_payload,
        flow,
        violation.domain(),
    );
    append_effect_metadata(
        violation,
        &report.violations,
        stage_payload,
        args.ack_experimental_diagnostics,
        &mut extensions,
        &mut metadata,
        &mut severity_label,
    );
    append_note_extensions(violation, &mut extensions);
    let TypeAudit {
        metadata: _metadata,
        formatter_context: _formatter_context,
        envelope_metadata: _envelope_metadata,
        payload_metadata,
        audit_object,
    } = complete_type_audit(metadata, &mut extensions, context, &timestamp);
    let (notes, secondary) = diagnostic_notes(violation, document, other_sources, entry);
    let DiagnosticPosition {
        primary,
        location,
        fixits,
        recoverability,
    } = diagnostic_position(violation, &document.lines, document.path, document.text);
    let source_sha256 = format!("{:x}", Sha256::digest(document.text.as_bytes()));
    render_diagnostic(
        violation,
        document.path,
        timestamp,
        severity_label,
        DiagnosticPayload {
            expected_value,
            extensions,
            payload_metadata,
            audit_object,
            notes,
            secondary,
            primary,
            location,
            fixits,
            recoverability,
            source_sha256,
        },
    )
}

fn append_expected_recovery(
    violation: &TypecheckViolation,
    extensions: &mut Map<String, Value>,
) -> Value {
    let mut expected_value = Value::Null;
    if let Some(summary) = violation.expected_summary() {
        let payload = diag_json::expected_payload_from_summary(summary);
        expected_value = payload.clone();
        extensions.insert(
            "recover".to_string(),
            diag_json::recover_extension_payload_from_summary(summary),
        );
    }
    if let Some(recover_hint) = violation.recover_hint() {
        let mut recover_payload = match extensions.remove("recover") {
            Some(Value::Object(map)) => map,
            _ => Map::new(),
        };
        if let Some(mode) = recover_hint.mode.as_ref() {
            recover_payload.insert("mode".to_string(), json!(mode));
        }
        if let Some(action) = recover_hint.action.as_ref() {
            recover_payload.insert("action".to_string(), json!(action));
        }
        if let Some(sync) = recover_hint.sync.as_ref() {
            recover_payload.insert("sync".to_string(), json!(sync));
        }
        if let Some(context) = recover_hint.context.as_ref() {
            recover_payload.insert("context".to_string(), json!(context));
        }
        if !recover_payload.is_empty() {
            extensions.insert("recover".to_string(), Value::Object(recover_payload));
        }
    }
    expected_value
}

fn append_pattern(violation: &TypecheckViolation, extensions: &mut Map<String, Value>) {
    let mut pattern_extension = Map::new();
    if let Some(variants) = violation.pattern_missing_variants.as_ref() {
        pattern_extension.insert("missing_variants".to_string(), json!(variants));
    }
    if let Some(ranges) = violation.pattern_missing_ranges.as_ref() {
        pattern_extension.insert("missing_ranges".to_string(), json!(ranges));
    }
    if let Some(range) = violation.pattern_range.as_ref() {
        pattern_extension.insert("range".to_string(), json!(range));
    }
    if !pattern_extension.is_empty() {
        extensions.insert("pattern".to_string(), Value::Object(pattern_extension));
    }
}

fn append_message(
    violation: &TypecheckViolation,
    extensions: &mut Map<String, Value>,
) -> &'static str {
    let severity_label = messages::find_message(violation.code)
        .map(|template| template.severity.as_str())
        .unwrap_or("error");
    if let Some(template) = messages::find_message(violation.code) {
        extensions.insert(
            "diagnostic.message".to_string(),
            json!({
                "code": template.code,
                "title": template.title,
                "message": template.message,
                "severity": template.severity.as_str(),
            }),
        );
    }
    severity_label
}

fn append_effect_metadata(
    violation: &TypecheckViolation,
    violations: &[TypecheckViolation],
    stage_payload: &StageAuditPayload,
    ack: bool,
    extensions: &mut Map<String, Value>,
    metadata: &mut Map<String, Value>,
    severity_label: &mut &str,
) {
    if violation.domain() == "effects" {
        stage_payload.apply_extensions(extensions);
        stage_payload.apply_audit_metadata(metadata);
    }
    if matches!(
        violation.kind,
        TypecheckViolationKind::ExperimentalEffectsFeatureRequired
    ) {
        apply_experimental_effects_feature_metadata(extensions, metadata);
    }
    if !matches!(violation.kind, TypecheckViolationKind::CapabilityAttribute)
        && should_downgrade_experimental(ack, extensions)
    {
        *severity_label = "warning";
    };
    apply_residual_audit_metadata(metadata, violations);
    if let Some(info) = violation.iterator_stage.as_ref() {
        apply_iterator_stage_metadata(extensions, metadata, info);
    }
    if let Some(mismatch) = violation.capability_mismatch.as_ref() {
        EffectDiagnostic::apply_stage_violation(mismatch, extensions, metadata);
    }
}

fn append_note_extensions(violation: &TypecheckViolation, extensions: &mut Map<String, Value>) {
    if let Some(note) = violation
        .notes
        .iter()
        .find(|note| note.trait_requirement.is_some())
    {
        if let Some(requirement) = note.trait_requirement.as_ref() {
            extensions.insert(
                "trait_requirement".to_string(),
                serde_json::to_value(requirement).unwrap_or(Value::Null),
            );
        }
        if let Some(candidates) = note.trait_candidates.as_ref() {
            extensions.insert("trait_candidates".to_string(), json!(candidates));
        }
        if let Some(cause) = note.trait_cause.as_ref() {
            extensions.insert("trait_cause".to_string(), json!(cause));
        }
    }
    for note in &violation.notes {
        if let Some((key, value)) = note.diagnostic_extension.as_ref() {
            match (extensions.get_mut(key), value) {
                (Some(Value::Object(existing)), Value::Object(additional)) => {
                    existing.extend(additional.clone());
                }
                _ => {
                    extensions.insert(key.clone(), value.clone());
                }
            }
        }
    }
}

fn complete_type_audit<'a>(
    mut metadata: Map<String, Value>,
    extensions: &mut Map<String, Value>,
    context: &DiagnosticBuildContext<'a>,
    timestamp: &str,
) -> TypeAudit<'a> {
    let DiagnosticBuildContext {
        args,
        input_path,
        stage_payload,
        ..
    } = context;
    let context = FormatterContext {
        program_name: args.program_name,
        raw_args: args.raw_args,
        input_path,
        run_id: args.run_id,
        phase: args.phase,
        command: args.command,
    };
    let audit_envelope = formatter::complete_audit_metadata(
        &mut metadata,
        timestamp,
        &context,
        stage_payload.primary_capability(),
    );
    let payload_metadata = metadata.clone();
    formatter::propagate_collections_diff_extensions(
        extensions,
        audit_envelope.change_set.as_ref(),
    );
    let mut audit_object = serde_json::Map::new();
    append_audit_object(
        &mut audit_object,
        &payload_metadata,
        audit_envelope.audit_id,
        audit_envelope.change_set,
        audit_envelope.capability,
    );
    TypeAudit {
        metadata,
        formatter_context: context,
        envelope_metadata: audit_envelope.metadata,
        payload_metadata,
        audit_object,
    }
}

fn append_audit_object(
    audit_object: &mut Map<String, Value>,
    payload_metadata: &Map<String, Value>,
    audit_id: Option<Uuid>,
    change_set: Option<Value>,
    capability: Option<String>,
) {
    audit_object.insert(
        "metadata".to_string(),
        Value::Object(payload_metadata.clone()),
    );
    if let Some(audit_id) = audit_id {
        audit_object.insert("audit_id".to_string(), json!(audit_id.to_string()));
    }
    if let Some(change_set) = change_set {
        audit_object.insert("change_set".to_string(), change_set);
    }
    if let Some(capability) = capability {
        audit_object.insert("capability".to_string(), json!(capability));
    }
}

fn diagnostic_notes(
    violation: &TypecheckViolation,
    document: &TypeDiagnosticSource<'_>,
    other_sources: &HashMap<&str, TypeDiagnosticSource<'_>>,
    entry: &TypeDiagnosticSource<'_>,
) -> (Vec<Value>, Vec<Value>) {
    let mut secondary = Vec::new();
    let notes = violation
        .notes
        .iter()
        .map(|note| {
            let source = match note.source_module.as_deref() {
                Some(module) => other_sources.get(module).unwrap_or(entry),
                None => document,
            };
            let location = diag_json::span_to_location_opt(note.span, &source.lines, source.path);
            if let Some(span) = note.span {
                secondary.push(json!({
                    "span": diag_json::span_to_primary_value(Some(span), &source.lines, source.path, source.text),
                    "message": note.message,
                }));
            }
            json!({
                "label": note.label.clone(),
                "message": note.message.clone(),
                "span": location,
                "trait_requirement": note.trait_requirement.clone(),
                "trait_candidates": note.trait_candidates.clone(),
                "trait_cause": note.trait_cause.clone(),
            })
        })
        .collect::<Vec<_>>();
    (notes, secondary)
}

fn diagnostic_position(
    violation: &TypecheckViolation,
    line_index: &diag_json::LineIndex,
    input_path: &Path,
    source: &str,
) -> DiagnosticPosition {
    let primary = diag_json::span_to_primary_value(violation.span, line_index, input_path, source);
    let location = diag_json::span_to_location_opt(violation.span, line_index, input_path);
    let fixits = if matches!(
        violation.kind,
        TypecheckViolationKind::DeprecatedStdlibField
    ) && !location.is_null()
    {
        vec![json!({
            "span": location.clone(),
            "kind": "replace",
            "text": "allow_relative",
        })]
    } else {
        Vec::new()
    };
    let recoverability = if matches!(
        violation.kind,
        TypecheckViolationKind::DeprecatedStdlibField | TypecheckViolationKind::DeprecatedAlias
            | TypecheckViolationKind::PatternVariantBinding
    ) {
        "recoverable"
    } else {
        recoverability_label(Recoverability::Fatal)
    };
    DiagnosticPosition {
        primary,
        location,
        fixits,
        recoverability,
    }
}

fn render_diagnostic(
    violation: &TypecheckViolation,
    input_path: &Path,
    timestamp: String,
    severity_label: &str,
    payload: DiagnosticPayload,
) -> Value {
    let DiagnosticPayload {
        expected_value,
        extensions,
        payload_metadata,
        audit_object,
        notes,
        secondary,
        primary,
        location,
        fixits,
        recoverability,
        source_sha256,
    } = payload;
    json!({
        "schema_version": SCHEMA_VERSION,
        "position_encoding": "utf8-byte",
        "line_base": 1,
        "column_base": 1,
        "end_exclusive": true,
        "source": {
            "path": input_path.to_string_lossy(),
            "sha256": source_sha256,
            "version": Value::Null,
        },
        "timestamp": timestamp,
        "message": violation.message,
        "severity": severity_label,
        "severity_hint": Value::Null,
        "domain": violation.domain(),
        "primary": primary,
        "location": location,
        "extensions": Value::Object(extensions),
        "audit_metadata": Value::Object(payload_metadata),
        "audit": Value::Object(audit_object),
        "notes": notes,
        "secondary": secondary,
        "hints": Value::Array(vec![]),
        "fixits": fixits,
        "recoverability": recoverability,
        "code": violation.code,
        "codes": [violation.code],
        "expected": expected_value,
    })
}

fn apply_iterator_stage_metadata(
    extensions: &mut Map<String, Value>,
    metadata: &mut Map<String, Value>,
    info: &IteratorStageViolationInfo,
) {
    let required_label = info.required.label();
    let actual_label = info.actual.label();
    let capability = info
        .capability
        .clone()
        .unwrap_or_else(|| "iter.unknown".to_string());
    let iterator_entry = json!({
        "stage": {
            "required": required_label,
            "actual": actual_label,
        },
        "capability": capability,
        "kind": info.kind,
        "source": info.source,
    });
    extensions.insert("iterator.stage".to_string(), iterator_entry);

    append_iterator_audit(
        metadata,
        info,
        IteratorLabels {
            required_label: &required_label,
            actual_label: &actual_label,
            capability: &capability,
        },
    );
    append_iterator_effect_audit(
        metadata,
        IteratorLabels {
            required_label: &required_label,
            actual_label: &actual_label,
            capability: &capability,
        },
    );
}

fn append_iterator_audit(
    metadata: &mut Map<String, Value>,
    info: &IteratorStageViolationInfo,
    labels: IteratorLabels<'_>,
) {
    let IteratorLabels {
        required_label,
        actual_label,
        capability,
    } = labels;
    metadata.insert("iterator.stage.required".to_string(), json!(required_label));
    metadata.insert("iterator.stage.actual".to_string(), json!(actual_label));
    metadata.insert(
        "iterator.stage.capability".to_string(),
        json!(capability.clone()),
    );
    metadata.insert("iterator.stage.kind".to_string(), json!(info.kind.clone()));
    metadata.insert(
        "iterator.stage.source".to_string(),
        json!(info.source.clone()),
    );
}

fn append_iterator_effect_audit(metadata: &mut Map<String, Value>, labels: IteratorLabels<'_>) {
    let IteratorLabels {
        required_label,
        actual_label,
        capability,
    } = labels;
    metadata.insert(
        "effect.stage.required".to_string(),
        json!(required_label.clone()),
    );
    metadata.insert(
        "effect.stage.actual".to_string(),
        json!(actual_label.clone()),
    );
    metadata.insert("effect.capability".to_string(), json!(capability.clone()));
    metadata.insert("capability.ids".to_string(), json!([capability.clone()]));
    metadata.insert(
        "effect.required_capabilities".to_string(),
        json!([capability.clone()]),
    );
    metadata.insert(
        "effect.stage.required_capabilities".to_string(),
        json!([{
            "id": capability,
            "stage": required_label,
        }]),
    );
}

fn apply_experimental_effects_feature_metadata(
    extensions: &mut serde_json::Map<String, Value>,
    metadata: &mut serde_json::Map<String, Value>,
) {
    let effects_entry = extensions
        .entry("effects".to_string())
        .or_insert_with(|| Value::Object(serde_json::Map::new()));
    let effects_obj = effects::ensure_object(effects_entry);
    let stage_entry = effects_obj
        .entry("stage".to_string())
        .or_insert_with(|| Value::Object(serde_json::Map::new()));
    let stage_obj = effects::ensure_object(stage_entry);
    stage_obj.insert("required".to_string(), json!("experimental"));
    stage_obj.insert("feature".to_string(), json!("algebraic-effects"));

    extensions.insert("effect.stage.required".to_string(), json!("experimental"));
    extensions.insert("effect.feature".to_string(), json!("algebraic-effects"));
    metadata.insert("effect.stage.required".to_string(), json!("experimental"));
    metadata.insert("effect.feature".to_string(), json!("algebraic-effects"));
}
