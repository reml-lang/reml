//! Builds the public parse result by moving ParsedModule fields and passing the necessary inputs to cfg, AST diagnostics, offset, and legacy reply helpers.
use super::ast::Module;
use super::{
    collect_rec_lambda_diagnostics, collect_spawn_scope_diagnostics, collect_use_diagnostics, ParseError, ParseResult,
    ParseResultInput, ParsedModule, Reply, RunConfig, SyntaxRecoveryLimits, SyntaxRecoveryMode,
};
use crate::diagnostic::{DiagnosticDomain, DiagnosticSeverity, FrontendDiagnostic};
use crate::error::Recoverability;
use crate::span::Span;
/// Builds a parse result from a parsed module.
pub(super) fn parse_result_from_module(
    parsed: ParsedModule,
    mut run_config: RunConfig,
    legacy_error: Option<ParseError>,
    syntax_recovery: SyntaxRecoveryMode,
    syntax_limits: SyntaxRecoveryLimits,
) -> ParseResult<Module> {
    let ParsedModule {
        tokens,
        interpolation_tokens,
        mut diagnostics,
        recovered,
        mut ast,
        packrat_stats,
        packrat_snapshot,
        stream_metrics,
        span_trace,
        packrat_cache,
        stream_flow_state,
        trace_events,
        path_syntax,
        compatibility_syntax,
    } = parsed;

    run_config = prune_result_cfg(&mut ast, run_config, &mut diagnostics);

    validate_result_ast(ast.as_ref(), &mut diagnostics);
    if syntax_recovery == SyntaxRecoveryMode::FailFast
        && super::syntax_recovery::retain_first_error(&mut diagnostics)
    {
        ast = None;
    }
    if syntax_limits.finish_diagnostics(&mut diagnostics) {
        ast = None;
    }

    let farthest_error_offset = farthest_result_error_offset(&diagnostics);

    let mut result = ParseResult::new(ParseResultInput {
        value: ast,
        span: None,
        diagnostics,
        recovered,
        legacy_error,
        farthest_error_offset,
        packrat_cache,
        tokens,
        packrat_stats,
        packrat_snapshot,
        stream_metrics,
        span_trace,
        stream_flow_state,
        run_config,
        trace_events,
        path_syntax,
        compatibility_syntax,
    });
    result.interpolation_tokens = interpolation_tokens;
    result
}

/// Builds a reply for the legacy API.
pub(super) fn build_parser_reply(
    source: &str,
    parsed: &ParsedModule,
    legacy_error: Option<&ParseError>,
) -> Reply<Module> {
    if let Some(module) = &parsed.ast {
        module_reply(source, module)
    } else if let Some(error) = legacy_error {
        error_reply(error)
    } else {
        Reply::Err {
            error: Box::new(ParseError::new(Span::new(0, 0), Vec::new())),
            consumed: false,
            committed: false,
        }
    }
}

impl ParseResult<Module> {
    /// 設定された構文解析上限に達した理由と位置を返す。
    pub fn syntax_cutoff(&self) -> Option<&serde_json::Value> {
        self.diagnostics
            .iter()
            .find_map(|diagnostic| diagnostic.extensions.get("syntax_cutoff"))
    }

    /// 元の入力を末尾まで解析し、回復やエラーがなかった場合に合格とする。
    pub fn syntax_accepted(&self) -> bool {
        self.value.is_some()
            && !self.recovered
            && self
                .diagnostics
                .iter()
                .all(|diagnostic| diagnostic.severity_or_default() != DiagnosticSeverity::Error)
    }

    #[allow(dead_code)]
    /// Renders the AST as a string.
    pub(crate) fn ast_render(&self) -> Option<String> {
        self.value.as_ref().map(Module::render)
    }
}

fn prune_result_cfg(
    ast: &mut Option<Module>,
    mut run_config: RunConfig,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) -> RunConfig {
    if let (Some(module), Some(environment)) = (
        ast.as_mut(),
        crate::cfg::CfgEnvironment::from_run_config(&run_config),
    ) {
        let (cfg_errors, provenance) =
            crate::cfg::prune_module_with_provenance(module, &environment);
        append_config_feature_diagnostic(&run_config, &provenance, diagnostics);
        run_config = run_config.insert_extension(
            "cfg_provenance",
            serde_json::to_value(provenance).expect("CfgProvenance must serialize"),
        );
        for error in cfg_errors {
            diagnostics.push(
                FrontendDiagnostic::new(error.message)
                    .with_code(error.code)
                    .with_severity(DiagnosticSeverity::Error)
                    .with_domain(DiagnosticDomain::Parser)
                    .with_span(error.span)
                    .with_recoverability(Recoverability::Fatal),
            );
        }
    }

    run_config
}

fn append_config_feature_diagnostic(
    config: &RunConfig,
    provenance: &crate::cfg::CfgProvenance,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    use reml_runtime_core::config::{validate_compatibility_features, ConfigCompatibilitySource};
    let Some(resolved) = config.config_compat() else {
        return;
    };
    if resolved.sources.feature_guard == ConfigCompatibilitySource::Default {
        return;
    }
    let required = provenance
        .compatibility_requirements
        .keys()
        .cloned()
        .collect();
    let manifest_path = config
        .extension("config")
        .and_then(|value| value.pointer("/manifest/path"))
        .and_then(serde_json::Value::as_str)
        .map(std::path::Path::new);
    let Some(issue) = validate_compatibility_features(
        resolved,
        &required,
        &provenance.environment.features,
        manifest_path,
    ) else {
        return;
    };
    let severity = if issue.severity == reml_runtime_core::ensure::DiagnosticSeverity::Warning {
        DiagnosticSeverity::Warning
    } else {
        DiagnosticSeverity::Error
    };
    let Some((_, span)) = provenance
        .compatibility_requirements
        .iter()
        .find(|(feature, _)| {
            !provenance.environment.features.contains(*feature)
                || !resolved.compatibility.feature_guard.contains(*feature)
        })
    else {
        return;
    };
    let mut diagnostic = FrontendDiagnostic::new(issue.message)
        .with_code(issue.code)
        .with_severity(severity)
        .with_domain(DiagnosticDomain::Parser)
        .with_span(*span);
    diagnostic.extensions.extend(issue.extensions);
    diagnostics.push(diagnostic);
}

fn validate_result_ast(ast: Option<&Module>, diagnostics: &mut Vec<FrontendDiagnostic>) {
    if let Some(module) = ast {
        collect_use_diagnostics(module, diagnostics);
        collect_rec_lambda_diagnostics(module, diagnostics);
        collect_spawn_scope_diagnostics(module, diagnostics);
    }
}

fn farthest_result_error_offset(diagnostics: &[FrontendDiagnostic]) -> Option<u32> {
    diagnostics
        .iter()
        .filter_map(|diag| diag.primary_span().map(|span| span.end))
        .max()
}

fn module_reply(source: &str, module: &Module) -> Reply<Module> {
    let span_end = source.len().min(u32::MAX as usize) as u32;
    let span = Span::new(0, span_end);
    Reply::Ok {
        value: module.clone(),
        span,
        consumed: true,
    }
}

fn error_reply(error: &ParseError) -> Reply<Module> {
    Reply::Err {
        error: Box::new(error.clone()),
        consumed: true,
        committed: error.committed,
    }
}

#[cfg(test)]
#[path = "result_adapter_tests.rs"]
mod tests;
