//! Handles command ordering, pipeline audit initialization, and completion or failure.
use super::capability_command::try_run_capability_command;
use super::frontend_completion::CliRunResult;
use super::plugin_command::try_run_plugin_command;
use super::run_settings::RunSettings;
use super::SCHEMA_VERSION;
use reml_fmt::cli::try_run_format_command;
use reml_frontend::{
    diagnostic::StageAuditPayload,
    output::cli::{emit_cli_output_for_source, OutputFormat},
    pipeline::{AuditEmitter, PipelineDescriptor, PipelineFailure, PipelineOutcome},
    typeck::{RuntimeCapability, StageContext},
};
use reml_runtime_core::config::ResolvedConfigCompatibility;
use std::{io, path::PathBuf};
use uuid::Uuid;
type CliAuditEmitter = AuditEmitter<io::LineWriter<io::Stderr>>;
pub(super) struct DescriptorRequest<'a> {
    pub(super) input: &'a PathBuf,
    pub(super) run_id: Uuid,
    pub(super) command: &'a str,
    pub(super) phase: &'a str,
    pub(super) program_name: &'a String,
    pub(super) cli_command: String,
}
pub(super) struct BootstrapRequest<'a> {
    pub(super) stage: &'a StageContext,
    pub(super) capabilities: &'a [RuntimeCapability],
    pub(super) settings: &'a RunSettings,
    pub(super) emit_audit: bool,
    pub(super) descriptor: DescriptorRequest<'a>,
}
/// Values moved back to the caller so they retain their original scope.
pub(super) struct BootstrapState {
    pub(super) stage_payload_seed: StageAuditPayload,
    pub(super) audit_emitter: CliAuditEmitter,
    pub(super) resolved_cli_compat: ResolvedConfigCompatibility,
    pub(super) descriptor: PipelineDescriptor,
}
pub(super) fn try_secondary_commands() -> bool {
    let format_command_executed =
        match try_run_format_command(super::cli_entry::validate_public_cli_protocol) {
            Ok(executed) => executed,
            Err(err) => {
                eprintln!("[FORMAT] {err}");
                std::process::exit(2);
            }
        };
    if format_command_executed {
        return true;
    }
    let plugin_command_executed = match try_run_plugin_command() {
        Ok(executed) => executed,
        Err(err) => {
            eprintln!("[PLUGIN] {err}");
            std::process::exit(1);
        }
    };
    if plugin_command_executed {
        return true;
    }
    let capability_command_executed = match try_run_capability_command() {
        Ok(executed) => executed,
        Err(err) => {
            eprintln!("[CAPABILITY] {err}");
            std::process::exit(1);
        }
    };
    if capability_command_executed {
        return true;
    }
    false
}

pub(super) fn prepare_audit(request: BootstrapRequest<'_>) -> BootstrapState {
    let stage_payload_seed = StageAuditPayload::new(request.stage, request.capabilities, None);
    let mut audit_emitter = AuditEmitter::stderr(request.emit_audit);
    let resolved_cli_compat = request.settings.resolved_config_compat();
    let descriptor = PipelineDescriptor::new(
        request.descriptor.input,
        request.descriptor.run_id,
        request.descriptor.command,
        request.descriptor.phase,
        request.descriptor.program_name.clone(),
        request.descriptor.cli_command,
        SCHEMA_VERSION,
    );
    if let Err(err) = audit_emitter.pipeline_started(&descriptor, Some(&stage_payload_seed)) {
        eprintln!("[AUDIT] pipeline_started の書き出しに失敗しました: {err}");
    }
    if let Err(err) = audit_emitter.config_compat_changed(&descriptor, &resolved_cli_compat) {
        eprintln!("[AUDIT] config_compat_changed の書き出しに失敗しました: {err}");
    }

    BootstrapState {
        stage_payload_seed,
        audit_emitter,
        resolved_cli_compat,
        descriptor,
    }
}

pub(super) fn publish_success(
    output_format: OutputFormat,
    result: CliRunResult,
    audit_emitter: &mut CliAuditEmitter,
    descriptor: &PipelineDescriptor,
) -> Result<(), Box<dyn std::error::Error>> {
    let outcome = PipelineOutcome::success(1, result.diagnostic_count, result.exit_code.label());
    for event in &result.test_audit_events {
        if let Err(err) = audit_emitter.emit_external_event(event) {
            eprintln!("[AUDIT] test イベントの書き出しに失敗しました: {err}");
        }
    }
    if let Err(err) =
        audit_emitter.pipeline_completed(descriptor, &outcome, Some(&result.stage_payload))
    {
        eprintln!("[AUDIT] pipeline_completed の書き出しに失敗しました: {err}");
    }
    emit_cli_output_for_source(
        output_format,
        &result.envelope,
        &result.input_path,
        result.lsp_derive.as_ref(),
        &result.source,
    )?;
    std::process::exit(result.exit_code.value());
}

pub(super) fn report_failure(
    err: Box<dyn std::error::Error>,
    audit_emitter: &mut CliAuditEmitter,
    descriptor: &PipelineDescriptor,
    stage_payload_seed: &StageAuditPayload,
) -> Box<dyn std::error::Error> {
    let failure = PipelineFailure::new("cli.pipeline.failure", err.to_string(), "error");
    if let Err(audit_err) =
        audit_emitter.pipeline_failed(descriptor, &failure, Some(stage_payload_seed))
    {
        eprintln!("[AUDIT] pipeline_failed の書き出しに失敗しました: {audit_err}");
    }
    err
}
