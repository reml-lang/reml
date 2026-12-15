//! Preserve JIT discovery/preflight before artifact rejection, then project ORC/lli requests.
use super::super::run_build_arguments::{ArtifactArguments, JitArguments};
use super::super::{
    compile_toolchain_problem, engine_problem, fail, orc_preflight_problem, run_lli, run_orc,
    CompileRunToolchain, ExecutionOutcome, LliOptions, LliToolchain, OrcOptions, OrcToolchain,
    PathBuf,
};
use super::{settings::ExecutionSettings, source::EngineSource, target::EngineTarget};
use reml_contracts::execution::{
    ExecutionAvailabilityPhase, ExecutionAvailabilityProblem, ExecutionEngineId,
};

pub(super) fn run(
    input: EngineSource,
    settings: ExecutionSettings,
    artifact: ArtifactArguments,
    target: EngineTarget,
    arguments: JitArguments,
) -> ExecutionOutcome {
    let toolchain = match discover(&arguments.jit_driver) {
        Ok(toolchain) => toolchain,
        Err(problem) => {
            return super::output::unavailable(
                ExecutionEngineId::LlvmJit,
                settings.profile,
                &target.target,
                problem,
            );
        }
    };
    check_artifacts(&artifact);
    let (jit_driver, jit_options) = options(input, settings, target.target, arguments);
    execute(jit_options, toolchain, &jit_driver)
}

fn discover(jit_driver: &str) -> Result<CompileRunToolchain, ExecutionAvailabilityProblem> {
    let discovered_toolchain = CompileRunToolchain::discover();
    if jit_driver == "orc" {
        if let Some(problem) = orc_preflight_problem(discovered_toolchain.as_ref()) {
            return Err(problem);
        }
    }
    let unavailable_compiler = |message| {
        engine_problem(
            ExecutionAvailabilityPhase::ToolchainDiscovery,
            "execution.jit.compiler_unavailable",
            "jit-compiler-toolchain",
            message,
        )
    };
    let toolchain = discovered_toolchain.map_err(unavailable_compiler)?;
    if jit_driver != "orc" {
        if let Some(problem) = compile_toolchain_problem(&toolchain, false) {
            return Err(unavailable_compiler(problem));
        }
    }
    Ok(toolchain)
}

fn check_artifacts(artifact: &ArtifactArguments) {
    if artifact.keep_artifacts.is_some()
        || artifact.cache_directory.is_some()
        || !artifact.dependencies.is_empty()
        || artifact.trait_lock.is_some()
        || !artifact.trait_artifacts.is_empty()
        || !artifact.trait_code_artifacts.is_empty()
    {
        fail("llvm_jit feasibility lane does not accept AOT artifact/cache options".into());
    }
}

fn options(
    input: EngineSource,
    settings: ExecutionSettings,
    target: String,
    arguments: JitArguments,
) -> (String, OrcOptions) {
    let jit_options = OrcOptions {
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
        inherit_environment: settings.inherit_environment,
        capabilities: settings.capabilities,
        required_features: settings.required_features.clone(),
        allowed_symbols: arguments.allowed_jit_symbols,
        timeout_ms: settings.timeout_ms,
        stage_timeout_ms: settings.stage_timeout_ms,
        isolation: arguments.jit_isolation,
        materialization: arguments.jit_materialization,
        experimental_effects: settings.experimental_effects,
        production_lints: settings.production_lints,
    };
    (arguments.jit_driver, jit_options)
}

fn execute(
    jit_options: OrcOptions,
    toolchain: CompileRunToolchain,
    jit_driver: &str,
) -> ExecutionOutcome {
    if jit_driver == "lli" {
        let lli = std::env::var_os("REML_LLI")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("lli"));
        run_lli(
            &LliOptions {
                source: jit_options.source,
                source_modules: jit_options.source_modules,
                manifest: jit_options.manifest,
                frontend_arguments: jit_options.frontend_arguments,
                source_label: jit_options.source_label,
                compiler_version: jit_options.compiler_version,
                profile: jit_options.profile,
                target: jit_options.target,
                program_args: jit_options.program_args,
                environment: jit_options.environment,
                inherit_environment: jit_options.inherit_environment,
                capabilities: jit_options.capabilities,
                required_features: jit_options.required_features,
                timeout_ms: jit_options.timeout_ms,
                stage_timeout_ms: jit_options.stage_timeout_ms,
                experimental_effects: jit_options.experimental_effects,
                production_lints: jit_options.production_lints,
            },
            &LliToolchain {
                frontend: toolchain.frontend,
                backend: toolchain.backend,
                lli,
                linker: toolchain.linker,
                runtime_native: toolchain.runtime_native,
                runtime_rust: toolchain.runtime_rust,
            },
        )
    } else {
        run_orc(
            &jit_options,
            &OrcToolchain {
                frontend: toolchain.frontend,
                backend: toolchain.backend,
                executor: std::env::current_exe()
                    .unwrap_or_else(|error| fail(error.to_string()))
                    .with_file_name("reml_orc_executor"),
            },
        )
    }
}
