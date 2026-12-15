//! Shared diagnostic audit fields, projections of `RunConfig`, stream settings, and observations.
use super::runconfig_metadata::build_runconfig_top_level;
use super::runconfig_metadata::left_recursion_label;
use super::runconfig_metadata::MetadataInput;
use super::stream_settings::StreamSettings;
use super::PARSER_FINGERPRINT;
use super::PARSER_NAME;
use super::PARSER_NAMESPACE;
use super::PARSER_ORIGIN;
use super::SCHEMA_VERSION;
use reml_frontend::{
    diagnostic::{formatter, StageAuditPayload},
    parser::RunConfig,
    streaming::{StreamFlowConfig, StreamFlowMetrics, StreamFlowState},
};
use serde_json::{json, Map, Value};
fn append_lex_projection(metadata: &mut Map<String, Value>, lex: &Value) {
    metadata.insert("parser.runconfig.extensions.lex".to_string(), lex.clone());
    if let Some(profile) = lex.get("profile") {
        metadata.insert(
            "parser.runconfig.extensions.lex.profile".to_string(),
            profile.clone(),
        );
    }
    if let Some(identifier_profile) = lex.get("identifier_profile") {
        metadata.insert(
            "parser.runconfig.extensions.lex.identifier_profile".to_string(),
            identifier_profile.clone(),
        );
    }
}

fn append_recover_projection(metadata: &mut Map<String, Value>, recover: &Value) {
    metadata.insert(
        "parser.runconfig.extensions.recover".to_string(),
        recover.clone(),
    );
    if let Some(notes) = recover.get("notes") {
        metadata.insert(
            "parser.runconfig.extensions.recover.notes".to_string(),
            notes.clone(),
        );
    }
    if let Some(tokens) = recover.get("sync_tokens") {
        metadata.insert(
            "parser.runconfig.extensions.recover.sync_tokens".to_string(),
            tokens.clone(),
        );
    }
}

fn append_stream_projection(metadata: &mut Map<String, Value>, stream: &Value) {
    metadata.insert(
        "parser.runconfig.extensions.stream".to_string(),
        stream.clone(),
    );
    if let Some(checkpoint) = stream.get("checkpoint") {
        metadata.insert(
            "parser.runconfig.extensions.stream.checkpoint".to_string(),
            checkpoint.clone(),
        );
    }
    if let Some(resume_hint) = stream.get("resume_hint") {
        metadata.insert(
            "parser.runconfig.extensions.stream.resume_hint".to_string(),
            resume_hint.clone(),
        );
    }
    if let Some(min_bytes) = stream.get("demand_min_bytes") {
        metadata.insert(
            "parser.runconfig.extensions.stream.demand_min_bytes".to_string(),
            min_bytes.clone(),
        );
    }
    if let Some(pref_bytes) = stream.get("demand_preferred_bytes") {
        metadata.insert(
            "parser.runconfig.extensions.stream.demand_preferred_bytes".to_string(),
            pref_bytes.clone(),
        );
    }
    if let Some(chunk) = stream.get("chunk_size") {
        metadata.insert(
            "parser.runconfig.extensions.stream.chunk_size".to_string(),
            chunk.clone(),
        );
    }
    if let Some(flow) = stream.get("flow") {
        append_stream_flow_projection(metadata, flow);
    }
}

fn append_config_projection(metadata: &mut Map<String, Value>, config_extension: &Value) {
    metadata.insert(
        "parser.runconfig.extensions.config".to_string(),
        config_extension.clone(),
    );
    if let Some(path) = config_extension.get("path") {
        metadata.insert(
            "parser.runconfig.extensions.config.path".to_string(),
            path.clone(),
        );
    }
    if let Some(source) = config_extension.get("source") {
        metadata.insert(
            "parser.runconfig.extensions.config.source".to_string(),
            source.clone(),
        );
    }
}

fn append_stream_flow_projection(metadata: &mut Map<String, Value>, flow: &Value) {
    if let Some(policy) = flow.get("policy") {
        metadata.insert(
            "parser.runconfig.extensions.stream.flow.policy".to_string(),
            policy.clone(),
        );
    }
    if let Some(backpressure) = flow.get("backpressure") {
        if let Some(max_lag) = backpressure.get("max_lag_bytes") {
            metadata.insert(
                "parser.runconfig.extensions.stream.flow.backpressure.max_lag_bytes".to_string(),
                max_lag.clone(),
            );
        }
    }
}

fn append_runconfig_projection(metadata: &mut Map<String, Value>, runconfig_value: &Value) {
    if let Some(extensions) = runconfig_value
        .get("extensions")
        .and_then(|value| value.as_object())
    {
        if let Some(lex) = extensions.get("lex") {
            append_lex_projection(metadata, lex);
        }
        if let Some(recover) = extensions.get("recover") {
            append_recover_projection(metadata, recover);
        }
        if let Some(stream) = extensions.get("stream") {
            append_stream_projection(metadata, stream);
        }
        if let Some(config_extension) = extensions.get("config") {
            append_config_projection(metadata, config_extension);
        }
    }
}

