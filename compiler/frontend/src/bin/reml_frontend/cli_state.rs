//! Owned CLI configuration and read-only views. Other modules handle argument collection, I/O, and phase order.
use super::diagnostic_context::DiagnosticCli;
use super::frontend_input::DualwriteCliOpts;
use super::run_settings::RunSettings;
use super::stream_settings::StreamSettings;
use super::telemetry_output::TelemetryRequest;
use super::{
    artifact_output, cli_bootstrap, frontend_completion, frontend_phases, parse_driver_mode,
    runconfig_metadata, summary_output,
};
use reml_frontend::{
    diagnostic::filter::{AuditPolicy, DiagnosticFilter},
    output::cli::{CliCommandKind, CliPhaseKind, OutputFormat},
    typeck::{RuntimeCapability, TypecheckConfig},
};
use reml_runtime::run_config::LeftRecursionStrategy;
use reml_runtime_core::config::ValidatedManifest;
use serde_json::Value;
use std::path::PathBuf;
use uuid::Uuid;

/// CLI arguments and execution settings.
pub(super) struct CliArgs {
    pub(super) program_name: String,
    pub(super) raw_args: Vec<String>,
    pub(super) input: PathBuf,
    pub(super) source_modules: Vec<PathBuf>,
    pub(super) source_label: Option<String>,
    pub(super) parse_debug_output: Option<PathBuf>,
    pub(super) output_format: OutputFormat,
    #[allow(dead_code)]
    pub(super) lsp_mode: bool,
    #[allow(dead_code)]
    pub(super) lsp_stdio: bool,
    pub(super) command: CliCommandKind,
    pub(super) phase: CliPhaseKind,
    pub(super) run_id: Uuid,
    pub(super) typecheck_config: TypecheckConfig,
    pub(super) dualwrite: Option<DualwriteCliOpts>,
    pub(super) emit_typed_ast: Option<PathBuf>,
    pub(super) emit_ast: Option<PathBuf>,
    pub(super) emit_mir: Option<PathBuf>,
    pub(super) test_harness: Option<String>,
    pub(super) trait_lock: Option<PathBuf>,
    pub(super) trait_artifacts: Vec<PathBuf>,
    pub(super) trait_code_artifacts: Vec<PathBuf>,
    pub(super) emit_trait_artifact: Option<PathBuf>,
    pub(super) emit_trait_code_artifact: Option<PathBuf>,
    pub(super) package_identity: Option<PathBuf>,
    pub(super) fail_on_warning: bool,
    pub(super) emit_constraints: Option<PathBuf>,
    pub(super) emit_typeck_debug: Option<PathBuf>,
    pub(super) emit_effects_metrics: Option<PathBuf>,
    pub(super) emit_impl_registry: Option<PathBuf>,
    pub(super) emit_tokens: Option<PathBuf>,
    pub(super) trace_output: Option<PathBuf>,
    #[allow(dead_code)]
    pub(super) emit_effects: bool,
    #[allow(dead_code)]
    pub(super) emit_diagnostics: bool,
    #[allow(dead_code)]
    pub(super) parse_driver: bool,
    pub(super) parse_driver_label: Option<String>,
    pub(super) parse_driver_profile_output: Option<PathBuf>,
    pub(super) parse_driver_left_recursion: Option<LeftRecursionStrategy>,
    pub(super) parse_driver_packrat: Option<bool>,
    pub(super) parse_driver_left_recursion_parser: bool,
    pub(super) emit_audit: bool,
    #[allow(dead_code)]
    pub(super) show_stage_context: bool,
    #[allow(dead_code)]
    pub(super) diagnostics_stream: bool,
    pub(super) runtime_phase_enabled: bool,
    pub(super) target_cfg_extension: Value,
    pub(super) run_config: RunSettings,
    pub(super) stream_config: StreamSettings,
    pub(super) runtime_capabilities: Vec<RuntimeCapability>,
    pub(super) config_path: Option<PathBuf>,
    #[allow(dead_code)]
    pub(super) manifest: Option<ValidatedManifest>,
    pub(super) validate_manifest_capabilities: bool,
    pub(super) telemetry_requests: Vec<TelemetryRequest>,
}

