//! Rust frontend CLI (`reml_frontend`). Analyzes input files and emits JSON.
#![allow(unexpected_cfgs)]

#[cfg(test)]
use serde_json::json;
#[cfg(test)]
use serde_json::Map;
#[cfg(test)]
use serde_json::Value;
#[cfg(test)]
use std::env;
#[cfg(test)]
use std::fs;

#[cfg(test)]
use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;

#[cfg(test)]
use reml_frontend::diagnostic::filter::AuditPolicy;
#[cfg(test)]
use reml_frontend::diagnostic::filter::DiagnosticFilter;
#[cfg(test)]
use reml_frontend::diagnostic::StageAuditPayload;

#[cfg(test)]
use reml_frontend::output::cli::OutputFormat;

#[cfg(test)]
use reml_frontend::parser::RunConfig;

#[cfg(test)]
use reml_frontend::streaming::StreamFlowConfig;
#[cfg(test)]
use reml_frontend::streaming::StreamFlowState;
#[cfg(test)]
use reml_frontend::typeck::TypecheckConfig;
#[cfg(test)]
use reml_frontend::typeck::TypecheckDriver;
#[cfg(test)]
use reml_frontend::typeck::TypecheckReport;

#[cfg(test)]
use reml_runtime::runtime::plugin_contract::PluginActionKind;
#[cfg(test)]
use reml_runtime::runtime::plugin_contract::PluginInstallResponse;

#[cfg(test)]
use uuid::Uuid;

/// Namespace of the parser identifier.
const PARSER_NAMESPACE: &str = "rust.frontend";
/// Rule name of the parser identifier.
const PARSER_NAME: &str = "compilation_unit";
/// Origin of the parser identifier.
const PARSER_ORIGIN: &str = "reml_frontend";
/// Fingerprint of the parser identifier.
const PARSER_FINGERPRINT: &str = "rust-frontend-0001";
/// Schema version of the diagnostic JSON emitted by the CLI.
const SCHEMA_VERSION: &str = "4.0.0";

#[path = "reml_frontend/semantic_query.rs"]
mod semantic_query_command;

#[path = "reml_frontend/diagnostic_pipeline.rs"]
mod diagnostic_pipeline;

#[path = "reml_frontend/capability.rs"]
mod capability_command;

#[path = "reml_frontend/plugin_command.rs"]
mod plugin_command;


#[path = "reml_frontend/plugin_models.rs"]
mod plugin_models;

#[cfg(test)]
#[path = "reml_frontend/plugin_request_tests.rs"]
mod plugin_request_tests;

#[path = "reml_frontend/plugin_arguments.rs"]
mod plugin_arguments;

#[path = "reml_frontend/plugin_fixture.rs"]
mod plugin_fixture;

#[cfg(test)]
#[path = "reml_frontend/plugin_fixture_tests.rs"]
mod plugin_fixture_tests;

#[path = "reml_frontend/remote_registry.rs"]
mod remote_registry;

#[path = "reml_frontend/remote_snapshot.rs"]
mod remote_snapshot;

#[path = "reml_frontend/remote_io.rs"]
mod remote_io;

#[path = "reml_frontend/remote_materialize.rs"]
mod remote_materialize;

#[path = "reml_frontend/remote_cache.rs"]
mod remote_cache;

#[path = "reml_frontend/remote_paths.rs"]
mod remote_paths;

#[path = "reml_frontend/plugin_audit_output.rs"]
mod plugin_audit_output;

#[path = "reml_frontend/plugin_executor.rs"]
mod plugin_executor;

#[path = "reml_frontend/plugin_request.rs"]
mod plugin_request;
#[cfg(test)]
use plugin_request::build_plugin_action_request;

#[cfg(test)]
#[path = "reml_frontend/plugin_install_cache_tests.rs"]
mod plugin_install_cache_tests;

#[path = "reml_frontend/plugin_install_cache.rs"]
mod plugin_install_cache;
#[cfg(test)]
use plugin_install_cache::build_plugin_install_cache_entries;

#[path = "reml_frontend/plugin_errors.rs"]
mod plugin_errors;

