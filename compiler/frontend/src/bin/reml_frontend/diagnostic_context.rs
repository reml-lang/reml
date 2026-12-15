//! Limits diagnostic assembly's CLI dependency to a read-only view.
use super::runconfig_metadata::MetadataInput;
use super::stream_settings::StreamSettings;
use reml_frontend::{diagnostic::StageAuditPayload, parser::RunConfig, streaming::StreamFlowState};
use serde_json::Value;
use std::path::Path;
use uuid::Uuid;
pub(super) struct DiagnosticCli<'a> {
    pub(super) program_name: &'a str,
    pub(super) raw_args: &'a [String],
    pub(super) run_id: Uuid,
    pub(super) phase: &'a str,
    pub(super) command: &'a str,
    pub(super) stream_config: &'a StreamSettings,
    pub(super) ack_experimental_diagnostics: bool,
    pub(super) target_cfg_extension: &'a Value,
    pub(super) metadata: MetadataInput<'a>,
}
pub(super) struct DiagnosticBuildContext<'a> {
    pub(super) args: DiagnosticCli<'a>,
    pub(super) input_path: &'a Path,
    pub(super) source: &'a str,
    pub(super) run_config: &'a RunConfig,
    pub(super) runconfig_summary: &'a Value,
    pub(super) flow: &'a StreamFlowState,
    pub(super) stage_payload: &'a StageAuditPayload,
}
