//! Filters streaming parser diagnostics and assembles spans, traces, extensions, audit data, and JSON.
use super::diagnostic_audit::build_audit_metadata;
use super::diagnostic_context::DiagnosticBuildContext;
use super::diagnostic_policy::recoverability_label;
use super::PARSER_FINGERPRINT;
use super::PARSER_NAME;
use super::PARSER_NAMESPACE;
use super::PARSER_ORIGIN;
use super::SCHEMA_VERSION;
use reml_frontend::{
    diagnostic::{
        filter::apply_experimental_stage_policy,
        formatter::{self, FormatterContext},
        json as diag_json, unicode, DiagnosticDomain, FrontendDiagnostic,
    },
    parser::ParserTraceEvent,
    span::Span,
    streaming::TraceFrame,
};
use reml_runtime_core::config::compat::CONFIG_FEATURE_MISMATCH_CODE;
use serde_json::{json, Map, Value};
use uuid::Uuid;
/// Synthetic token label for streaming recovery.
const STREAMING_PLACEHOLDER_TOKEN: &str = "解析継続トークン";
/// Converts parser diagnostics to CLI JSON.
pub(super) fn build_parser_diagnostics(
    diagnostics: &[FrontendDiagnostic],
    trace_events: &[ParserTraceEvent],
    span_trace: &[TraceFrame],
    context: &DiagnosticBuildContext<'_>,
) -> Vec<Value> {
    let args = &context.args;
    let source = context.source;
    let line_index = diag_json::LineIndex::new(source);
    let streaming_enabled = args.stream_config.enabled;
    let has_streaming_recover = streaming_enabled && diagnostics.iter().any(has_recover_note);
    let mut placeholder_emitted = false;
    diagnostics
        .iter()
        .filter_map(|diag| {
            adjust_streaming_diagnostic(
                diag,
                streaming_enabled,
                has_streaming_recover,
                &mut placeholder_emitted,
            )
        })
        .map(|diag| build_parser_diagnostic(diag, trace_events, span_trace, context, &line_index))
        .collect()
}

fn adjust_streaming_diagnostic(
    diag: &FrontendDiagnostic,
    streaming_enabled: bool,
    has_streaming_recover: bool,
    placeholder_emitted: &mut bool,
) -> Option<FrontendDiagnostic> {
    if streaming_enabled && is_streaming_placeholder_lexer(diag) {
        if has_streaming_recover {
            return None;
        }
        if *placeholder_emitted {
            return None;
        }
        *placeholder_emitted = true;
    }

    let mut adjusted = diag.clone();
    if streaming_enabled && has_streaming_recover && has_recover_note(&adjusted) {
        adjusted = adjusted.force_streaming_expected();
    } else if streaming_enabled && adjusted.expected_tokens.is_empty() {
        adjusted = adjusted.ensure_streaming_expected();
    }
    Some(adjusted)
}

fn build_parser_diagnostic(
    diag: FrontendDiagnostic,
    trace_events: &[ParserTraceEvent],
    span_trace: &[TraceFrame],
    context: &DiagnosticBuildContext<'_>,
    line_index: &diag_json::LineIndex,
) -> Value {
    let DiagnosticBuildContext {
        input_path, source, ..
    } = context;
    let timestamp = formatter::current_timestamp();
    let mut diag = diag.clone();
    if diag.domain.is_none() {
        diag.domain = Some(DiagnosticDomain::Parser);
    }
    if diag.span_trace.is_empty() && !span_trace.is_empty() {
        diag.span_trace = span_trace.to_vec();
    }
    diag.set_timestamp(timestamp.clone());
    if !diag.has_primary_span() {
        if let Some(frame) = diag.span_trace.first() {
            diag.set_span(frame.span);
        } else {
            diag.set_span(Span::new(0, 0));
        }
    }
    let recover_extension = diag_json::build_recover_extension(&diag);
    let trace_ids = trace_ids_for_diagnostic(&diag, trace_events);
    let mut extensions = diag.extensions.clone();
    extensions.insert(
        "diagnostic.v2".to_string(),
        json!({ "timestamp": timestamp }),
    );
    if let Some(recover) = recover_extension {
        if !extensions.contains_key("recover") {
            extensions.insert("recover".to_string(), recover);
        }
    }
    append_parser_extensions(&mut diag, &mut extensions, context);
    if !trace_ids.is_empty() {
        extensions.insert("trace_ids".to_string(), json!(trace_ids));
    }

    let domain_label = diag
        .domain
        .as_ref()
        .map(|domain| domain.label().into_owned())
        .unwrap_or_else(|| "parser".to_string());
    let ParserAudit {
        metadata: _metadata,
        formatter_context: _audit_context,
        envelope_metadata: _envelope_metadata,
        payload_metadata,
        audit_object,
    } = prepare_parser_audit(
        &mut diag,
        &mut extensions,
        context,
        &timestamp,
        &domain_label,
    );
    let expected_value = diag_json::build_expected_field(&diag);
    diag.extensions = extensions.clone();
    diag_json::build_frontend_diagnostic(diag_json::FrontendDiagnosticPayload {
        diag: &diag,
        timestamp: &timestamp,
        domain_label: &domain_label,
        line_index,
        input_path,
        source,
        source_version: None,
        extensions,
        audit_metadata: payload_metadata,
        audit: Value::Object(audit_object),
        recoverability: recoverability_label(diag.recoverability),
        expected: expected_value,
        schema_version: SCHEMA_VERSION,
    })
}