#[cfg(test)]
#[path = "reml_frontend/plugin_error_tests.rs"]
mod plugin_error_tests;

#[path = "reml_frontend/plugin_presentation.rs"]
mod plugin_presentation;

/// CLI entry point for analysis, type checking, and output.
#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    const FRONTEND_STACK_BYTES: usize = 8 * 1024 * 1024;

    let worker = std::thread::Builder::new()
        .name("reml-frontend".to_string())
        .stack_size(FRONTEND_STACK_BYTES)
        .spawn(|| cli_entry::run_cli().map_err(|error| format!("{error:?}")))?;
    match worker.join() {
        Ok(Ok(())) => Ok(()),
        // 他の OS で `main` がエラーを返した場合と同じ表示にする。文字列化して
        // 包み直すと、エラー種別（NotFound など）が失われる。
        Ok(Err(error)) => {
            eprintln!("Error: {error}");
            std::process::exit(1);
        }
        Err(_) => Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            "reml frontend worker panicked",
        )
        .into()),
    }
}

#[cfg(not(windows))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    cli_entry::run_cli()
}

#[path = "reml_frontend/source_module_input.rs"]
mod source_module_input;

#[path = "reml_frontend/frontend_completion.rs"]
mod frontend_completion;

#[path = "reml_frontend/frontend_inference.rs"]
mod frontend_inference;

#[path = "reml_frontend/frontend_coordinator.rs"]
mod frontend_coordinator;

#[path = "reml_frontend/typecheck_setup.rs"]
mod typecheck_setup;

#[cfg(test)]
#[path = "reml_frontend/diagnostic_policy_tests.rs"]
mod diagnostic_policy_tests;

#[path = "reml_frontend/diagnostic_policy.rs"]
mod diagnostic_policy;

#[path = "reml_frontend/cli_state.rs"]
mod cli_state;

#[path = "reml_frontend/compatibility_arguments.rs"]
mod compatibility_arguments;
#[path = "reml_frontend/run_settings.rs"]
mod run_settings;
#[cfg(test)]
use run_settings::RunSettings;

#[path = "reml_frontend/stream_settings.rs"]
mod stream_settings;

#[path = "reml_frontend/workspace_settings.rs"]
mod workspace_settings;

#[cfg(test)]
#[path = "reml_frontend/configuration_values_tests.rs"]
mod configuration_values_tests;

#[path = "reml_frontend/configuration_values.rs"]
mod configuration_values;

#[cfg(test)]
#[path = "reml_frontend/capability_settings_tests.rs"]
mod capability_settings_tests;

#[path = "reml_frontend/capability_settings.rs"]
mod capability_settings;

/// Parses CLI arguments independently of the entry point for testing.
#[path = "reml_frontend/parse_driver_arguments.rs"]
mod parse_driver_arguments;

#[path = "reml_frontend/run_arguments.rs"]
mod run_arguments;

#[path = "reml_frontend/stream_arguments.rs"]
mod stream_arguments;

#[path = "reml_frontend/artifact_arguments.rs"]
mod artifact_arguments;

#[path = "reml_frontend/typecheck_arguments.rs"]
mod typecheck_arguments;

#[path = "reml_frontend/trait_arguments.rs"]
mod trait_arguments;

#[path = "reml_frontend/dualwrite_arguments.rs"]
mod dualwrite_arguments;

#[path = "reml_frontend/output_arguments.rs"]
mod output_arguments;

#[path = "reml_frontend/lsp_config_output.rs"]
mod lsp_config_output;

#[path = "reml_frontend/execution_arguments.rs"]
mod execution_arguments;

#[path = "reml_frontend/host_settings.rs"]
mod host_settings;

#[path = "reml_frontend/host_arguments.rs"]
mod host_arguments;

#[path = "reml_frontend/source_arguments.rs"]
mod source_arguments;

#[path = "reml_frontend/configuration_assembly.rs"]
mod configuration_assembly;

#[path = "reml_frontend/cli_arguments.rs"]
mod cli_arguments;
#[cfg(test)]
use cli_arguments::parse_args_from_cli;

