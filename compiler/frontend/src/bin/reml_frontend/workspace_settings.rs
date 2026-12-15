//! Loads workspace settings and applies each setting using only the state it needs to update.
use super::capability_settings::extend_capabilities;
use super::configuration_values::merge_extension;
use super::run_settings::RunSettings;
use super::stream_settings::StreamSettings;
use reml_frontend::diagnostic::filter::AuditPolicy;
use reml_frontend::diagnostic::filter::DiagnosticFilter;
use reml_frontend::lexer::IdentifierProfile;
use reml_frontend::parser::LeftRecursionMode;
use reml_frontend::typeck::RuntimeCapability;
use reml_frontend::typeck::TypeRowMode;
use reml_runtime::text::LocaleId;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::str::FromStr;

/// Loads additional configuration JSON and applies it to `RunConfig` and `StreamSettings`.
pub(super) struct WorkspaceConfigApply<'a> {
    pub(super) path: &'a Path,
    pub(super) run_config: &'a mut RunSettings,
    pub(super) stream_config: &'a mut StreamSettings,
    pub(super) runtime_capabilities: &'a mut Vec<RuntimeCapability>,
    pub(super) row_mode: &'a mut Option<TypeRowMode>,
    pub(super) emit_typeck_debug: &'a mut Option<PathBuf>,
    pub(super) trace_overridden: bool,
    pub(super) merge_overridden: bool,
    pub(super) diagnostic_filter_overridden: bool,
    pub(super) audit_policy_overridden: bool,
    pub(super) allow_top_level_expr_overridden: bool,
}

pub(super) fn apply_workspace_config(input: WorkspaceConfigApply<'_>) -> Result<(), String> {
    let WorkspaceConfigApply {
        path,
        run_config,
        stream_config,
        runtime_capabilities,
        row_mode,
        emit_typeck_debug,
        trace_overridden,
        merge_overridden,
        diagnostic_filter_overridden,
        audit_policy_overridden,
        allow_top_level_expr_overridden,
    } = input;
    let raw = std::fs::read_to_string(path)
        .map_err(|err| format!("{} の読み込みに失敗しました: {err}", path.display()))?;
    let value: Value = serde_json::from_str(&raw)
        .map_err(|err| format!("{} を JSON として解析できません: {err}", path.display()))?;

    if let Some(parser) = value.get("parser") {
        apply_parser_scalars(
            parser,
            run_config,
            trace_overridden,
            merge_overridden,
            allow_top_level_expr_overridden,
        );
        apply_stream_settings(parser, stream_config);

        apply_lex_settings(parser, run_config);
    }

    apply_diagnostic_policies(
        &value,
        run_config,
        diagnostic_filter_overridden,
        audit_policy_overridden,
    );
    apply_effect_settings(&value, run_config, row_mode, runtime_capabilities);
    if let Some(list) = value.get("runtime_capabilities") {
        extend_capabilities(runtime_capabilities, list);
    }

    resolve_debug_destination(&value, path, emit_typeck_debug);
    Ok(())
}

fn apply_parser_scalars(
    parser: &Value,
    run_config: &mut RunSettings,
    trace_overridden: bool,
    merge_overridden: bool,
    allow_top_level_expr_overridden: bool,
) {
    if !trace_overridden {
        if let Some(trace) = parser.get("trace").and_then(|v| v.as_bool()) {
            run_config.trace = trace;
        }
    }
    if !merge_overridden {
        if let Some(merge) = parser.get("merge_warnings").and_then(|v| v.as_bool()) {
            run_config.merge_warnings = merge;
        }
    }
    if !allow_top_level_expr_overridden {
        if let Some(allow) = parser.get("allow_top_level_expr").and_then(|v| v.as_bool()) {
            run_config.allow_top_level_expr = allow;
        }
    }
    if let Some(ack) = parser
        .get("ack_experimental_diagnostics")
        .and_then(|v| v.as_bool())
    {
        run_config.ack_experimental_diagnostics = ack;
    }
    if let Some(packrat) = parser.get("packrat").and_then(|v| v.as_bool()) {
        run_config.packrat = packrat;
    }
    if let Some(require_eof) = parser.get("require_eof").and_then(|v| v.as_bool()) {
        run_config.require_eof = require_eof;
    }
    if let Some(left_recursion) = parser.get("left_recursion").and_then(|v| v.as_str()) {
        match LeftRecursionMode::from_str(left_recursion) {
            Ok(mode) => run_config.left_recursion = mode,
            Err(_) => eprintln!(
                "[CONFIG] left_recursion `{}` は未サポートの値なので無視します",
                left_recursion
            ),
        }
    }
}