fn append_parser_extensions(
    diag: &mut FrontendDiagnostic,
    extensions: &mut Map<String, Value>,
    context: &DiagnosticBuildContext<'_>,
) {
    let DiagnosticBuildContext {
        args,
        runconfig_summary,
        stage_payload,
        ..
    } = context;
    extensions.insert(
        "parse".to_string(),
        json!({
            "parser_id": {
                "namespace": PARSER_NAMESPACE,
                "name": PARSER_NAME,
                "ordinal": 0,
                "origin": PARSER_ORIGIN,
                "fingerprint": PARSER_FINGERPRINT,
            }
        }),
    );
    stage_payload.apply_extensions(extensions);
    if diag.code.as_deref() != Some(CONFIG_FEATURE_MISMATCH_CODE) {
        apply_experimental_stage_policy(diag, extensions, args.ack_experimental_diagnostics);
    }
    extensions.insert("runconfig".to_string(), (*runconfig_summary).clone());
    extensions.insert("cfg".to_string(), args.target_cfg_extension.clone());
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

/// Lists the IDs of `TraceEvent` values that match the diagnostic span.
fn trace_ids_for_diagnostic(
    diagnostic: &FrontendDiagnostic,
    trace_events: &[ParserTraceEvent],
) -> Vec<String> {
    let span = match diagnostic.primary_span() {
        Some(span) => span,
        None => return Vec::new(),
    };
    trace_events
        .iter()
        .filter(|event| spans_overlap(event.span, span))
        .map(|event| event.trace_id.to_string())
        .collect()
}

/// Checks whether two spans overlap.
fn spans_overlap(left: Span, right: Span) -> bool {
    let left_start = left.start.min(left.end);
    let left_end = left.end.max(left.start);
    let right_start = right.start.min(right.end);
    let right_end = right.end.max(right.start);
    left_start < right_end && right_start < left_end
}

/// Checks whether a diagnostic contains a recovery note.
fn has_recover_note(diag: &FrontendDiagnostic) -> bool {
    diag.notes
        .iter()
        .any(|note| note.label == "recover.expected_tokens")
}

/// Checks whether a diagnostic is a streaming placeholder.
fn is_streaming_placeholder_lexer(diag: &FrontendDiagnostic) -> bool {
    (diag.expected_tokens.is_empty()
        || (diag.expected_tokens.len() == 1
            && diag.expected_tokens[0] == STREAMING_PLACEHOLDER_TOKEN))
        && !diag.notes.is_empty()
        && diag.notes.iter().all(|note| note.label == "lexer")
}

/// Returns the original map after finalizing the audit, without cloning it or changing its ownership scope.
struct ParserAudit<'a> {
    metadata: Map<String, Value>,
    formatter_context: FormatterContext<'a>,
    envelope_metadata: Map<String, Value>,
    payload_metadata: Map<String, Value>,
    audit_object: Map<String, Value>,
}
fn prepare_parser_audit<'a>(
    diag: &mut FrontendDiagnostic,
    extensions: &mut Map<String, Value>,
    context: &DiagnosticBuildContext<'a>,
    timestamp: &str,
    domain_label: &str,
) -> ParserAudit<'a> {
    let DiagnosticBuildContext {
        args,
        input_path,
        source,
        run_config,
        runconfig_summary: _,
        flow,
        stage_payload,
    } = context;

    let mut metadata = build_audit_metadata(
        timestamp,
        &args.metadata,
        run_config,
        stage_payload,
        flow,
        domain_label,
    );
    if diag.unicode.is_some() {
        unicode::integrate_unicode_metadata(diag, source, extensions, &mut metadata);
    }
    let context = FormatterContext {
        program_name: args.program_name,
        raw_args: args.raw_args,
        input_path,
        run_id: args.run_id,
        phase: args.phase,
        command: args.command,
    };
    let audit_envelope = formatter::finalize_audit_metadata(
        &mut metadata,
        diag,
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

    ParserAudit {
        metadata,
        formatter_context: context,
        envelope_metadata: audit_envelope.metadata,
        payload_metadata,
        audit_object,
    }
}
