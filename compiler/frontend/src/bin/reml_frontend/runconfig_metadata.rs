//! Builds diagnostic and audit representations of `RunConfig` and stream settings metadata.
use super::stream_settings::StreamSettings;
use reml_frontend::{
    diagnostic::filter::{AuditPolicy, DiagnosticFilter},
    lexer::IdentifierProfile,
    parser::{LeftRecursionMode, RunConfig},
    streaming::{StreamFlowMetrics, StreamFlowState},
    typeck::{RuntimeCapability, TypeRowMode},
};
use serde_json::{json, Map, Value};
use std::path::Path;

pub(super) struct MetadataInput<'a> {
    pub(super) stream: &'a StreamSettings,
    pub(super) experimental_effects: bool,
    pub(super) type_row_mode: TypeRowMode,
    pub(super) runtime_capabilities: &'a [RuntimeCapability],
    pub(super) config_path: Option<&'a Path>,
    pub(super) diagnostic_filter: Option<&'a DiagnosticFilter>,
    pub(super) audit_policy: Option<&'a AuditPolicy>,
}

pub(super) fn build_runconfig_summary(
    run_config: &RunConfig,
    input: &MetadataInput<'_>,
    flow: &StreamFlowState,
) -> Value {
    let flow_metrics = flow.metrics();
    let lex_extension = lex_extension_payload(run_config);
    let mut extensions = Map::new();
    insert_parser_extensions(
        run_config,
        input,
        &flow_metrics,
        &lex_extension,
        &mut extensions,
    );
    extensions.insert(
        "config".to_string(),
        build_config_extension(run_config, input),
    );
    insert_summary_policies(input, &mut extensions);
    insert_target_extensions(run_config, &mut extensions);
    summary_record(run_config, input, extensions)
}

pub(super) fn build_runconfig_top_level(
    run_config: &RunConfig,
    input: &MetadataInput<'_>,
    flow: &StreamFlowState,
) -> Value {
    let flow_metrics = flow.metrics();
    let lex_extension = lex_extension_payload(run_config);
    let mut extensions = Map::new();
    insert_parser_extensions(
        run_config,
        input,
        &flow_metrics,
        &lex_extension,
        &mut extensions,
    );
    extensions.insert(
        "effects".to_string(),
        json!({
            "type_row_mode": type_row_mode_label(input.type_row_mode),
        }),
    );
    extensions.insert(
        "config".to_string(),
        build_config_extension(run_config, input),
    );
    insert_target_extensions(run_config, &mut extensions);
    audit_record(run_config, input, extensions)
}

fn lex_extension_payload(run_config: &RunConfig) -> Value {
    run_config.extension("lex").cloned().unwrap_or_else(|| {
        json!({
            "profile": "strict_json",
            "identifier_profile": IdentifierProfile::Unicode.as_str(),
        })
    })
}

fn build_config_extension(run_config: &RunConfig, input: &MetadataInput<'_>) -> Value {
    let mut config = serde_json::Map::new();
    insert_config_switches(run_config, input.experimental_effects, &mut config);
    insert_config_policies(input, &mut config);
    insert_config_compatibility(run_config, &mut config);
    Value::Object(config)
}

pub(super) fn build_stream_extension(
    stream: &StreamSettings,
    flow: &StreamFlowMetrics,
    packrat_enabled: bool,
) -> Value {
    let mut payload = stream_config_payload(stream, packrat_enabled);
    let flow_policy = stream
        .flow_policy
        .clone()
        .unwrap_or_else(|| "auto".to_string());
    let flow_max_lag = stream.flow_max_lag.unwrap_or(0);
    payload.insert(
        "flow".to_string(),
        flow_statistics(&flow_policy, flow_max_lag, flow),
    );
    Value::Object(payload)
}

fn stream_config_payload(stream: &StreamSettings, packrat_enabled: bool) -> Map<String, Value> {
    let mut payload = Map::new();
    payload.insert("enabled".to_string(), json!(stream.enabled));
    payload.insert("packrat_enabled".to_string(), json!(packrat_enabled));
    insert_stream_checkpoint(stream, &mut payload);
    insert_stream_demand(stream, &mut payload);
    insert_stream_flow(stream, &mut payload);
    payload
}

