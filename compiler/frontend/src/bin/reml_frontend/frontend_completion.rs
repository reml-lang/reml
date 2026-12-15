//! Publishes parse-debug and dual-write output and builds the final CLI result. The caller controls clock reads and phase order.
use super::diagnostic_pipeline::FilterStats;
use super::summary_output::{build_cli_summary, CliSummaryInput};
use super::typeck_artifacts::TypeckArtifacts;
use super::{artifact_output, parser_output};
use reml_frontend::{
    diagnostic::StageAuditPayload,
    output::cli::{CliCommandKind, CliDiagnosticEnvelope, CliExitCode, CliPhaseKind},
    parser::{ast::Module, ParseResult},
    typeck::{DualWriteGuards, TypecheckConfig},
};
use reml_runtime::lsp::derive::DeriveModel;
use reml_runtime_core::audit::AuditEvent;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;
pub(super) struct CompletionRequest<'a> {
    pub(super) program_name: &'a str,
    pub(super) raw_args: &'a [String],
    pub(super) command: &'a CliCommandKind,
    pub(super) phase: &'a CliPhaseKind,
    pub(super) run_id: Uuid,
}
pub(super) struct CompletionInput<'a> {
    pub(super) input_path: PathBuf,
    pub(super) source: Arc<str>,
    pub(super) module: Option<&'a Module>,
    pub(super) started_at: &'a str,
    pub(super) finished_at: &'a str,
    pub(super) runconfig_top_level: &'a Value,
    pub(super) parse_result: &'a Value,
    pub(super) stream_meta: &'a Value,
    pub(super) diagnostics_entries: Vec<Value>,
    pub(super) filter_stats: &'a FilterStats,
    pub(super) warning_is_failure: bool,
    pub(super) unfiltered_exit_code: CliExitCode,
    pub(super) stage_payload: &'a StageAuditPayload,
    pub(super) test_audit_events: Vec<AuditEvent>,
}
pub(super) struct DualwriteInput<'a> {
    pub(super) observation: &'a artifact_output::ObservationInputs<'a>,
    pub(super) config: &'a TypecheckConfig,
    pub(super) artifacts: &'a TypeckArtifacts,
    pub(super) stage_payload: &'a StageAuditPayload,
    pub(super) result: &'a ParseResult<Module>,
    pub(super) runconfig_top_level: &'a Value,
}
pub(super) fn publish_parse_debug(
    path: Option<&Path>,
    snapshot: parser_output::ParseDebugSnapshot<'_>,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(path) = path {
        parser_output::write_parse_debug(path, snapshot)?;
    }
    Ok(())
}
pub(super) fn publish_dualwrite(
    dualwrite: Option<DualWriteGuards>,
    input: DualwriteInput<'_>,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(guards) = dualwrite {
        artifact_output::write_dualwrite_typeck_payload(
            &guards,
            input.observation,
            input.config,
            input.artifacts,
            input.stage_payload,
        )?;
        artifact_output::write_dualwrite_parse_payload(
            &guards,
            input.result,
            input.runconfig_top_level,
        )?;
    }

    Ok(())
}

pub(super) fn build_result(
    request: CompletionRequest<'_>,
    input: CompletionInput<'_>,
) -> CliRunResult {
    let diagnostic_count = input.diagnostics_entries.len();
    let summary = build_cli_summary(CliSummaryInput {
        program_name: request.program_name,
        raw_args: request.raw_args,
        input_path: &input.input_path,
        module: input.module,
        started_at: input.started_at,
        finished_at: input.finished_at,
        runconfig_top_level: input.runconfig_top_level,
        parse_result: input.parse_result,
        stream_meta: input.stream_meta,
        diagnostic_count,
        filter_stats: input.filter_stats,
    });
    let exit_code = if input.warning_is_failure {
        CliExitCode::failure()
    } else {
        input.unfiltered_exit_code
    };
    let envelope = CliDiagnosticEnvelope::new(
        request.command,
        request.phase,
        request.run_id,
        input.diagnostics_entries,
        summary,
        exit_code.clone(),
    );
    CliRunResult {
        envelope,
        exit_code,
        input_path: input.input_path,
        source: input.source,
        diagnostic_count,
        stage_payload: input.stage_payload.clone(),
        test_audit_events: input.test_audit_events,
        lsp_derive: None,
    }
}

/// Output package for a CLI invocation.
pub(super) struct CliRunResult {
    pub(super) envelope: CliDiagnosticEnvelope,
    pub(super) exit_code: CliExitCode,
    pub(super) input_path: PathBuf,
    pub(super) source: Arc<str>,
    pub(super) diagnostic_count: usize,
    pub(super) stage_payload: StageAuditPayload,
    pub(super) test_audit_events: Vec<AuditEvent>,
    pub(super) lsp_derive: Option<DeriveModel>,
}
