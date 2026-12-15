//! Handles the parse-driver request, parser selection, configuration, execution, diagnostics, and output frame.
use super::diagnostic_policy::determine_exit_code;
use super::frontend_completion::CliRunResult;
use super::parse_driver_diagnostics::build_parse_driver_diagnostic;
use super::parse_driver_grammar::build_labelled_expr_parser;
use super::parse_driver_grammar::build_left_recursion_guard_parser;
use super::parse_driver_grammar::build_lexpack_basic_parser;
use super::parse_driver_grammar::extract_parse_driver_input;
use reml_frontend::{
    diagnostic::{formatter, StageAuditPayload},
    output::cli::{CliCommandKind, CliDiagnosticEnvelope, CliPhaseKind, CliSummary, OutputFormat},
    typeck::{RuntimeCapability, StageContext},
};
use reml_runtime::{
    lsp::derive::{Derive, DeriveModel},
    parse as runtime_parse,
    run_config::LeftRecursionStrategy,
};
use serde_json::{json, Map, Value};
use std::{path::Path, sync::Arc};
use uuid::Uuid;
pub(super) struct DriverRequest<'a> {
    pub(super) label: &'a Option<String>,
    pub(super) left_recursion_parser: bool,
    pub(super) packrat: Option<bool>,
    pub(super) left_recursion: Option<LeftRecursionStrategy>,
    pub(super) profile_output: Option<&'a Path>,
    pub(super) output_format: OutputFormat,
}
pub(super) struct DriverOutput<'a> {
    pub(super) command: &'a CliCommandKind,
    pub(super) phase: &'a CliPhaseKind,
    pub(super) run_id: Uuid,
    pub(super) stage: &'a StageContext,
    pub(super) capabilities: &'a [RuntimeCapability],
}
pub(super) fn run_parse_driver_mode(
    request: DriverRequest<'_>,
    frame: DriverOutput<'_>,
    input_path: &Path,
    shared_source: Arc<str>,
    started_at: &str,
) -> Result<CliRunResult, Box<dyn std::error::Error>> {
    let source = shared_source.as_ref();
    let label = request.label.clone().unwrap_or_default();
    let use_label = !label.trim().is_empty();
    let (parser, label_for_diagnostic) = select_parser(
        input_path,
        request.left_recursion_parser,
        use_label.then_some(label.as_str()),
    );
    let run_config = build_driver_config(&request);
    let driver_source = extract_parse_driver_input(source);
    let driver_input = Arc::<str>::from(driver_source);
    let result = runtime_parse::run_shared(&parser, Arc::clone(&driver_input), &run_config);
    let lsp_derive = if matches!(request.output_format, OutputFormat::LspDerive) {
        Some(Derive::collect_with_source(
            &parser,
            driver_source,
            &run_config,
        ))
    } else {
        None
    };

    let diagnostics =
        collect_driver_diagnostics(&result.diagnostics, driver_source, label_for_diagnostic);

    build_driver_output(
        diagnostics,
        lsp_derive,
        input_path,
        started_at,
        frame,
        driver_input,
    )
}

fn select_parser<'a>(
    input_path: &Path,
    left_recursion_parser: bool,
    label: Option<&'a str>,
) -> (runtime_parse::Parser<()>, Option<&'a str>) {
    let is_lexpack_basic = input_path
        .file_name()
        .and_then(|name| name.to_str())
        .map(|name| name == "core-parse-lexpack-basic.reml")
        .unwrap_or(false);
    if left_recursion_parser {
        (build_left_recursion_guard_parser().map(|_| ()), None)
    } else if is_lexpack_basic {
        (build_lexpack_basic_parser(), None)
    } else {
        (build_labelled_expr_parser(label).map(|_| ()), label)
    }
}

fn build_driver_config(request: &DriverRequest<'_>) -> reml_runtime::run_config::RunConfig {
    let mut run_config = reml_runtime::run_config::RunConfig::default();
    if let Some(packrat) = request.packrat {
        run_config.packrat = packrat;
    }
    if let Some(strategy) = request.left_recursion {
        run_config.left_recursion = strategy;
    }
    if let Some(output) = request.profile_output {
        run_config.profile = true;
        let output_path = output.display().to_string();
        run_config = run_config.with_extension("parse", |mut existing| {
            existing.insert("profile_output".to_string(), Value::String(output_path));
            existing
        });
    }
    run_config
}

fn collect_driver_diagnostics(
    errors: &[runtime_parse::ParseError],
    driver_source: &str,
    label_for_diagnostic: Option<&str>,
) -> Vec<Value> {
    let mut diagnostics = Vec::new();
    for err in errors {
        diagnostics.push(build_parse_driver_diagnostic(
            err,
            driver_source,
            label_for_diagnostic,
        ));
    }

    diagnostics
}

fn build_driver_output(
    diagnostics: Vec<Value>,
    lsp_derive: Option<DeriveModel>,
    input_path: &Path,
    started_at: &str,
    frame: DriverOutput<'_>,
    source: Arc<str>,
) -> Result<CliRunResult, Box<dyn std::error::Error>> {
    let finished_at = formatter::current_timestamp();
    let summary = build_driver_summary(input_path, started_at, finished_at, diagnostics.len());
    let exit_code = determine_exit_code(&diagnostics);
    let diagnostic_count = diagnostics.len();
    let stage_payload = StageAuditPayload::new(frame.stage, frame.capabilities, None);
    let envelope = CliDiagnosticEnvelope::new(
        frame.command,
        frame.phase,
        frame.run_id,
        diagnostics,
        summary,
        exit_code.clone(),
    );
    Ok(CliRunResult {
        envelope,
        exit_code,
        input_path: input_path.to_path_buf(),
        source,
        diagnostic_count,
        stage_payload,
        test_audit_events: Vec::new(),
        lsp_derive,
    })
}

fn build_driver_summary(
    input_path: &Path,
    started_at: &str,
    finished_at: String,
    diagnostic_count: usize,
) -> CliSummary {
    let mut stats = Map::new();
    stats.insert("diagnostic_count".to_string(), json!(diagnostic_count));
    CliSummary {
        inputs: vec![input_path.display().to_string()],
        started_at: started_at.to_string(),
        finished_at,
        artifact: None,
        stats,
        dsl_embeddings: Vec::new(),
    }
}
