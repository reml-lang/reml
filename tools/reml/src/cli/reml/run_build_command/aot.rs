//! Build the AOT request, then select its target adapter.
use super::super::run_build_arguments::ArtifactArguments;
use super::super::{
    aot_preflight_problem, compile_and_run, compile_and_run_core_wasm,
    compile_and_run_library_component, compile_and_run_wasi_command_component,
    compile_core_reactor_module, compile_library_component, compile_native_artifact,
    compile_wasi_command_component, fail, BuildArtifactRequest, CompileRunOptions,
    CompileRunToolchain, CoreWasmToolchain, ExecutionOutcome, PathBuf, WasiCommandRunOptions,
};
use super::{
    artifact::BuildPolicy, settings::ExecutionSettings, source::EngineSource, target::EngineTarget,
};
use reml_contracts::execution::{ExecutionEngineId, ExecutionEntryModel};
use reml_execution::native_aot::NativeBackend;
use std::path::Path;

pub(super) fn run(
    input: EngineSource,
    settings: ExecutionSettings,
    artifact: ArtifactArguments,
    target: EngineTarget,
    build: &BuildPolicy,
    stdlib_revision: &str,
    temporary_trait_root: Option<&Path>,
    wasm_memory_bytes: Option<usize>,
) -> ExecutionOutcome {
    validate_request(&input, &settings, &artifact, build);
    let EngineTarget {
        target,
        requested_target,
        entry_model,
        wasi_preopen,
        wasi_stdin,
    } = target;
    let options = options(
        input,
        settings,
        artifact,
        target,
        stdlib_revision,
        temporary_trait_root,
        wasm_memory_bytes,
    );
    execute(
        options,
        &requested_target,
        entry_model,
        wasi_preopen,
        wasi_stdin,
        build.only,
    )
}

fn validate_request(
    input: &EngineSource,
    settings: &ExecutionSettings,
    artifact: &ArtifactArguments,
    build: &BuildPolicy,
) {
    if let Some(artifact_kind) = build.artifact_kind {
        BuildArtifactRequest {
            source: input.source.to_string_lossy().into_owned(),
            compiler_version: "0.0.0".into(),
            profile: build.profile.clone(),
            target: build.canonical_target,
            artifact_kind,
            optimization: Some(artifact.optimization.clone()),
            capabilities: settings.capabilities.clone(),
            dependencies: artifact
                .dependencies
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
        }
        .validate()
        .unwrap_or_else(|code| fail(code.into()));
    }
}

fn options(
    input: EngineSource,
    settings: ExecutionSettings,
    artifact: ArtifactArguments,
    target: String,
    stdlib_revision: &str,
    temporary_trait_root: Option<&Path>,
    wasm_memory_bytes: Option<usize>,
) -> CompileRunOptions {
    CompileRunOptions {
        source: input.source,
        source_modules: input.source_modules.clone(),
        manifest: input.manifest,
        frontend_arguments: input.frontend_arguments,
        source_label: input.source_label,
        source_workspace: input.source_workspace,
        compiler_version: "0.0.0".into(),
        profile: settings.profile,
        target,
        optimization: artifact.optimization,
        native_aot: artifact.native_aot,
        program_args: input.program_args,
        environment: settings.environment,
        inherit_environment: settings.inherit_environment,
        capabilities: settings.capabilities,
        required_features: settings.required_features,
        timeout_ms: settings.timeout_ms,
        stage_timeout_ms: settings.stage_timeout_ms,
        keep_artifacts: artifact.keep_artifacts,
        cache_directory: artifact.cache_directory,
        dependencies: artifact.dependencies,
        trait_lock: artifact.trait_lock,
        trait_artifacts: artifact.trait_artifacts,
        trait_code_artifacts: artifact.trait_code_artifacts,
        temporary_trait_root: temporary_trait_root.map(Path::to_path_buf),
        stdlib_revision: stdlib_revision.to_owned(),
        plugin_identities: Vec::new(),
        cpu_features: Vec::new(),
        sanitizer: None,
        experimental_effects: settings.experimental_effects,
        production_lints: settings.production_lints,
        test_harness: None,
        wasm_memory_bytes,
    }
}

fn execute(
    options: CompileRunOptions,
    requested_target: &str,
    entry_model: ExecutionEntryModel,
    wasi_preopen: Option<(PathBuf, String)>,
    wasi_stdin: Vec<u8>,
    build_only: bool,
) -> ExecutionOutcome {
    if requested_target == "wasm32-unknown-unknown" {
        if build_only {
            compile_core_reactor_module(&options, &CoreWasmToolchain::discover())
        } else {
            compile_and_run_core_wasm(&options, &CoreWasmToolchain::discover())
        }
    } else if requested_target == "wasm32-wasip2" && entry_model == ExecutionEntryModel::Command {
        let (preopen_host, preopen_guest) =
            wasi_preopen.map_or((None, ".".into()), |(host, guest)| (Some(host), guest));
        let wasi_options = WasiCommandRunOptions {
            preopen_host,
            preopen_guest,
            stdin: wasi_stdin,
            stdout_limit: 1024 * 1024,
        };
        if build_only {
            compile_wasi_command_component(&options, &CoreWasmToolchain::discover(), &wasi_options)
        } else {
            compile_and_run_wasi_command_component(
                &options,
                &CoreWasmToolchain::discover(),
                &wasi_options,
            )
        }
    } else if requested_target == "wasm32-wasip2" {
        if build_only {
            compile_library_component(&options, &CoreWasmToolchain::discover())
        } else {
            compile_and_run_library_component(&options, &CoreWasmToolchain::discover())
        }
    } else {
        let toolchain = CompileRunToolchain::discover();
        if let Some(problem) = aot_preflight_problem(
            toolchain.as_ref(),
            options.native_aot.backend == NativeBackend::Llvm,
        ) {
            return super::output::unavailable(
                ExecutionEngineId::Aot,
                options.profile,
                &options.target,
                problem,
            );
        }
        let toolchain = toolchain.expect("successful AOT preflight");
        if build_only {
            compile_native_artifact(&options, &toolchain)
        } else {
            compile_and_run(&options, &toolchain)
        }
    }
}
