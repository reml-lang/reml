//! Coordinates input, parsing, and the seven phases while preserving owned locals and their drop scopes.
//! Delegates semantic work to the phases and their helpers without copying state or creating a new context.
use super::cli_state::CliArgs;
use super::diagnostic_context::DiagnosticBuildContext;
use super::frontend_completion::CliRunResult;
use super::parse_driver_mode::run_parse_driver_mode;
use super::{
    artifact_output, cli_trace, frontend_completion, frontend_input, frontend_parser,
    frontend_phases, parser_output, source_module_input, typecheck_setup,
};
use reml_frontend::diagnostic::formatter;
use reml_frontend::parser::SyntaxRecoveryMode;
use serde_json::Value;
use std::sync::Arc;

/// Runs the complete frontend pipeline using the CLI arguments.
pub(super) fn run_frontend(args: &CliArgs) -> Result<CliRunResult, Box<dyn std::error::Error>> {
    let started_at = formatter::current_timestamp();
    typecheck_setup::install_typecheck_config(&args.typecheck_config)?;
    let frontend_input::FrontendInput {
        physical_input_path,
        input_path,
        shared_source,
    } = frontend_input::FrontendInput::read(&args.input, args.source_label.as_deref())?;
    let source = shared_source.as_ref();
    if args.parse_driver {
        return run_parse_driver_mode(
            args.parse_driver_request(),
            args.parse_driver_output(),
            &input_path,
            Arc::clone(&shared_source),
            &started_at,
        );
    }
    if !args.emit_diagnostics {
        prewarm_stdlib_catalogs();
    }
    let dualwrite = frontend_input::prepare_dualwrite(args.dualwrite.clone())?;

    cli_trace::trace_log(args.run_config.trace, "parsing", "start");
    let frontend_parser::ParserSession {
        stream_flow_state,
        run_config,
        parser_options,
    } = frontend_parser::ParserSession::prepare(&args.run_config, &args.stream_config);
    let result = frontend_parser::parse_source(
        source,
        args.stream_config.enabled,
        &parser_options,
        &run_config,
        &stream_flow_state,
    );
    cli_trace::trace_log(args.run_config.trace, "parsing", "finish");
    if let Some(path) = &args.emit_tokens {
        artifact_output::write_json_file(path, &result.tokens)?;
    }
    let syntax_accepted = result.syntax_accepted();
    let source_modules = if !syntax_accepted
        && (parser_options.syntax_recovery == SyntaxRecoveryMode::FailFast
            || result.syntax_cutoff().is_some())
    {
        &[][..]
    } else {
        args.source_modules.as_slice()
    };
    let additional_source_modules =
        source_module_input::load_source_modules(source_modules, &parser_options, &run_config)?;
    let compilation_source = frontend_phases::CompilationSource {
        module: result.value.as_ref().filter(|_| syntax_accepted),
        input: &input_path,
        physical_input: &physical_input_path,
        text: source,
        source_modules,
        additional: &additional_source_modules.modules,
        additional_texts: &additional_source_modules.texts,
        entry_path_syntax: &result.path_syntax,
        additional_path_syntax: &additional_source_modules.path_syntax,
    };
    let parse_only = args.emit_diagnostics;
    let typeck_report = frontend_phases::select_typecheck_report(
        args.frontend_inference(),
        &compilation_source,
        parse_only,
    )?;
    frontend_phases::publish_traits(args.frontend_traits(), &compilation_source, &typeck_report)?;
    let frontend_phases::MetadataState {
        flow_metrics: _flow_metrics,
        bridge_signal: _bridge_signal,
        stage_payload,
        mut artifacts,
        parse_result,
        stream_meta,
        runconfig_summary,
        runconfig_top_level,
        compile_capability_stage: _compile_capability_stage,
        runtime_effective_grants: _runtime_effective_grants,
    } = frontend_phases::prepare_metadata(
        args.frontend_metadata(),
        &compilation_source,
        &result,
        &typeck_report,
        &stream_flow_state,
    )?;
    let diagnostics_context = DiagnosticBuildContext {
        args: args.diagnostic_cli(),
        input_path: &input_path,
        source,
        run_config: &result.run_config,
        runconfig_summary: &runconfig_summary,
        flow: &stream_flow_state,
        stage_payload: &stage_payload,
    };
    let frontend_phases::DiagnosticGroups {
        mut diagnostics_entries,
        type_diagnostics: _type_diagnostics,
        manifest_diagnostics: _manifest_diagnostics,
    } = frontend_phases::collect_diagnostic_groups(
        &result,
        &typeck_report,
        &diagnostics_context,
        &compilation_source,
        parse_only,
        args.manifest.as_ref(),
    );
    for module in &additional_source_modules.diagnostics {
        let context = DiagnosticBuildContext {
            args: args.diagnostic_cli(),
            input_path: module.path,
            source: &module.text,
            ..diagnostics_context
        };
        diagnostics_entries.extend(super::parser_diagnostics::build_parser_diagnostics(
            &module.entries,
            &[],
            &[],
            &context,
        ));
    }
    if args.validate_manifest_capabilities
        && !super::diagnostic_policy::diagnostics_have_errors(&diagnostics_entries)
    {
        if let Some(manifest) = &args.manifest {
            if let Err(diagnostic) = reml_runtime_core::config::validate_manifest_capabilities(
                manifest,
                args.runtime_capabilities
                    .iter()
                    .map(|capability| capability.id().as_str()),
            ) {
                let mut diagnostic = diagnostic.into_json();
                diagnostic["stage"] = "manifest_effective".into();
                diagnostics_entries.push(diagnostic);
            }
        }
    }
    let frontend_phases::ProcessedDiagnostics {
        diagnostics_entries,
        unfiltered_exit_code,
        warning_is_failure,
        can_publish_mir,
        test_audit_events,
        filter_stats,
        test_diags: _test_diags,
    } = frontend_phases::process_diagnostics(
        diagnostics_entries,
        parse_only,
        syntax_accepted,
        &typeck_report,
        frontend_phases::RuntimeRequest {
            enabled: args.runtime_phase_enabled,
            run_config: &result.run_config,
            input: &physical_input_path,
        },
        args.frontend_diagnostic_policy(),
    );
    let diagnostics_json = Value::Array(diagnostics_entries.clone());
    frontend_completion::publish_parse_debug(
        args.parse_debug_output.as_deref(),
        parser_output::ParseDebugSnapshot {
            runconfig: &runconfig_top_level,
            input: &input_path,
            diagnostics: &diagnostics_json,
            parse_result: &parse_result,
            stream_meta: &stream_meta,
        },
    )?;

    let observation = artifact_output::ObservationInputs {
        metrics: &typeck_report.metrics,
        functions: &typeck_report.functions,
        violations: &typeck_report.violations,
        module: &typeck_report.typed_module,
        used_impls: &typeck_report.used_impls,
    };
    frontend_phases::publish_outputs(
        args.frontend_publication(),
        &compilation_source,
        &typeck_report,
        &mut artifacts,
        &observation,
        &stage_payload,
        can_publish_mir,
    )?;

    frontend_completion::publish_dualwrite(
        dualwrite,
        frontend_completion::DualwriteInput {
            observation: &observation,
            config: &args.typecheck_config,
            artifacts: &artifacts,
            stage_payload: &stage_payload,
            result: &result,
            runconfig_top_level: &runconfig_top_level,
        },
    )?;

    let finished_at = formatter::current_timestamp();
    Ok(frontend_completion::build_result(
        args.completion_request(),
        frontend_completion::CompletionInput {
            input_path,
            source: shared_source,
            module: result.value.as_ref(),
            started_at: &started_at,
            finished_at: &finished_at,
            runconfig_top_level: &runconfig_top_level,
            parse_result: &parse_result,
            stream_meta: &stream_meta,
            diagnostics_entries,
            filter_stats: &filter_stats,
            warning_is_failure,
            unfiltered_exit_code,
            stage_payload: &stage_payload,
            test_audit_events,
        },
    ))
}

/// Builds the standard library catalogs that type checking reads while the main thread parses.
///
/// Uses at most three helper threads and none on a single-core host, where there is nothing
/// to overlap with.
fn prewarm_stdlib_catalogs() {
    let helpers = std::thread::available_parallelism()
        .map_or(0, |cores| cores.get().saturating_sub(1))
        .min(3);
    if helpers > 0 {
        reml_contracts::stdlib::v3::prewarm_startup_catalogs(helpers);
    }
}
