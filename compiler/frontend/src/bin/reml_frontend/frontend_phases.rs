//! Connects frontend phases using narrowly borrowed inputs and returns owned state to the caller without extra clones.
use super::artifact_output;
use super::diagnostic_context::DiagnosticBuildContext;
use super::diagnostic_pipeline;
use super::diagnostic_pipeline::FilterStats;
use super::diagnostic_policy::{
    determine_exit_code, diagnostics_have_errors, diagnostics_have_warnings,
};
use super::frontend_inference;
use super::mir_preparation;
use super::mir_publication;
use super::parser_diagnostics::build_parser_diagnostics;
use super::parser_output;
use super::parser_output::write_parser_trace_file;
use super::runconfig_metadata;
use super::runconfig_metadata::{build_runconfig_summary, build_runconfig_top_level};
use super::telemetry_output::emit_telemetry_outputs;
use super::telemetry_output::TelemetryRequest;
use super::trait_publication;
use super::type_diagnostics::build_type_diagnostics;
use super::typeck_artifacts::TypeckArtifacts;
use reml_frontend::{
    diagnostic::{
        filter::{AuditPolicy, DiagnosticFilter},
        StageAuditPayload,
    },
    output::cli::CliExitCode,
    parser::{ast::Module, path_syntax::PathSyntaxNode, ParseResult, RunConfig},
    streaming::{RuntimeBridgeSignal, StreamFlowMetrics, StreamFlowState},
    typeck::{
        uses_embedded_module, RuntimeCapability, TypecheckConfig, TypecheckDriver, TypecheckReport,
    },
};
use reml_runtime::test as runtime_test;
use reml_runtime_core::audit::AuditEvent;
use reml_runtime_core::config::ValidatedManifest;
use serde_json::Value;
use std::path::{Path, PathBuf};
pub(super) struct CompilationSource<'a> {
    pub(super) module: Option<&'a Module>,
    pub(super) input: &'a Path,
    pub(super) physical_input: &'a Path,
    pub(super) text: &'a str,
    pub(super) source_modules: &'a [PathBuf],
    pub(super) additional: &'a [(String, Module)],
    pub(super) additional_texts: &'a [String],
    pub(super) entry_path_syntax: &'a [PathSyntaxNode],
    pub(super) additional_path_syntax: &'a [Vec<PathSyntaxNode>],
}
pub(super) struct InferenceRequest<'a> {
    pub(super) config: &'a TypecheckConfig,
    pub(super) lock_path: Option<&'a Path>,
    pub(super) artifact_paths: &'a [PathBuf],
}
pub(super) struct TraitPublicationRequest<'a> {
    pub(super) output: Option<&'a Path>,
    pub(super) identity: Option<&'a Path>,
    pub(super) code_output: Option<&'a Path>,
}
pub(super) struct MetadataRequest<'a> {
    pub(super) config: &'a TypecheckConfig,
    pub(super) capabilities: &'a [RuntimeCapability],
    pub(super) summary_metadata: runconfig_metadata::MetadataInput<'a>,
    pub(super) top_metadata: runconfig_metadata::MetadataInput<'a>,
    pub(super) trace_output: Option<&'a Path>,
}
/// Returns the caller's original owned state without extra clones for immediate destructuring in the same scope.
pub(super) struct MetadataState {
    pub(super) flow_metrics: StreamFlowMetrics,
    pub(super) bridge_signal: Option<RuntimeBridgeSignal>,
    pub(super) stage_payload: StageAuditPayload,
    pub(super) artifacts: TypeckArtifacts,
    pub(super) parse_result: Value,
    pub(super) stream_meta: Value,
    pub(super) runconfig_summary: Value,
    pub(super) runconfig_top_level: Value,
    pub(super) compile_capability_stage: String,
    pub(super) runtime_effective_grants: Vec<String>,
}
pub(super) struct DiagnosticGroups {
    pub(super) diagnostics_entries: Vec<Value>,
    pub(super) type_diagnostics: Vec<Value>,
    pub(super) manifest_diagnostics: Vec<Value>,
}
pub(super) struct RuntimeRequest<'a> {
    pub(super) enabled: bool,
    pub(super) run_config: &'a RunConfig,
    pub(super) input: &'a Path,
}
pub(super) struct DiagnosticPolicy<'a> {
    pub(super) fail_on_warning: bool,
    pub(super) filter: Option<&'a DiagnosticFilter>,
    pub(super) audit: Option<&'a AuditPolicy>,
}
pub(super) struct ProcessedDiagnostics {
    pub(super) diagnostics_entries: Vec<Value>,
    pub(super) unfiltered_exit_code: CliExitCode,
    pub(super) warning_is_failure: bool,
    pub(super) can_publish_mir: bool,
    pub(super) test_audit_events: Vec<AuditEvent>,
    pub(super) filter_stats: FilterStats,
    pub(super) test_diags: Vec<Value>,
}
pub(super) struct PublicationRequest<'a> {
    pub(super) ast: Option<&'a Path>,
    pub(super) typed_ast: Option<&'a Path>,
    pub(super) mir: Option<&'a Path>,
    pub(super) manifest: Option<&'a ValidatedManifest>,
    pub(super) environment_paths: &'a [PathBuf],
    pub(super) code_paths: &'a [PathBuf],
    pub(super) test_identifier: Option<&'a str>,
    pub(super) typecheck_config: &'a TypecheckConfig,
    pub(super) after_mir: artifact_output::TypeckOutputPaths<'a>,
    pub(super) telemetry: &'a [TelemetryRequest],
}

