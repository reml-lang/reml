//! Runs the Cranelift JIT engine via `reml_frontend` and the isolated `__cranelift-jit-run` child.
use super::super::run_build_arguments::ArtifactArguments;
use super::{settings::ExecutionSettings, source::EngineSource, target::EngineTarget};
use reml_contracts::execution::{
    ExecutionAvailabilityPhase, ExecutionCacheStatus, ExecutionCompatibility, ExecutionDiagnostic,
    ExecutionEngineId, ExecutionOutcome, ExecutionStageTiming, ExecutionTerminationKind,
};

#[cfg(feature = "cranelift-jit")]
pub(super) fn run(
    input: EngineSource,
    settings: ExecutionSettings,
    artifact: ArtifactArguments,
    target: EngineTarget,
) -> ExecutionOutcome {
    use super::super::{engine_problem, CompileRunToolchain};
    use std::process::Command;
    use std::time::Instant;

    let toolchain = match CompileRunToolchain::discover() {
        Ok(value) => value,
        Err(message) => {
            return super::output::unavailable(
                ExecutionEngineId::CraneliftJit,
                settings.profile,
                &target.target,
                engine_problem(
                    ExecutionAvailabilityPhase::ToolchainDiscovery,
                    "execution.cranelift_jit.frontend_unavailable",
                    "reml_frontend",
                    message,
                ),
            );
        }
    };
    let executor = match std::env::current_exe() {
        Ok(path) => path,
        Err(error) => {
            return super::output::unavailable(
                ExecutionEngineId::CraneliftJit,
                settings.profile,
                &target.target,
                engine_problem(
                    ExecutionAvailabilityPhase::ToolchainDiscovery,
                    "execution.cranelift_jit.executor_unavailable",
                    "reml",
                    error.to_string(),
                ),
            );
        }
    };
    let temp = match tempfile::Builder::new().prefix("reml-cjit-").tempdir() {
        Ok(dir) => dir,
        Err(error) => {
            return super::output::unavailable(
                ExecutionEngineId::CraneliftJit,
                settings.profile,
                &target.target,
                engine_problem(
                    ExecutionAvailabilityPhase::ToolchainDiscovery,
                    "execution.cranelift_jit.tempdir_failed",
                    "tempdir",
                    error.to_string(),
                ),
            );
        }
    };
    let mir_path = temp.path().join("module.mir.json");
    let mut fe_cmd = Command::new(&toolchain.frontend);
    fe_cmd.arg("--emit-mir").arg(&mir_path);
    if let Some(cache_dir) = artifact.cache_directory.as_deref() {
        fe_cmd
            .arg("--incremental-cache-dir")
            .arg(cache_dir.join("incremental").join("frontend"));
    }
    for source_module in &input.source_modules {
        fe_cmd.arg("--source-module").arg(source_module);
    }
    fe_cmd.arg(&input.source);

    let mut timings = Vec::new();
    let fe_started = Instant::now();
    let fe_out = match fe_cmd.output() {
        Ok(out) => out,
        Err(error) => {
            return ExecutionOutcome {
                compatibility: ExecutionCompatibility::current("0.0.0"),
                engine: ExecutionEngineId::CraneliftJit,
                profile: settings.profile,
                target: target.target,
                termination: ExecutionTerminationKind::Rejected,
                exit_status: None,
                signal: None,
                stdout: String::new(),
                stderr: error.to_string(),
                diagnostics: vec![ExecutionDiagnostic {
                    code: "execution.aot.frontend_failed".into(),
                    message: error.to_string(),
                    stage: Some("frontend".into()),
                    details: Default::default(),
                }],
                audit: Vec::new(),
                timings,
                artifact_directory: None,
                cache_key: None,
                cache_status: ExecutionCacheStatus::Disabled,
            };
        }
    };
    timings.push(ExecutionStageTiming {
        stage: "frontend".into(),
        elapsed_ns: u64::try_from(fe_started.elapsed().as_nanos()).unwrap_or(u64::MAX),
    });
    if !fe_out.status.success() {
        return ExecutionOutcome {
            compatibility: ExecutionCompatibility::current("0.0.0"),
            engine: ExecutionEngineId::CraneliftJit,
            profile: settings.profile,
            target: target.target,
            termination: ExecutionTerminationKind::Rejected,
            exit_status: fe_out.status.code(),
            signal: None,
            stdout: String::from_utf8_lossy(&fe_out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&fe_out.stderr).into_owned(),
            diagnostics: vec![ExecutionDiagnostic {
                code: "execution.aot.frontend_failed".into(),
                message: "frontend failed".into(),
                stage: Some("frontend".into()),
                details: Default::default(),
            }],
            audit: Vec::new(),
            timings,
            artifact_directory: None,
            cache_key: None,
            cache_status: ExecutionCacheStatus::Disabled,
        };
    }

    let jit_started = Instant::now();
    let jit_out = match reml_execution::native_aot::run_cranelift_jit_isolated(
        &executor,
        &mir_path,
        "0",
        settings.timeout_ms,
    ) {
        Ok(out) => out,
        Err(error) => {
            return ExecutionOutcome {
                compatibility: ExecutionCompatibility::current("0.0.0"),
                engine: ExecutionEngineId::CraneliftJit,
                profile: settings.profile,
                target: target.target,
                termination: ExecutionTerminationKind::InternalFailure,
                exit_status: None,
                signal: None,
                stdout: String::new(),
                stderr: error.to_string(),
                diagnostics: vec![ExecutionDiagnostic {
                    code: "execution.cranelift_jit.launch_failed".into(),
                    message: error.to_string(),
                    stage: Some("cranelift_jit".into()),
                    details: Default::default(),
                }],
                audit: Vec::new(),
                timings,
                artifact_directory: None,
                cache_key: None,
                cache_status: ExecutionCacheStatus::Disabled,
            };
        }
    };
    timings.push(ExecutionStageTiming {
        stage: "cranelift_jit".into(),
        elapsed_ns: u64::try_from(jit_started.elapsed().as_nanos()).unwrap_or(u64::MAX),
    });

    let termination = if jit_out.timed_out {
        ExecutionTerminationKind::TimedOut
    } else if jit_out.status.code().is_some() {
        ExecutionTerminationKind::Exited
    } else {
        ExecutionTerminationKind::Signaled
    };

    ExecutionOutcome {
        compatibility: ExecutionCompatibility::current("0.0.0"),
        engine: ExecutionEngineId::CraneliftJit,
        profile: settings.profile,
        target: target.target,
        termination,
        exit_status: jit_out.status.code(),
        signal: None,
        stdout: String::from_utf8_lossy(&jit_out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&jit_out.stderr).into_owned(),
        diagnostics: Vec::new(),
        audit: vec![
            serde_json::json!({"event": "execution.started", "engine": "cranelift_jit"}),
            serde_json::json!({"event": "execution.completed", "engine": "cranelift_jit"}),
        ],
        timings,
        artifact_directory: None,
        cache_key: None,
        cache_status: ExecutionCacheStatus::Disabled,
    }
}

#[cfg(not(feature = "cranelift-jit"))]
pub(super) fn run(
    _input: EngineSource,
    settings: ExecutionSettings,
    _artifact: ArtifactArguments,
    target: EngineTarget,
) -> ExecutionOutcome {
    super::output::unavailable(
        ExecutionEngineId::CraneliftJit,
        settings.profile,
        &target.target,
        super::super::engine_problem(
            ExecutionAvailabilityPhase::ToolchainDiscovery,
            "execution.cranelift_jit.feature_disabled",
            "cranelift-jit",
            "このバイナリは `--features cranelift-jit` なしでビルドされています",
        ),
    )
}