#[path = "reml_frontend/lsp_settings.rs"]
mod lsp_settings;
#[cfg(test)]
use lsp_settings::load_lsp_config_normalized_json;
#[cfg(test)]
use lsp_settings::normalize_lsp_key;
#[cfg(test)]
use lsp_settings::parse_lsp_config_value;

#[path = "reml_frontend/cli_help.rs"]
mod cli_help;

#[path = "reml_frontend/mir_linking.rs"]
mod mir_linking;

#[path = "reml_frontend/test_harness.rs"]
mod test_harness;

#[path = "reml_frontend/mir_preparation.rs"]
mod mir_preparation;
#[path = "reml_frontend/trait_publication.rs"]
mod trait_publication;

#[cfg(test)]
#[path = "reml_frontend/runtime_settings_tests.rs"]
mod runtime_settings_tests;

#[path = "reml_frontend/runtime_settings.rs"]
mod runtime_settings;

#[path = "reml_frontend/runtime_execution.rs"]
mod runtime_execution;

#[path = "reml_frontend/cli_trace.rs"]
mod cli_trace;

#[path = "reml_frontend/typeck_artifacts.rs"]
mod typeck_artifacts;

#[path = "reml_frontend/mir_publication.rs"]
mod mir_publication;

#[path = "reml_frontend/typeck_observation.rs"]
mod typeck_observation;

#[path = "reml_frontend/telemetry_output.rs"]
mod telemetry_output;

#[path = "reml_frontend/artifact_output.rs"]
mod artifact_output;

#[path = "reml_frontend/summary_output.rs"]
mod summary_output;

#[path = "reml_frontend/runconfig_metadata.rs"]
mod runconfig_metadata;

#[path = "reml_frontend/parser_output.rs"]
mod parser_output;

#[path = "reml_frontend/frontend_input.rs"]
mod frontend_input;
#[path = "reml_frontend/frontend_parser.rs"]
mod frontend_parser;

#[path = "reml_frontend/parse_driver_mode.rs"]
mod parse_driver_mode;

#[path = "reml_frontend/parse_driver_lexer.rs"]
mod parse_driver_lexer;

#[path = "reml_frontend/parse_driver_grammar.rs"]
mod parse_driver_grammar;

#[path = "reml_frontend/parse_driver_diagnostics.rs"]
mod parse_driver_diagnostics;

#[path = "reml_frontend/frontend_phases.rs"]
mod frontend_phases;

#[cfg(test)]
#[path = "reml_frontend/parser_diagnostics_tests.rs"]
mod parser_diagnostics_tests;

#[path = "reml_frontend/diagnostic_context.rs"]
mod diagnostic_context;
#[cfg(test)]
use diagnostic_context::DiagnosticBuildContext;
#[path = "reml_frontend/parser_diagnostics.rs"]
mod parser_diagnostics;
#[cfg(test)]
use parser_diagnostics::build_parser_diagnostics;

#[cfg(test)]
use reml_frontend::diagnostic::FrontendDiagnostic;
#[cfg(test)]
use reml_frontend::parser::ParserTraceEvent;
#[cfg(test)]
use reml_frontend::span::Span;
#[cfg(test)]
use reml_frontend::streaming::TraceFrame;

#[cfg(test)]
#[path = "reml_frontend/type_diagnostics_tests.rs"]
mod type_diagnostics_tests;

#[path = "reml_frontend/type_diagnostics.rs"]
mod type_diagnostics;
#[cfg(test)]
use type_diagnostics::build_type_diagnostics;

#[cfg(test)]
#[path = "reml_frontend/diagnostic_audit_tests.rs"]
mod diagnostic_audit_tests;

#[path = "reml_frontend/diagnostic_audit.rs"]
mod diagnostic_audit;
#[cfg(test)]
use diagnostic_audit::build_audit_metadata;

#[cfg(test)]
#[path = "reml_frontend/run_settings_tests.rs"]
mod run_settings_tests;

#[cfg(test)]
#[path = "reml_frontend/lsp_settings_tests.rs"]
mod lsp_settings_tests;

#[path = "reml_frontend/cli_bootstrap.rs"]
mod cli_bootstrap;

#[path = "reml_frontend/cli_entry.rs"]
mod cli_entry;