pub(super) fn select_typecheck_report(
    request: InferenceRequest<'_>,
    source: &CompilationSource<'_>,
    parse_only: bool,
) -> Result<TypecheckReport, Box<dyn std::error::Error>> {
    if !parse_only && request.lock_path.is_none() {
        if let Some(report) = frontend_inference::require_package_lock(source)? {
            return Ok(report);
        }
    }
    Ok(if parse_only {
        TypecheckReport::default()
    } else if let Some(lock_path) = request.lock_path {
        frontend_inference::infer_from_package_lock(
            source,
            request.config,
            lock_path,
            request.artifact_paths,
        )?
    } else if !source.additional.is_empty()
        // 公開する署名は原文から既定値を写すため、内蔵モジュールを使う単独のファイルも原文と一緒に渡す。
        || source.module.is_some_and(uses_embedded_module)
    {
        frontend_inference::infer_from_source_set(source, request.config, None)?
    } else if source.module.is_some() {
        TypecheckDriver::infer_module(source.module, request.config)
    } else {
        TypecheckReport::default()
    })
}

pub(super) fn publish_traits(
    request: TraitPublicationRequest<'_>,
    source: &CompilationSource<'_>,
    report: &TypecheckReport,
) -> Result<(), Box<dyn std::error::Error>> {
    if let (Some(output_path), Some(identity_path)) = (request.output, request.identity) {
        if report.can_publish_mir() {
            trait_publication::publish_generated_artifacts(
                source,
                report,
                output_path,
                identity_path,
                request.code_output,
            )?;
        }
    }
    Ok(())
}

fn apply_mir_metadata(
    artifacts: &mut TypeckArtifacts,
    source: &CompilationSource<'_>,
    run_config: &RunConfig,
    runconfig_top_level: &Value,
    compile_capability_stage: &str,
    compile_capability_source: &str,
    runtime_effective_grants: &[String],
) -> Result<(), Box<dyn std::error::Error>> {
    artifacts.mir.apply_capability_grants_with_source(
        compile_capability_stage,
        Some(compile_capability_source),
        runtime_effective_grants,
    );
    artifacts.debug.mir.apply_capability_grants_with_source(
        compile_capability_stage,
        Some(compile_capability_source),
        runtime_effective_grants,
    );
    let mir_debug = mir_preparation::build_debug_info(
        &artifacts.mir,
        source.module,
        source.input,
        source.physical_input,
        source.text,
        source.source_modules,
        source.additional,
    )?;
    mir_preparation::apply_run_metadata(&mut artifacts.mir, runconfig_top_level, run_config);
    artifacts.mir.debug = Some(mir_debug.clone());
    artifacts.debug.mir.run_config = Some(runconfig_top_level.clone());
    artifacts.debug.mir.diagnostics_metadata = artifacts.mir.diagnostics_metadata.clone();
    artifacts.debug.mir.debug = Some(mir_debug);
    Ok(())
}

pub(super) fn prepare_metadata(
    request: MetadataRequest<'_>,
    source: &CompilationSource<'_>,
    result: &ParseResult<Module>,
    report: &TypecheckReport,
    flow: &StreamFlowState,
) -> Result<MetadataState, Box<dyn std::error::Error>> {
    let flow_metrics = result
        .stream_flow_state
        .as_ref()
        .map(|state| state.metrics())
        .unwrap_or_default();
    let bridge_signal = result
        .stream_flow_state
        .as_ref()
        .and_then(|state| state.latest_bridge_signal());
    let stage_payload = StageAuditPayload::new(
        &request.config.effect_context,
        request.capabilities,
        bridge_signal.clone(),
    );
    let mut artifacts = TypeckArtifacts::new(source.input, report, request.config, &stage_payload);
    let parse_result = parser_output::parse_result_payload(result);
    if let Some(path) = request.trace_output {
        if let Err(error) = write_parser_trace_file(path, &result.trace_events) {
            eprintln!("[TRACE] トレースイベントの出力に失敗しました: {error}");
        }
    }

    let stream_meta = parser_output::stream_meta_payload(
        &result.stream_metrics,
        &flow_metrics,
        bridge_signal.as_ref(),
        result.run_config.packrat,
    );
    let runconfig_summary =
        build_runconfig_summary(&result.run_config, &request.summary_metadata, flow);
    let runconfig_top_level =
        build_runconfig_top_level(&result.run_config, &request.top_metadata, flow);
    let compile_capability_stage = request
        .config
        .attribute_capability_grant_stage()
        .as_str()
        .to_string();
    let runtime_effective_grants = request
        .capabilities
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>();
    apply_mir_metadata(
        &mut artifacts,
        source,
        &result.run_config,
        &runconfig_top_level,
        &compile_capability_stage,
        request.config.attribute_capability_grant_source(),
        &runtime_effective_grants,
    )?;
    Ok(MetadataState {
        flow_metrics,
        bridge_signal,
        stage_payload,
        artifacts,
        parse_result,
        stream_meta,
        runconfig_summary,
        runconfig_top_level,
        compile_capability_stage,
        runtime_effective_grants,
    })
}