pub(super) fn merge_stream_extension(
    existing: Option<&Value>,
    stream: &StreamSettings,
    packrat_enabled: bool,
) -> Value {
    let mut payload = existing
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default();
    for (key, value) in stream_config_payload(stream, packrat_enabled) {
        payload.insert(key, value);
    }
    Value::Object(payload)
}

pub(super) fn left_recursion_label(mode: LeftRecursionMode) -> &'static str {
    match mode {
        LeftRecursionMode::Off => "off",
        LeftRecursionMode::On => "on",
        LeftRecursionMode::Auto => "auto",
    }
}

fn type_row_mode_label(mode: TypeRowMode) -> &'static str {
    match mode {
        TypeRowMode::MetadataOnly => "ty-metadata-only",
        TypeRowMode::DualWrite => "ty-dual-write",
        TypeRowMode::Integrated => "ty-integrated",
    }
}

fn insert_parser_extensions(
    run_config: &RunConfig,
    input: &MetadataInput<'_>,
    flow_metrics: &StreamFlowMetrics,
    lex_extension: &Value,
    extensions: &mut Map<String, Value>,
) {
    extensions.insert("lex".to_string(), lex_extension.clone());
    extensions.insert(
        "recover".to_string(),
        json!({ "sync_tokens": [], "notes": false }),
    );
    extensions.insert(
        "stream".to_string(),
        build_stream_extension(input.stream, flow_metrics, run_config.packrat),
    );
}

fn summary_record(
    run_config: &RunConfig,
    input: &MetadataInput<'_>,
    extensions: Map<String, Value>,
) -> Value {
    json!({
        "packrat": run_config.packrat,
        "left_recursion": left_recursion_label(run_config.left_recursion),
        "trace": run_config.trace,
        "merge_warnings": run_config.merge_warnings,
        "allow_top_level_expr": run_config.allow_top_level_expr,
        "ack_experimental_diagnostics": run_config.ack_experimental_diagnostics,
        "require_eof": run_config.require_eof,
        "legacy_result": run_config.legacy_result,
        "experimental_effects": input.experimental_effects,
        "extensions": Value::Object(extensions),
    })
}

fn audit_record(
    run_config: &RunConfig,
    input: &MetadataInput<'_>,
    extensions: Map<String, Value>,
) -> Value {
    json!({
        "switches": {
            "packrat": run_config.packrat,
            "left_recursion": left_recursion_label(run_config.left_recursion),
            "trace": run_config.trace,
            "merge_warnings": run_config.merge_warnings,
            "allow_top_level_expr": run_config.allow_top_level_expr,
            "ack_experimental_diagnostics": run_config.ack_experimental_diagnostics,
            "require_eof": run_config.require_eof,
            "legacy_result": run_config.legacy_result,
            "experimental_effects": input.experimental_effects,
        },
        "extensions": Value::Object(extensions),
        "runtime_capabilities": input
            .runtime_capabilities
            .iter()
            .map(|cap| cap.to_string())
            .collect::<Vec<_>>(),
    })
}

fn insert_target_extensions(run_config: &RunConfig, extensions: &mut Map<String, Value>) {
    if let Some(target_extension) = run_config.extension("target") {
        extensions.insert("target".to_string(), target_extension.clone());
    }
    for key in ["cfg", "cfg_provenance"] {
        if let Some(extension) = run_config.extension(key) {
            extensions.insert(key.to_string(), extension.clone());
        }
    }
}

fn insert_summary_policies(input: &MetadataInput<'_>, extensions: &mut Map<String, Value>) {
    if let Some(filter) = input.diagnostic_filter {
        extensions.insert(
            "diagnostics".to_string(),
            json!({ "filter": filter.to_value() }),
        );
    }
    if let Some(policy) = input.audit_policy {
        extensions.insert("audit".to_string(), json!({ "policy": policy.to_value() }));
    }
}

