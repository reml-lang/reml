//! Project MIR budgets/debug state without the AOT/JIT artifact state.
use super::super::run_build_arguments::{
    ArtifactArguments, JitArguments, MirDebugArguments, MirResourceArguments,
};
use super::super::{
    budget_from_cli, fail, run_mir_source, ExecutionOutcome, MirRunOptions, MirToolchain,
};
use super::{settings::ExecutionSettings, source::EngineSource, target::EngineTarget};

pub(super) struct MirConfiguration {
    pub(super) resource: MirResourceArguments,
    pub(super) debug: MirDebugArguments,
    pub(super) baselines: reml_contracts::resource_limits::ResourceBaselines,
    pub(super) profiling: Option<super::super::profile_command::ProfileRequest>,
}

pub(super) fn run(
    input: EngineSource,
    settings: ExecutionSettings,
    artifact: ArtifactArguments,
    target: EngineTarget,
    jit: &JitArguments,
    mut configuration: MirConfiguration,
) -> ExecutionOutcome {
    check_artifacts(&artifact, jit);
    let profile = configuration.profiling.take();
    let options = options(input, settings, artifact, target.target, configuration);
    let toolchain = MirToolchain::discover();
    let Some(request) = profile else {
        return run_mir_source(&options, &toolchain);
    };
    let (observer, interval) = request.observer();
    let outcome = reml_execution::mir_run::run_mir_source_with_profile(
        &options,
        &toolchain,
        Some((&observer, interval)),
    );
    request
        .write(&observer, &outcome)
        .unwrap_or_else(|error| super::super::command_failed(error));
    outcome
}

fn check_artifacts(artifact: &ArtifactArguments, jit: &JitArguments) {
    if artifact.keep_artifacts.is_some()
        || !artifact.dependencies.is_empty()
        || !jit.allowed_jit_symbols.is_empty()
    {
        fail("mir engine does not accept AOT/JIT artifact or symbol options".into());
    }
}

fn options(
    input: EngineSource,
    settings: ExecutionSettings,
    artifact: ArtifactArguments,
    target: String,
    configuration: MirConfiguration,
) -> MirRunOptions {
    MirRunOptions {
        source: input.source,
        source_modules: input.source_modules,
        manifest: input.manifest,
        frontend_arguments: input.frontend_arguments,
        source_label: input.source_label,
        compiler_version: "0.0.0".into(),
        profile: settings.profile,
        target,
        program_args: input.program_args,
        environment: settings.environment,
        capabilities: settings.capabilities.into_iter().collect(),
        required_features: settings.required_features,
        trait_lock: artifact.trait_lock,
        trait_artifacts: artifact.trait_artifacts,
        trait_code_artifacts: artifact.trait_code_artifacts,
        stage_timeout_ms: settings.stage_timeout_ms,
        resource_baselines: configuration.baselines,
        budget: budget_from_cli(
            configuration.resource.mir_max_steps,
            configuration.resource.mir_max_call_depth,
            configuration.resource.mir_max_allocation_bytes,
            settings.timeout_ms.unwrap_or(30_000),
        ),
        trace: configuration.debug.mir_trace,
        max_trace_events: configuration.debug.mir_max_trace_events,
        break_expr_ids: configuration.debug.mir_break_expr_ids,
        source_breakpoints: configuration.debug.mir_source_breakpoints,
        step_mode: configuration.debug.mir_step_mode,
        step_reference_depth: configuration.debug.mir_step_reference_depth,
        deterministic_seed: configuration.debug.mir_seed,
        experimental_effects: settings.experimental_effects,
        production_lints: settings.production_lints,
    }
}