impl CliArgs {
    pub(super) fn completion_request(&self) -> frontend_completion::CompletionRequest<'_> {
        frontend_completion::CompletionRequest {
            program_name: &self.program_name,
            raw_args: &self.raw_args,
            command: &self.command,
            phase: &self.phase,
            run_id: self.run_id,
        }
    }

    /// Borrows only the values needed to initialize auditing. The audit code preserves the order of clock reads, auditing, and settings resolution.
    pub(super) fn audit_bootstrap(
        &self,
        cli_command: String,
    ) -> cli_bootstrap::BootstrapRequest<'_> {
        cli_bootstrap::BootstrapRequest {
            stage: &self.typecheck_config.effect_context,
            capabilities: &self.runtime_capabilities,
            settings: &self.run_config,
            emit_audit: self.emit_audit,
            descriptor: cli_bootstrap::DescriptorRequest {
                input: &self.input,
                run_id: self.run_id,
                command: self.command_label(),
                phase: self.phase_label(),
                program_name: &self.program_name,
                cli_command,
            },
        }
    }

    /// Borrows only the values needed for diagnostics. The diagnostic code builds timestamp, audit, and flow data in the original order.
    pub(super) fn diagnostic_cli(&self) -> DiagnosticCli<'_> {
        DiagnosticCli {
            program_name: &self.program_name,
            raw_args: &self.raw_args,
            run_id: self.run_id,
            phase: self.phase_label(),
            command: self.command_label(),
            stream_config: &self.stream_config,
            ack_experimental_diagnostics: self.run_config.ack_experimental_diagnostics,
            target_cfg_extension: &self.target_cfg_extension,
            metadata: self.runconfig_metadata(),
        }
    }
    pub(super) fn frontend_inference(&self) -> frontend_phases::InferenceRequest<'_> {
        frontend_phases::InferenceRequest {
            config: &self.typecheck_config,
            lock_path: self.trait_lock.as_deref(),
            artifact_paths: &self.trait_artifacts,
        }
    }
    pub(super) fn frontend_traits(&self) -> frontend_phases::TraitPublicationRequest<'_> {
        frontend_phases::TraitPublicationRequest {
            output: self.emit_trait_artifact.as_deref(),
            identity: self.package_identity.as_deref(),
            code_output: self.emit_trait_code_artifact.as_deref(),
        }
    }
    pub(super) fn frontend_metadata(&self) -> frontend_phases::MetadataRequest<'_> {
        frontend_phases::MetadataRequest {
            config: &self.typecheck_config,
            capabilities: &self.runtime_capabilities,
            summary_metadata: self.runconfig_metadata(),
            top_metadata: self.runconfig_metadata(),
            trace_output: self.trace_output.as_deref(),
        }
    }
    pub(super) fn frontend_diagnostic_policy(&self) -> frontend_phases::DiagnosticPolicy<'_> {
        frontend_phases::DiagnosticPolicy {
            fail_on_warning: self.fail_on_warning,
            filter: self.diagnostic_filter(),
            audit: self.audit_policy(),
        }
    }
    pub(super) fn frontend_publication(&self) -> frontend_phases::PublicationRequest<'_> {
        frontend_phases::PublicationRequest {
            ast: self.emit_ast.as_deref(),
            typed_ast: self.emit_typed_ast.as_deref(),
            mir: self.emit_mir.as_deref(),
            manifest: self.manifest.as_ref(),
            environment_paths: &self.trait_artifacts,
            code_paths: &self.trait_code_artifacts,
            test_identifier: self.test_harness.as_deref(),
            typecheck_config: &self.typecheck_config,
            after_mir: artifact_output::TypeckOutputPaths {
                constraints: self.emit_constraints.as_deref(),
                debug: self.emit_typeck_debug.as_deref(),
                metrics: self.emit_effects_metrics.as_deref(),
                registry: self.emit_impl_registry.as_deref(),
            },
            telemetry: &self.telemetry_requests,
        }
    }
    /// Borrows only the parse-driver execution request.
    pub(super) fn parse_driver_request(&self) -> parse_driver_mode::DriverRequest<'_> {
        parse_driver_mode::DriverRequest {
            label: &self.parse_driver_label,
            left_recursion_parser: self.parse_driver_left_recursion_parser,
            packrat: self.parse_driver_packrat,
            left_recursion: self.parse_driver_left_recursion,
            profile_output: self.parse_driver_profile_output.as_deref(),
            output_format: self.output_format,
        }
    }
    /// Borrows only the values needed for the parse-driver output frame.
    pub(super) fn parse_driver_output(&self) -> parse_driver_mode::DriverOutput<'_> {
        parse_driver_mode::DriverOutput {
            command: &self.command,
            phase: &self.phase,
            run_id: self.run_id,
            stage: &self.typecheck_config.effect_context,
            capabilities: &self.runtime_capabilities,
        }
    }

    /// Borrows only the CLI values needed to build metadata.
    pub(super) fn runconfig_metadata(&self) -> runconfig_metadata::MetadataInput<'_> {
        runconfig_metadata::MetadataInput {
            stream: &self.stream_config,
            experimental_effects: self.run_config.experimental_effects,
            type_row_mode: self.typecheck_config.type_row_mode,
            runtime_capabilities: &self.runtime_capabilities,
            config_path: self.config_path.as_deref(),
            diagnostic_filter: self.diagnostic_filter(),
            audit_policy: self.audit_policy(),
        }
    }

    /// Returns the command line used for this invocation.
    pub(super) fn cli_command(&self) -> String {
        summary_output::render_command_line(&self.program_name, &self.raw_args)
    }

    /// Returns the command kind label.
    pub(super) fn command_label(&self) -> &'static str {
        self.command.as_str()
    }

    /// Returns the phase kind label.
    pub(super) fn phase_label(&self) -> &'static str {
        self.phase.as_str()
    }

    /// Returns the diagnostic filter.
    pub(super) fn diagnostic_filter(&self) -> Option<&DiagnosticFilter> {
        self.run_config.diagnostic_filter()
    }

    /// Returns the audit policy.
    pub(super) fn audit_policy(&self) -> Option<&AuditPolicy> {
        self.run_config.audit_policy()
    }
}