pub(super) fn collect_diagnostic_groups(
    result: &ParseResult<Module>,
    report: &TypecheckReport,
    context: &DiagnosticBuildContext<'_>,
    source: &CompilationSource<'_>,
    parse_only: bool,
    manifest: Option<&ValidatedManifest>,
) -> DiagnosticGroups {
    let mut diagnostics_entries = build_parser_diagnostics(
        &result.diagnostics,
        &result.trace_events,
        &result.span_trace,
        context,
    );
    let mut type_diagnostics = if parse_only {
        Vec::new()
    } else {
        build_type_diagnostics(report, context, Some(source))
    };
    let mut manifest_diagnostics = Vec::new();
    if let Some(manifest) = manifest {
        diagnostic_pipeline::append_manifest_diagnostics(
            manifest,
            source,
            &mut manifest_diagnostics,
        );
    }
    diagnostics_entries.append(&mut type_diagnostics);
    diagnostics_entries.append(&mut manifest_diagnostics);
    DiagnosticGroups {
        diagnostics_entries,
        type_diagnostics,
        manifest_diagnostics,
    }
}

pub(super) fn process_diagnostics(
    mut diagnostics_entries: Vec<Value>,
    parse_only: bool,
    syntax_accepted: bool,
    report: &TypecheckReport,
    runtime: RuntimeRequest<'_>,
    policy: DiagnosticPolicy<'_>,
) -> ProcessedDiagnostics {
    let warning_is_failure =
        policy.fail_on_warning && diagnostics_have_warnings(&diagnostics_entries);
    if syntax_accepted
        && !parse_only
        && report.can_publish_mir()
        && !diagnostics_have_errors(&diagnostics_entries)
        && !warning_is_failure
        && runtime.enabled
    {
        diagnostic_pipeline::append_runtime_diagnostics(
            runtime.run_config,
            runtime.input,
            &mut diagnostics_entries,
        );
    }
    let mut test_diags = diagnostic_pipeline::take_test_diagnostics();
    diagnostics_entries.append(&mut test_diags);
    let diagnostic_exit_code = determine_exit_code(&diagnostics_entries);
    let unfiltered_exit_code = if !syntax_accepted {
        CliExitCode::failure()
    } else if parse_only && diagnostic_exit_code == CliExitCode::warning() {
        CliExitCode::success()
    } else {
        diagnostic_exit_code
    };
    let warning_is_failure =
        policy.fail_on_warning && diagnostics_have_warnings(&diagnostics_entries);
    let can_publish_mir = syntax_accepted
        && !parse_only
        && report.can_publish_mir()
        && !diagnostics_have_errors(&diagnostics_entries)
        && !warning_is_failure;
    let test_audit_events = runtime_test::take_test_audit_events();
    let mut filter_stats = FilterStats::default();
    if let Some(filter) = policy.filter {
        diagnostics_entries =
            diagnostic_pipeline::filter_diagnostics(diagnostics_entries, filter, &mut filter_stats);
    }
    if let Some(policy) = policy.audit {
        diagnostic_pipeline::apply_audit_policy(
            &mut diagnostics_entries,
            policy,
            &mut filter_stats,
        );
    }
    ProcessedDiagnostics {
        diagnostics_entries,
        unfiltered_exit_code,
        warning_is_failure,
        can_publish_mir,
        test_audit_events,
        filter_stats,
        test_diags,
    }
}

pub(super) fn publish_outputs(
    request: PublicationRequest<'_>,
    source: &CompilationSource<'_>,
    report: &TypecheckReport,
    artifacts: &mut TypeckArtifacts,
    observation: &artifact_output::ObservationInputs<'_>,
    stage: &StageAuditPayload,
    can_publish_mir: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    artifact_output::publish_before_mir(
        request.ast,
        request.typed_ast,
        source.module,
        &artifacts.typed_ast,
    )?;

    if let Some(path) = request.mir {
        if can_publish_mir {
            mir_publication::publish_mir(
                mir_publication::MirPublication {
                    output: path,
                    environment_paths: request.environment_paths,
                    code_paths: request.code_paths,
                    required_package_code: &artifacts.required_package_code,
                    package_link_order: report
                        .resolved_package()
                        .map(|context| context.link_order.as_slice()),
                    test_identifier: request.test_identifier,
                    typecheck_config: request.typecheck_config,
                    manifest: request.manifest,
                    report,
                },
                source,
                &artifacts.typed_ast.module,
                &mut artifacts.mir,
            )?;
        }
    }
    artifact_output::publish_after_mir(
        request.after_mir,
        &artifacts.constraints,
        &artifacts.debug,
        observation,
        stage,
    )?;

    emit_telemetry_outputs(request.telemetry, report, source.input)?;

    Ok(())
}