fn append_parser_identity(metadata: &mut Map<String, Value>, domain: &str, timestamp: &str) {
    metadata.insert("event.domain".to_string(), json!(domain));
    metadata.insert("event.kind".to_string(), json!("diagnostic"));
    metadata.insert("schema.version".to_string(), json!(SCHEMA_VERSION));
    metadata.insert("parser.rule.namespace".to_string(), json!(PARSER_NAMESPACE));
    metadata.insert("parser.rule.name".to_string(), json!(PARSER_NAME));
    metadata.insert("parser.rule.ordinal".to_string(), json!(0));
    metadata.insert("parser.rule.origin".to_string(), json!(PARSER_ORIGIN));
    metadata.insert(
        "parser.rule.fingerprint".to_string(),
        json!(PARSER_FINGERPRINT),
    );
    metadata.insert("namespace".to_string(), json!(PARSER_NAMESPACE));
    metadata.insert("name".to_string(), json!(PARSER_NAME));
    metadata.insert("origin".to_string(), json!(PARSER_ORIGIN));
    metadata.insert("fingerprint".to_string(), json!(PARSER_FINGERPRINT));
    metadata.insert(
        "audit.policy.version".to_string(),
        json!(formatter::AUDIT_POLICY_VERSION),
    );
    metadata.insert("audit.channel".to_string(), json!("cli"));
    metadata.insert("audit.timestamp".to_string(), json!(timestamp));
}

fn append_parser_switches(
    metadata: &mut Map<String, Value>,
    run_config: &RunConfig,
    experimental_effects: bool,
) {
    metadata.insert(
        "parser.runconfig.switches.packrat".to_string(),
        json!(run_config.packrat),
    );
    metadata.insert(
        "parser.runconfig.switches.left_recursion".to_string(),
        json!(left_recursion_label(run_config.left_recursion)),
    );
    metadata.insert(
        "parser.runconfig.switches.trace".to_string(),
        json!(run_config.trace),
    );
    metadata.insert(
        "parser.runconfig.switches.merge_warnings".to_string(),
        json!(run_config.merge_warnings),
    );
    metadata.insert(
        "parser.runconfig.switches.allow_top_level_expr".to_string(),
        json!(run_config.allow_top_level_expr),
    );
    metadata.insert(
        "parser.runconfig.switches.ack_experimental_diagnostics".to_string(),
        json!(run_config.ack_experimental_diagnostics),
    );
    metadata.insert(
        "parser.runconfig.switches.require_eof".to_string(),
        json!(run_config.require_eof),
    );
    metadata.insert(
        "parser.runconfig.switches.legacy_result".to_string(),
        json!(run_config.legacy_result),
    );
    metadata.insert(
        "parser.runconfig.switches.experimental_effects".to_string(),
        json!(experimental_effects),
    );
}

fn append_stream_settings(metadata: &mut Map<String, Value>, stream_config: &StreamSettings) {
    metadata.insert(
        "parser.runconfig.extensions.stream.enabled".to_string(),
        json!(stream_config.enabled),
    );
    metadata.insert(
        "parser.stream.resume_hint".to_string(),
        json!(stream_config
            .resume_hint
            .clone()
            .unwrap_or_else(|| "unspecified".to_string())),
    );
    metadata.insert(
        "parser.stream.demand_min_bytes".to_string(),
        json!(stream_config.demand_min_bytes.unwrap_or(0)),
    );
    metadata.insert(
        "parser.stream.demand_preferred_bytes".to_string(),
        json!(stream_config.demand_preferred_bytes.unwrap_or(0)),
    );
    metadata.insert(
        "parser.stream.flow_policy".to_string(),
        json!(stream_config
            .flow_policy
            .clone()
            .unwrap_or_else(|| "auto".to_string())),
    );
    metadata.insert(
        "parser.stream.flow_max_lag".to_string(),
        json!(stream_config.flow_max_lag.unwrap_or(0)),
    );
    metadata.insert(
        "parser.stream.checkpoint".to_string(),
        json!(stream_config
            .checkpoint
            .clone()
            .unwrap_or_else(|| "unspecified".to_string())),
    );
}

fn append_stream_metrics(
    metadata: &mut Map<String, Value>,
    packrat: bool,
    flow_metrics: &StreamFlowMetrics,
    flow_config: Option<&StreamFlowConfig>,
) {
    let packrat_enabled = flow_config
        .map(|cfg| cfg.packrat_enabled)
        .unwrap_or(packrat);
    metadata.insert(
        "parser.stream.packrat_enabled".to_string(),
        json!(packrat_enabled),
    );
    metadata.insert(
        "parser.stream.flow.checkpoints_closed".to_string(),
        json!(flow_metrics.checkpoints_closed),
    );
    if let Some(config) = flow_config {
        metadata.insert(
            "parser.stream.flow.enabled".to_string(),
            json!(config.enabled),
        );
        if let Some(resume_hint) = config.resume_hint.as_ref() {
            metadata.insert(
                "parser.stream.flow.resume_source".to_string(),
                json!(resume_hint),
            );
        }
    }
}

pub(super) fn build_audit_metadata(
    timestamp: &str,
    input: &MetadataInput<'_>,
    run_config: &RunConfig,
    stage_payload: &StageAuditPayload,
    flow: &StreamFlowState,
    domain: &str,
) -> Map<String, Value> {
    let mut metadata = serde_json::Map::new();
    append_parser_identity(&mut metadata, domain, timestamp);
    append_parser_switches(&mut metadata, run_config, input.experimental_effects);
    let runconfig_value = build_runconfig_top_level(run_config, input, flow);
    metadata.insert("parser.runconfig".to_string(), runconfig_value.clone());
    append_runconfig_projection(&mut metadata, &runconfig_value);
    append_stream_settings(&mut metadata, input.stream);
    let flow_metrics = flow.metrics();
    let flow_config = flow.config();
    append_stream_metrics(
        &mut metadata,
        run_config.packrat,
        &flow_metrics,
        flow_config.as_ref(),
    );
    stage_payload.apply_audit_metadata(&mut metadata);
    metadata
}