fn apply_stream_settings(parser: &Value, stream_config: &mut StreamSettings) {
    if let Some(stream) = parser.get("stream").and_then(|v| v.as_object()) {
        if let Some(enabled) = stream.get("enabled").and_then(|v| v.as_bool()) {
            stream_config.enabled = enabled;
        }
        if let Some(resume) = stream.get("resume_hint").and_then(|v| v.as_str()) {
            stream_config.resume_hint = Some(resume.to_string());
        }
        if let Some(checkpoint) = stream.get("checkpoint").and_then(|v| v.as_str()) {
            stream_config.checkpoint = Some(checkpoint.to_string());
        }
        if let Some(min_bytes) = stream.get("demand_min_bytes").and_then(|v| v.as_u64()) {
            stream_config.demand_min_bytes = Some(min_bytes);
        }
        if let Some(pref_bytes) = stream
            .get("demand_preferred_bytes")
            .and_then(|v| v.as_u64())
        {
            stream_config.demand_preferred_bytes = Some(pref_bytes);
        }
        if let Some(chunk_size) = stream.get("chunk_size").and_then(|v| v.as_u64()) {
            stream_config.chunk_size = Some(chunk_size);
        }
        if let Some(policy) = stream.get("flow_policy").and_then(|v| v.as_str()) {
            stream_config.flow_policy = Some(policy.to_string());
        }
        if let Some(max_lag) = stream.get("flow_max_lag").and_then(|v| v.as_u64()) {
            stream_config.flow_max_lag = Some(max_lag);
        }
    }
}

fn apply_lex_settings(parser: &Value, run_config: &mut RunSettings) {
    if let Some(extensions) = parser.get("extensions").and_then(|v| v.as_object()) {
        if let Some(lex) = extensions.get("lex").and_then(|v| v.as_object()) {
            run_config.config = run_config
                .config
                .with_extension("lex", |existing| merge_extension(existing, lex));
            if let Some(profile) = lex.get("identifier_profile").and_then(|v| v.as_str()) {
                match IdentifierProfile::from_str(profile) {
                        Ok(parsed) => run_config.lex_identifier_profile = parsed,
                        Err(_) => eprintln!(
                            "[CONFIG] lex.identifier_profile `{profile}` は ascii/unicode 以外の値なので無視されました"
                        ),
                    }
            }
            if let Some(locale) = lex.get("identifier_locale").and_then(|v| v.as_str()) {
                match LocaleId::parse(locale) {
                        Ok(parsed) => run_config.lex_identifier_locale = Some(parsed),
                        Err(_) => eprintln!(
                            "[CONFIG] lex.identifier_locale `{locale}` は無効なロケールなので無視されました"
                        ),
                    }
            }
        }
    }
}

fn apply_diagnostic_policies(
    value: &Value,
    run_config: &mut RunSettings,
    diagnostic_filter_overridden: bool,
    audit_policy_overridden: bool,
) {
    if !diagnostic_filter_overridden {
        if let Some(filter) = value
            .get("diagnostics")
            .and_then(|section| section.get("filter"))
        {
            match DiagnosticFilter::from_json(filter) {
                Ok(parsed) => run_config.diagnostic_filter = Some(parsed),
                Err(err) => eprintln!("[CONFIG] diagnostics.filter の解析に失敗しました: {err}"),
            }
        }
    }

    if !audit_policy_overridden {
        if let Some(policy) = value.get("audit").and_then(|section| section.get("policy")) {
            match AuditPolicy::from_json(policy) {
                Ok(parsed) => run_config.audit_policy = Some(parsed),
                Err(err) => eprintln!("[CONFIG] audit.policy の解析に失敗しました: {err}"),
            }
        }
    }
}

fn apply_effect_settings(
    value: &Value,
    run_config: &mut RunSettings,
    row_mode: &mut Option<TypeRowMode>,
    runtime_capabilities: &mut Vec<RuntimeCapability>,
) {
    if let Some(effects) = value.get("effects") {
        if let Some(exp) = effects
            .get("experimental_effects")
            .and_then(|v| v.as_bool())
        {
            run_config.experimental_effects = exp;
        }
        if row_mode.is_none() {
            if let Some(mode) = effects.get("type_row_mode").and_then(|v| v.as_str()) {
                if let Ok(parsed) = TypeRowMode::from_str(mode) {
                    *row_mode = Some(parsed);
                }
            }
        }
        if let Some(list) = effects.get("runtime_capabilities") {
            extend_capabilities(runtime_capabilities, list);
        }
    }
}

fn resolve_debug_destination(value: &Value, path: &Path, emit_typeck_debug: &mut Option<PathBuf>) {
    if emit_typeck_debug.is_none() {
        if let Some(debug_path) = value
            .get("typecheck")
            .and_then(|section| {
                section
                    .get("emit_typeck_debug")
                    .or_else(|| section.get("emit_debug_path"))
            })
            .and_then(|v| v.as_str())
        {
            if !debug_path.trim().is_empty() {
                let resolved = if Path::new(debug_path).is_absolute() {
                    PathBuf::from(debug_path)
                } else {
                    path.parent()
                        .unwrap_or_else(|| Path::new("."))
                        .join(debug_path)
                };
                *emit_typeck_debug = Some(resolved);
            }
        }
    }
}