fn insert_config_switches(
    run_config: &RunConfig,
    experimental_effects: bool,
    config: &mut Map<String, Value>,
) {
    config.insert("source".to_string(), json!("cli"));
    config.insert("packrat".to_string(), json!(run_config.packrat));
    config.insert(
        "left_recursion".to_string(),
        json!(left_recursion_label(run_config.left_recursion)),
    );
    config.insert("trace".to_string(), json!(run_config.trace));
    config.insert(
        "merge_warnings".to_string(),
        json!(run_config.merge_warnings),
    );
    config.insert(
        "allow_top_level_expr".to_string(),
        json!(run_config.allow_top_level_expr),
    );
    config.insert(
        "ack_experimental_diagnostics".to_string(),
        json!(run_config.ack_experimental_diagnostics),
    );
    config.insert("require_eof".to_string(), json!(run_config.require_eof));
    config.insert("legacy_result".to_string(), json!(run_config.legacy_result));
    config.insert(
        "experimental_effects".to_string(),
        json!(experimental_effects),
    );
}

fn insert_config_policies(input: &MetadataInput<'_>, config: &mut Map<String, Value>) {
    if let Some(filter) = input.diagnostic_filter {
        config.insert("diagnostic_filter".to_string(), filter.to_value());
    }
    if let Some(policy) = input.audit_policy {
        config.insert("audit_policy".to_string(), policy.to_value());
    }
    if let Some(path) = input.config_path {
        config.insert("path".to_string(), json!(path.display().to_string()));
    }
}

fn insert_config_compatibility(run_config: &RunConfig, config: &mut Map<String, Value>) {
    if let Some(resolved) = run_config.config_compat() {
        config.insert(
            "compatibility_source".to_string(),
            json!(resolved.source.as_str()),
        );
        config.insert("compatibility_sources".into(), json!(resolved.sources));
        config.insert(
            "features".into(),
            json!(resolved.compatibility.feature_guard),
        );
        if let Some(label) = &resolved.profile_label {
            config.insert("compatibility_profile".to_string(), json!(label));
        }
        if let Ok(value) = serde_json::to_value(&resolved.compatibility) {
            config.insert("compatibility".to_string(), value);
        }
    }
}

fn insert_stream_checkpoint(stream: &StreamSettings, payload: &mut Map<String, Value>) {
    payload.insert(
        "checkpoint".to_string(),
        json!(stream
            .checkpoint
            .clone()
            .unwrap_or_else(|| "unspecified".to_string())),
    );
    payload.insert(
        "resume_hint".to_string(),
        json!(stream
            .resume_hint
            .clone()
            .unwrap_or_else(|| "unspecified".to_string())),
    );
}

fn insert_stream_demand(stream: &StreamSettings, payload: &mut Map<String, Value>) {
    payload.insert(
        "demand_min_bytes".to_string(),
        json!(stream.demand_min_bytes.unwrap_or(0)),
    );
    payload.insert(
        "demand_preferred_bytes".to_string(),
        json!(stream.demand_preferred_bytes.unwrap_or(0)),
    );
    payload.insert(
        "chunk_size".to_string(),
        json!(stream.chunk_size.unwrap_or(0)),
    );
}

fn insert_stream_flow(stream: &StreamSettings, payload: &mut Map<String, Value>) {
    payload.insert(
        "flow_policy".to_string(),
        json!(stream
            .flow_policy
            .clone()
            .unwrap_or_else(|| "auto".to_string())),
    );
    payload.insert(
        "flow_max_lag".to_string(),
        json!(stream.flow_max_lag.unwrap_or(0)),
    );
}

fn flow_statistics(flow_policy: &str, flow_max_lag: u64, flow: &StreamFlowMetrics) -> Value {
    json!({
        "policy": flow_policy,
        "backpressure": {
            "max_lag_bytes": flow_max_lag,
        },
        "checkpoints_closed": flow.checkpoints_closed,
        "await_count": flow.await_count,
        "resume_count": flow.resume_count,
        "backpressure_count": flow.backpressure_count,
    })
}

#[cfg(test)]
#[path = "runconfig_metadata_tests.rs"]
mod tests;
