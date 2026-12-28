use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use reml_contracts::execution::{
    ExecutionCompatibility, ExecutionEngineDescriptors, ExecutionEngineId, ExecutionEvent,
    ExecutionOutcome, ExecutionProfileId, EXECUTION_EVENT_SCHEMA,
};
use reml_mir::MirDebugInfo;
use serde::Deserialize;
use serde_json::Value;

use crate::protocol::{
    BuildRunResult, BuildStageResult, CheckResult, DebugBuildResult, EngineInspectionResult,
    ExecuteResult, ExecutionTaskResult, TaskIssue,
};

mod test_run;
pub(crate) use test_run::run_tests;

#[derive(Debug, Clone)]
struct CommandInvocation {
    program: String,
    args: Vec<String>,
}

#[derive(Debug, Clone)]
pub enum TaskProcessEvent {
    Started {
        stage: String,
        pid: u32,
        command: String,
        args: Vec<String>,
    },
    Exited {
        stage: String,
        pid: u32,
        exit_code: Option<i32>,
        success: bool,
    },
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunConfigurationOptions {
    pub args: Option<Vec<String>>,
    pub env: Option<std::collections::BTreeMap<String, String>>,
    pub cwd: Option<String>,
    pub stdin: Option<String>,
    pub timeout_ms: Option<u64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanonicalEngineOptions {
    pub optimization: Option<String>,
    pub cache_directory: Option<String>,
    pub keep_artifacts: Option<bool>,
    pub driver: Option<String>,
    pub isolation: Option<String>,
    pub materialization: Option<String>,
    pub allowed_symbols: Option<Vec<String>>,
    pub max_steps: Option<u64>,
    pub max_call_depth: Option<usize>,
    pub max_allocation_bytes: Option<u64>,
    pub trace: Option<bool>,
    pub max_trace_events: Option<usize>,
    pub deterministic_seed: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanonicalExecutionOptions {
    pub engine: ExecutionEngineId,
    #[serde(default = "normal_execution_profile")]
    pub profile: ExecutionProfileId,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: std::collections::BTreeMap<String, String>,
    pub cwd: Option<String>,
    pub stdin: Option<String>,
    pub timeout_ms: Option<u64>,
    #[serde(default)]
    pub inherit_environment: bool,
    #[serde(default)]
    pub engine_options: CanonicalEngineOptions,
}

fn normal_execution_profile() -> ExecutionProfileId {
    ExecutionProfileId::Normal
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct DebugBuildOptions {
    pub args: Option<Vec<String>>,
    pub env: Option<std::collections::BTreeMap<String, String>>,
    pub cwd: Option<String>,
    pub stdin: Option<String>,
    pub timeout_ms: Option<u64>,
    pub keep_artifacts: Option<bool>,
    pub emit_assembly: Option<bool>,
    pub debug_info: Option<bool>,
    pub optimization: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuildArtifactMode {
    NormalRun,
    DebugBuild,
}

#[derive(Debug, Clone)]
struct BuildArtifacts {
    target_path: PathBuf,
    working_directory: PathBuf,
    build_directory: PathBuf,
    mir_path: PathBuf,
    source_map_path: Option<PathBuf>,
    llvm_path: PathBuf,
    object_path: PathBuf,
    assembly_path: Option<PathBuf>,
    executable_path: PathBuf,
    success: bool,
    message: String,
    stages: Vec<BuildStageResult>,
    duration_ms: u128,
    issues: Vec<TaskIssue>,
}

impl From<&RunConfigurationOptions> for DebugBuildOptions {
    fn from(value: &RunConfigurationOptions) -> Self {
        Self {
            args: value.args.clone(),
            env: value.env.clone(),
            cwd: value.cwd.clone(),
            stdin: value.stdin.clone(),
            timeout_ms: value.timeout_ms,
            keep_artifacts: None,
            emit_assembly: None,
            debug_info: None,
            optimization: None,
        }
    }
}

#[allow(dead_code)]
pub fn run_check(target_path: &str) -> Result<CheckResult, String> {
    let mut emit = |_: &str, _: &str, _: &str, _: &str| {};
    let mut emit_process = |_| {};
    run_check_with_events(target_path, &mut emit, &mut emit_process)
}

pub fn run_check_with_events(
    target_path: &str,
    emit: &mut impl FnMut(&str, &str, &str, &str),
    emit_process: &mut impl FnMut(TaskProcessEvent),
) -> Result<CheckResult, String> {
    let command_started = Instant::now();
    let canonical_target = validate_target_path(target_path)?;
    let working_directory = resolve_working_directory(&canonical_target);
    let invocation = resolve_check_invocation(&canonical_target)?;
    let output = run_command_streaming(
        "check",
        &invocation,
        &working_directory,
        "check",
        emit,
        emit_process,
    )
    .map_err(|err| {
        format!(
            "`reml check` 相当コマンドの起動に失敗しました: command={} args={:?} ({err})",
            invocation.program, invocation.args
        )
    })?;
    let duration_ms = command_started.elapsed().as_millis();
    let stdout = output.stdout;
    let stderr = output.stderr;
    let exit_code = output.exit_code;
    let success = output.success && stderr.trim().is_empty();
    let issues = derive_check_issues(&canonical_target, &stdout, &stderr, exit_code, success);

    Ok(CheckResult {
        target_path: canonical_target.to_string_lossy().to_string(),
        exit_code,
        success,
        stdout,
        stderr,
        duration_ms,
        issues,
    })
}

#[allow(dead_code)]
pub fn build_and_run(target_path: &str) -> Result<BuildRunResult, String> {
    let mut emit = |_: &str, _: &str, _: &str, _: &str| {};
    let mut emit_process = |_| {};
    build_and_run_with_options_and_events(
        target_path,
        &RunConfigurationOptions::default(),
        &mut emit,
        &mut emit_process,
    )
}

#[allow(dead_code)] // Run Configuration v1/v2 compatibility path; canonical Run uses task.execute.
pub fn build_and_run_with_events(
    target_path: &str,
    emit: &mut impl FnMut(&str, &str, &str, &str),
) -> Result<BuildRunResult, String> {
    let mut emit_process = |_| {};
    build_and_run_with_options_and_events(
        target_path,
        &RunConfigurationOptions::default(),
        emit,
        &mut emit_process,
    )
}

pub fn build_and_run_with_options_and_events(
    target_path: &str,
    options: &RunConfigurationOptions,
    emit: &mut impl FnMut(&str, &str, &str, &str),
    emit_process: &mut impl FnMut(TaskProcessEvent),
) -> Result<BuildRunResult, String> {
    let build_options = DebugBuildOptions::from(options);
    let artifacts = build_artifacts_with_events(
        target_path,
        &build_options,
        BuildArtifactMode::NormalRun,
        emit,
        emit_process,
    )?;

    if !artifacts.success {
        return Ok(BuildRunResult {
            target_path: artifacts.target_path.to_string_lossy().to_string(),
            executable_path: artifacts.executable_path.to_string_lossy().to_string(),
            success: false,
            message: artifacts.message,
            stages: artifacts.stages,
            execution: None,
            duration_ms: artifacts.duration_ms,
            issues: artifacts.issues,
        });
    }

    let execution = run_execution(
        &artifacts.executable_path,
        &artifacts.working_directory,
        options,
        emit,
        emit_process,
    );
    let success = execution.success;
    let message = if success {
        "実行が完了しました。".to_string()
    } else {
        "execute フェーズで失敗しました。".to_string()
    };
    let issues = collect_build_issues(&artifacts.stages, Some(&execution));
    let duration_ms = artifacts.duration_ms + execution.duration_ms;

    Ok(BuildRunResult {
        target_path: artifacts.target_path.to_string_lossy().to_string(),
        executable_path: artifacts.executable_path.to_string_lossy().to_string(),
        success,
        message,
        stages: artifacts.stages,
        execution: Some(execution),
        duration_ms,
        issues,
    })
}

pub fn inspect_execution_engines(
    emit: &mut impl FnMut(&str, &str, &str, &str),
    emit_process: &mut impl FnMut(TaskProcessEvent),
) -> Result<EngineInspectionResult, String> {
    let started = Instant::now();
    let invocation = resolve_reml_invocation()?;
    let working_directory = resolve_repo_root().unwrap_or_else(std::env::temp_dir);
    let inspect_invocation = CommandInvocation {
        program: invocation.program,
        args: invocation
            .args
            .into_iter()
            .chain([
                "engine".to_string(),
                "inspect".to_string(),
                "--output".to_string(),
                "json".to_string(),
            ])
            .collect(),
    };
    let output = run_command_streaming(
        "engine-inspect",
        &inspect_invocation,
        &working_directory,
        "system",
        emit,
        emit_process,
    )?;
    if !output.success {
        return Err(format!(
            "engine inspection failed: exit={:?} stderr={}",
            output.exit_code,
            output.stderr.trim()
        ));
    }
    let descriptors: ExecutionEngineDescriptors = serde_json::from_str(&output.stdout)
        .map_err(|error| format!("engine descriptor contract違反です: {error}"))?;
    descriptors
        .compatibility
        .validate_against(&ExecutionCompatibility::current("0.0.0"))
        .map_err(|error| format!("engine descriptor compatibility mismatch: {error:?}"))?;
    Ok(EngineInspectionResult {
        descriptors,
        duration_ms: started.elapsed().as_millis(),
    })
}

pub fn execute_canonical_with_events(
    target_path: &str,
    options: &CanonicalExecutionOptions,
    emit: &mut impl FnMut(&str, &str, &str, &str),
    emit_process: &mut impl FnMut(TaskProcessEvent),
) -> Result<ExecutionTaskResult, String> {
    let started = Instant::now();
    let canonical_target = validate_target_file_path(target_path)?;
    let working_directory = options
        .cwd
        .as_deref()
        .map(PathBuf::from)
        .unwrap_or_else(|| resolve_working_directory(&canonical_target));
    if !working_directory.is_dir() {
        return Err(format!(
            "working directory is unavailable: {}",
            working_directory.display()
        ));
    }
    let reml = resolve_reml_invocation()?;
    let exchange_directory = create_execution_exchange_directory()?;
    let outcome_path = exchange_directory.join("outcome.json");
    let event_path = exchange_directory.join("events.jsonl");
    let artifact_path = exchange_directory.join("artifacts");
    let mut args = reml.args;
    args.extend([
        "run".into(),
        "--engine".into(),
        engine_name(options.engine).into(),
        "--profile".into(),
        profile_name(options.profile).into(),
        "--outcome".into(),
        outcome_path.to_string_lossy().into_owned(),
        "--event-stream".into(),
        event_path.to_string_lossy().into_owned(),
    ]);
    if let Some(timeout_ms) = options.timeout_ms {
        args.extend(["--timeout-ms".into(), timeout_ms.to_string()]);
    }
    for (key, value) in &options.env {
        args.extend(["--env".into(), format!("{key}={value}")]);
    }
    if options.inherit_environment {
        args.push("--inherit-env".into());
    }
    for capability in &options.capabilities {
        args.extend(["--capability".into(), capability.clone()]);
    }
    append_engine_arguments(options, &artifact_path, &mut args)?;
    args.push(canonical_target.to_string_lossy().into_owned());
    if !options.args.is_empty() {
        args.push("--".into());
        args.extend(options.args.iter().cloned());
    }
    let invocation = CommandInvocation {
        program: reml.program,
        args,
    };
    let outer_timeout = options
        .timeout_ms
        .map(|value| value.saturating_add(180_000));
    let output = run_command_streaming_with_options(
        "execute",
        &invocation,
        &working_directory,
        "run",
        None,
        options.stdin.as_deref(),
        outer_timeout,
        Some(&event_path),
        emit,
        emit_process,
    );
    let keep_exchange = options.engine == ExecutionEngineId::Aot
        && options.engine_options.keep_artifacts.unwrap_or(false);
    let result = (|| match output {
        Ok(output) => {
            if let Ok(event_content) = std::fs::read_to_string(&event_path) {
                for line in event_content.lines().filter(|line| !line.trim().is_empty()) {
                    let event: ExecutionEvent = serde_json::from_str(line)
                        .map_err(|error| format!("ExecutionEvent contract違反です: {error}"))?;
                    if event.schema != EXECUTION_EVENT_SCHEMA
                        || event.engine != options.engine
                        || event.profile != options.profile
                    {
                        return Err("ExecutionEvent engine/profile/schema mismatch".into());
                    }
                }
            }
            let outcome_bytes = std::fs::read(&outcome_path).map_err(|error| {
                format!(
                    "canonical execution did not publish outcome: path={} exit={:?} stderr={} ({error})",
                    outcome_path.display(),
                    output.exit_code,
                    output.stderr.trim()
                )
            })?;
            let outcome: ExecutionOutcome = serde_json::from_slice(&outcome_bytes)
                .map_err(|error| format!("ExecutionOutcome contract違反です: {error}"))?;
            if outcome.engine != options.engine || outcome.profile != options.profile {
                return Err(format!(
                    "ExecutionOutcome selected engine/profile mismatch: requested={:?}/{:?} actual={:?}/{:?}",
                    options.engine, options.profile, outcome.engine, outcome.profile
                ));
            }
            outcome
                .compatibility
                .validate_against(&ExecutionCompatibility::current("0.0.0"))
                .map_err(|error| format!("ExecutionOutcome compatibility mismatch: {error:?}"))?;
            let issues = execution_outcome_issues(&canonical_target, &outcome);
            Ok(ExecutionTaskResult {
                target_path: canonical_target.to_string_lossy().into_owned(),
                task_completed: true,
                process_exit_code: output.exit_code,
                outcome,
                duration_ms: started.elapsed().as_millis(),
                issues,
            })
        }
        Err(error) => Err(error),
    })();
    if !keep_exchange {
        let _ = std::fs::remove_dir_all(&exchange_directory);
    }
    result
}

fn append_engine_arguments(
    options: &CanonicalExecutionOptions,
    artifact_path: &Path,
    args: &mut Vec<String>,
) -> Result<(), String> {
    let engine_options = &options.engine_options;
    match options.engine {
        ExecutionEngineId::Aot => {
            if engine_options.keep_artifacts.unwrap_or(false) {
                args.extend([
                    "--keep-artifacts".into(),
                    artifact_path.to_string_lossy().into_owned(),
                ]);
            }
            if let Some(cache_directory) = &engine_options.cache_directory {
                args.extend(["--cache-dir".into(), cache_directory.clone()]);
            }
            if let Some(optimization) = &engine_options.optimization {
                args.extend(["--optimization".into(), optimization.clone()]);
            }
            reject_options_for_other_engines(options, &["aot"])?;
        }
        ExecutionEngineId::LlvmJit => {
            args.extend([
                "--jit-driver".into(),
                engine_options
                    .driver
                    .clone()
                    .unwrap_or_else(|| "orc".into()),
                "--jit-isolation".into(),
                engine_options
                    .isolation
                    .clone()
                    .unwrap_or_else(|| "executor".into()),
                "--jit-materialization".into(),
                engine_options
                    .materialization
                    .clone()
                    .unwrap_or_else(|| "eager".into()),
            ]);
            for symbol in engine_options
                .allowed_symbols
                .as_deref()
                .unwrap_or_default()
            {
                args.extend(["--allow-jit-symbol".into(), symbol.clone()]);
            }
            reject_options_for_other_engines(options, &["jit"])?;
        }
        ExecutionEngineId::CraneliftJit => {
            // `reml run` はこのエンジンで `--cache-dir` だけを使い、ほかの指定を無視する。
            for (name, present) in [
                ("optimization", engine_options.optimization.is_some()),
                ("keepArtifacts", engine_options.keep_artifacts.is_some()),
            ] {
                if present {
                    return Err(format!(
                        "engine option `{name}` is not valid for {}",
                        engine_name(options.engine)
                    ));
                }
            }
            if let Some(cache_directory) = &engine_options.cache_directory {
                args.extend(["--cache-dir".into(), cache_directory.clone()]);
            }
            reject_options_for_other_engines(options, &["aot"])?;
        }
        ExecutionEngineId::Mir => {
            if let Some(value) = engine_options.max_steps {
                args.extend(["--mir-max-steps".into(), value.to_string()]);
            }
            if let Some(value) = engine_options.max_call_depth {
                args.extend(["--mir-max-call-depth".into(), value.to_string()]);
            }
            if let Some(value) = engine_options.max_allocation_bytes {
                args.extend(["--mir-max-allocation-bytes".into(), value.to_string()]);
            }
            if engine_options.trace.unwrap_or(false) {
                args.push("--mir-trace".into());
            }
            if let Some(value) = engine_options.max_trace_events {
                args.extend(["--mir-max-trace-events".into(), value.to_string()]);
            }
            if let Some(value) = engine_options.deterministic_seed {
                args.extend(["--mir-seed".into(), value.to_string()]);
            }
            reject_options_for_other_engines(options, &["mir"])?;
        }
    }
    Ok(())
}

fn reject_options_for_other_engines(
    options: &CanonicalExecutionOptions,
    allowed_group: &[&str],
) -> Result<(), String> {
    let value = &options.engine_options;
    let has_aot = value.optimization.is_some()
        || value.cache_directory.is_some()
        || value.keep_artifacts.is_some();
    let has_jit = value.driver.is_some()
        || value.isolation.is_some()
        || value.materialization.is_some()
        || value.allowed_symbols.is_some();
    let has_mir = value.max_steps.is_some()
        || value.max_call_depth.is_some()
        || value.max_allocation_bytes.is_some()
        || value.trace.is_some()
        || value.max_trace_events.is_some()
        || value.deterministic_seed.is_some();
    for (group, present) in [("aot", has_aot), ("jit", has_jit), ("mir", has_mir)] {
        if present && !allowed_group.contains(&group) {
            return Err(format!(
                "engine option group `{group}` is not valid for {}",
                engine_name(options.engine)
            ));
        }
    }
    Ok(())
}

fn execution_outcome_issues(target: &Path, outcome: &ExecutionOutcome) -> Vec<TaskIssue> {
    outcome
        .diagnostics
        .iter()
        .map(|diagnostic| TaskIssue {
            kind: "execution_diagnostic".into(),
            severity: "error".into(),
            stage: diagnostic.stage.clone().unwrap_or_else(|| "execute".into()),
            summary: diagnostic.code.clone(),
            detail: diagnostic.message.clone(),
            file_path: Some(target.to_string_lossy().into_owned()),
            line: None,
            column: None,
            exit_code: outcome.exit_status,
            output_channel: Some("run".into()),
            stream_channel: Some("stderr".into()),
            log_line_start: None,
            log_line_end: None,
            raw_snippet: None,
            suggestion: None,
        })
        .collect()
}

fn engine_name(engine: ExecutionEngineId) -> &'static str {
    match engine {
        ExecutionEngineId::Aot => "aot",
        ExecutionEngineId::LlvmJit => "llvm_jit",
        ExecutionEngineId::CraneliftJit => "cranelift_jit",
        ExecutionEngineId::Mir => "mir",
    }
}

fn profile_name(profile: ExecutionProfileId) -> &'static str {
    match profile {
        ExecutionProfileId::Normal => "normal",
        ExecutionProfileId::Deterministic => "deterministic",
        ExecutionProfileId::Debug => "debug",
        ExecutionProfileId::Const => "const",
    }
}

fn create_execution_exchange_directory() -> Result<PathBuf, String> {
    let directory = std::env::temp_dir().join(format!(
        "reml-ide-execution-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos()
    ));
    std::fs::create_dir_all(&directory).map_err(|error| {
        format!(
            "execution exchange directoryを作成できませんでした: {} ({error})",
            directory.display()
        )
    })?;
    Ok(directory)
}

#[allow(dead_code)]
pub fn debug_build(target_path: &str) -> Result<DebugBuildResult, String> {
    let mut emit = |_: &str, _: &str, _: &str, _: &str| {};
    let mut emit_process = |_| {};
    debug_build_with_options_and_events(
        target_path,
        &DebugBuildOptions::default(),
        &mut emit,
        &mut emit_process,
    )
}

pub fn debug_build_with_options_and_events(
    target_path: &str,
    options: &DebugBuildOptions,
    emit: &mut impl FnMut(&str, &str, &str, &str),
    emit_process: &mut impl FnMut(TaskProcessEvent),
) -> Result<DebugBuildResult, String> {
    let artifacts = build_artifacts_with_events(
        target_path,
        options,
        BuildArtifactMode::DebugBuild,
        emit,
        emit_process,
    )?;

    Ok(DebugBuildResult {
        target_path: artifacts.target_path.to_string_lossy().to_string(),
        build_dir: artifacts.build_directory.to_string_lossy().to_string(),
        mir_path: artifacts.mir_path.to_string_lossy().to_string(),
        llvm_path: artifacts.llvm_path.to_string_lossy().to_string(),
        object_path: artifacts.object_path.to_string_lossy().to_string(),
        assembly_path: artifacts
            .assembly_path
            .as_ref()
            .map(|path| path.to_string_lossy().to_string()),
        executable_path: artifacts.executable_path.to_string_lossy().to_string(),
        source_map_path: artifacts
            .source_map_path
            .as_ref()
            .map(|path| path.to_string_lossy().to_string()),
        success: artifacts.success,
        message: artifacts.message,
        stages: artifacts.stages,
        duration_ms: artifacts.duration_ms,
        issues: artifacts.issues,
    })
}

fn build_artifacts_with_events(
    target_path: &str,
    options: &DebugBuildOptions,
    mode: BuildArtifactMode,
    emit: &mut impl FnMut(&str, &str, &str, &str),
    emit_process: &mut impl FnMut(TaskProcessEvent),
) -> Result<BuildArtifacts, String> {
    let command_started = Instant::now();
    let canonical_target = validate_target_file_path(target_path)?;
    let working_directory = options
        .cwd
        .as_deref()
        .map(PathBuf::from)
        .unwrap_or_else(|| resolve_working_directory(&canonical_target));
    let build_directory = create_build_directory()?;
    let module_name = sanitize_module_name(&canonical_target);
    let mir_path = build_directory.join("module.mir.json");
    let planned_source_map_path = (mode == BuildArtifactMode::DebugBuild)
        .then(|| build_directory.join("debug-source-map.json"));
    let mut source_map_path = None;
    let llvm_path = build_directory.join("module.ll");
    let object_path = build_directory.join("module.o");
    let assembly_path = (mode == BuildArtifactMode::DebugBuild
        && options.emit_assembly.unwrap_or(false))
    .then(|| build_directory.join("module.s"));
    let executable_path = build_directory.join(if cfg!(windows) {
        "program.exe"
    } else {
        "program"
    });

    let mut stages = Vec::new();

    let frontend_invocation = resolve_frontend_invocation(&canonical_target, &mir_path);
    let frontend_stage = run_stage(
        "frontend",
        &frontend_invocation,
        &working_directory,
        emit,
        emit_process,
    );
    if !frontend_stage.success {
        stages.push(frontend_stage);
        let issues = collect_build_issues(&stages, None);
        return Ok(BuildArtifacts {
            target_path: canonical_target,
            working_directory,
            build_directory,
            mir_path,
            source_map_path: source_map_path.clone(),
            llvm_path,
            object_path,
            assembly_path,
            executable_path,
            success: false,
            message: "frontend フェーズで失敗しました。".to_string(),
            stages,
            duration_ms: command_started.elapsed().as_millis(),
            issues,
        });
    }
    stages.push(frontend_stage);

    if let Some(path) = planned_source_map_path.as_ref() {
        write_debug_source_map_from_mir(&mir_path, path)?;
        source_map_path = Some(path.clone());
    }

    let backend_invocation = resolve_backend_invocation(&mir_path, &llvm_path, &module_name)?;
    let backend_stage = run_stage(
        "backend",
        &backend_invocation,
        &working_directory,
        emit,
        emit_process,
    );
    if !backend_stage.success {
        stages.push(backend_stage);
        let issues = collect_build_issues(&stages, None);
        return Ok(BuildArtifacts {
            target_path: canonical_target,
            working_directory,
            build_directory,
            mir_path,
            source_map_path: source_map_path.clone(),
            llvm_path,
            object_path,
            assembly_path,
            executable_path,
            success: false,
            message: "backend フェーズで失敗しました。".to_string(),
            stages,
            duration_ms: command_started.elapsed().as_millis(),
            issues,
        });
    }
    stages.push(backend_stage);

    let llc_invocation = resolve_llc_invocation(
        &llvm_path,
        &object_path,
        mode == BuildArtifactMode::DebugBuild,
    )?;
    let llc_stage = run_stage(
        "llc",
        &llc_invocation,
        &working_directory,
        emit,
        emit_process,
    );
    if !llc_stage.success {
        stages.push(llc_stage);
        let issues = collect_build_issues(&stages, None);
        return Ok(BuildArtifacts {
            target_path: canonical_target,
            working_directory,
            build_directory,
            mir_path,
            source_map_path: source_map_path.clone(),
            llvm_path,
            object_path,
            assembly_path,
            executable_path,
            success: false,
            message: "llc フェーズで失敗しました。".to_string(),
            stages,
            duration_ms: command_started.elapsed().as_millis(),
            issues,
        });
    }
    stages.push(llc_stage);

    if let Some(assembly_output_path) = assembly_path.as_ref() {
        let llc_asm_invocation = resolve_llc_asm_invocation(
            &llvm_path,
            assembly_output_path,
            mode == BuildArtifactMode::DebugBuild,
        )?;
        let llc_asm_stage = run_stage(
            "llc-asm",
            &llc_asm_invocation,
            &working_directory,
            emit,
            emit_process,
        );
        if !llc_asm_stage.success {
            stages.push(llc_asm_stage);
            let issues = collect_build_issues(&stages, None);
            return Ok(BuildArtifacts {
                target_path: canonical_target,
                working_directory,
                build_directory,
                mir_path,
                source_map_path: source_map_path.clone(),
                llvm_path,
                object_path,
                assembly_path,
                executable_path,
                success: false,
                message: "llc-asm フェーズで失敗しました。".to_string(),
                stages,
                duration_ms: command_started.elapsed().as_millis(),
                issues,
            });
        }
        stages.push(llc_asm_stage);
    }

    let clang_invocation = resolve_clang_invocation(&mir_path, &object_path, &executable_path)?;
    let clang_stage = run_stage(
        "clang",
        &clang_invocation,
        &working_directory,
        emit,
        emit_process,
    );
    if !clang_stage.success {
        stages.push(clang_stage);
        let issues = collect_build_issues(&stages, None);
        return Ok(BuildArtifacts {
            target_path: canonical_target,
            working_directory,
            build_directory,
            mir_path,
            source_map_path: source_map_path.clone(),
            llvm_path,
            object_path,
            assembly_path,
            executable_path,
            success: false,
            message: "clang フェーズで失敗しました。".to_string(),
            stages,
            duration_ms: command_started.elapsed().as_millis(),
            issues,
        });
    }
    stages.push(clang_stage);

    Ok(BuildArtifacts {
        target_path: canonical_target,
        working_directory,
        build_directory,
        mir_path,
        source_map_path,
        llvm_path,
        object_path,
        assembly_path,
        executable_path,
        success: true,
        message: "debug build が完了しました。".to_string(),
        stages,
        duration_ms: command_started.elapsed().as_millis(),
        issues: Vec::new(),
    })
}

fn write_debug_source_map_from_mir(mir_path: &Path, source_map_path: &Path) -> Result<(), String> {
    let raw = std::fs::read_to_string(mir_path).map_err(|error| {
        format!(
            "MIR から debug source map を読み込めませんでした: path={} ({error})",
            mir_path.display()
        )
    })?;
    let mir_json: Value = serde_json::from_str(&raw).map_err(|error| {
        format!(
            "MIR JSON の解析に失敗しました: path={} ({error})",
            mir_path.display()
        )
    })?;
    let debug = mir_json.get("debug").ok_or_else(|| {
        format!(
            "MIR JSON に debug source map が含まれていません: path={}",
            mir_path.display()
        )
    })?;
    if let Some(parent) = source_map_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            format!(
                "debug source map の出力ディレクトリを作成できませんでした: path={} ({error})",
                parent.display()
            )
        })?;
    }
    let debug: MirDebugInfo = serde_json::from_value(debug.clone())
        .map_err(|error| format!("debug source map contract違反です: {error}"))?;
    let encoded = serde_json::to_vec_pretty(&debug)
        .map_err(|error| format!("debug source map の JSON 変換に失敗しました: {error}"))?;
    std::fs::write(source_map_path, encoded).map_err(|error| {
        format!(
            "debug source map を書き込めませんでした: path={} ({error})",
            source_map_path.display()
        )
    })?;
    Ok(())
}

fn run_stage(
    stage: &str,
    invocation: &CommandInvocation,
    working_directory: &Path,
    emit: &mut impl FnMut(&str, &str, &str, &str),
    emit_process: &mut impl FnMut(TaskProcessEvent),
) -> BuildStageResult {
    let started = Instant::now();
    let output = run_command_streaming(
        stage,
        invocation,
        working_directory,
        "build",
        emit,
        emit_process,
    );

    match output {
        Ok(output) => {
            let exit_code = output.exit_code;
            let success = output.success;
            let stdout = output.stdout;
            let stderr = output.stderr;
            let issues = derive_stage_issues(stage, &stdout, &stderr, exit_code, success);
            BuildStageResult {
                stage: stage.to_string(),
                command: invocation.program.clone(),
                args: invocation.args.clone(),
                exit_code,
                success,
                stdout,
                stderr,
                duration_ms: started.elapsed().as_millis(),
                issues,
            }
        }
        Err(err) => {
            let stderr = format!("プロセス起動に失敗しました: {err}");
            let issues = derive_stage_issues(stage, "", &stderr, None, false);
            BuildStageResult {
                stage: stage.to_string(),
                command: invocation.program.clone(),
                args: invocation.args.clone(),
                exit_code: None,
                success: false,
                stdout: String::new(),
                stderr,
                duration_ms: started.elapsed().as_millis(),
                issues,
            }
        }
    }
}

fn run_execution(
    executable_path: &Path,
    working_directory: &Path,
    options: &RunConfigurationOptions,
    emit: &mut impl FnMut(&str, &str, &str, &str),
    emit_process: &mut impl FnMut(TaskProcessEvent),
) -> ExecuteResult {
    let started = Instant::now();
    let invocation = CommandInvocation {
        program: executable_path.to_string_lossy().to_string(),
        args: options.args.clone().unwrap_or_default(),
    };
    let output = run_command_streaming_with_options(
        "run",
        &invocation,
        working_directory,
        "run",
        options.env.as_ref(),
        options.stdin.as_deref(),
        options.timeout_ms,
        None,
        emit,
        emit_process,
    );

    match output {
        Ok(output) => {
            let exit_code = output.exit_code;
            let success = output.success;
            let stdout = output.stdout;
            let stderr = output.stderr;
            let issues = derive_execution_issues(&stdout, &stderr, exit_code, success);
            ExecuteResult {
                exit_code,
                success,
                stdout,
                stderr,
                duration_ms: started.elapsed().as_millis(),
                issues,
            }
        }
        Err(err) => {
            let stderr = format!("実行に失敗しました: {err}");
            let issues = derive_execution_issues("", &stderr, None, false);
            ExecuteResult {
                exit_code: None,
                success: false,
                stdout: String::new(),
                stderr,
                duration_ms: started.elapsed().as_millis(),
                issues,
            }
        }
    }
}

#[derive(Debug)]
struct StreamingCommandOutput {
    exit_code: Option<i32>,
    success: bool,
    stdout: String,
    stderr: String,
}

fn run_command_streaming(
    stage: &str,
    invocation: &CommandInvocation,
    working_directory: &Path,
    output_channel: &str,
    emit: &mut impl FnMut(&str, &str, &str, &str),
    emit_process: &mut impl FnMut(TaskProcessEvent),
) -> Result<StreamingCommandOutput, String> {
    run_command_streaming_with_options(
        stage,
        invocation,
        working_directory,
        output_channel,
        None,
        None,
        None,
        None,
        emit,
        emit_process,
    )
}

#[allow(clippy::too_many_arguments)]
fn run_command_streaming_with_options(
    stage: &str,
    invocation: &CommandInvocation,
    working_directory: &Path,
    output_channel: &str,
    env: Option<&std::collections::BTreeMap<String, String>>,
    stdin_text: Option<&str>,
    timeout_ms: Option<u64>,
    event_stream_path: Option<&Path>,
    emit: &mut impl FnMut(&str, &str, &str, &str),
    emit_process: &mut impl FnMut(TaskProcessEvent),
) -> Result<StreamingCommandOutput, String> {
    emit(
        output_channel,
        "system",
        "running",
        &format!(
            "stage {stage} started: {} {}",
            invocation.program,
            invocation.args.join(" ")
        ),
    );

    let mut command = Command::new(&invocation.program);
    command
        .args(invocation.args.iter())
        .current_dir(working_directory)
        .stdin(if stdin_text.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(env) = env {
        command.envs(env);
    }

    let mut child = command
        .spawn()
        .map_err(|err| format!("プロセス起動に失敗しました: {err}"))?;
    let child_pid = child.id();
    emit_process(TaskProcessEvent::Started {
        stage: stage.to_string(),
        pid: child_pid,
        command: invocation.program.clone(),
        args: invocation.args.clone(),
    });

    if let Some(stdin_text) = stdin_text {
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(stdin_text.as_bytes())
                .map_err(|err| format!("stdin 書き込みに失敗しました: {err}"))?;
        }
    }

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (tx, rx) = mpsc::channel::<(String, String)>();

    if let Some(stdout) = stdout {
        spawn_stream_reader("stdout", stdout, tx.clone());
    }
    if let Some(stderr) = stderr {
        spawn_stream_reader("stderr", stderr, tx.clone());
    }
    drop(tx);

    let mut stdout_text = String::new();
    let mut stderr_text = String::new();
    let deadline = timeout_ms.map(|value| Instant::now() + Duration::from_millis(value));
    let mut emitted_event_lines = 0usize;
    let status = loop {
        match rx.recv_timeout(Duration::from_millis(25)) {
            Ok((stream, line)) => {
                if stream == "stdout" {
                    stdout_text.push_str(&line);
                    stdout_text.push('\n');
                } else {
                    stderr_text.push_str(&line);
                    stderr_text.push('\n');
                }
                emit(output_channel, &stream, "running", &line);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                if let Some(status) = child
                    .try_wait()
                    .map_err(|err| format!("プロセス終了確認に失敗しました: {err}"))?
                {
                    break status;
                }
            }
        }
        emit_new_execution_events(
            event_stream_path,
            &mut emitted_event_lines,
            output_channel,
            emit,
        );
        if let Some(status) = child
            .try_wait()
            .map_err(|err| format!("プロセス終了確認に失敗しました: {err}"))?
        {
            break status;
        }
        if let Some(deadline) = deadline {
            if Instant::now() >= deadline {
                let _ = child.kill();
                let status = child
                    .wait()
                    .map_err(|err| format!("timeout 後の終了待機に失敗しました: {err}"))?;
                let timeout_ms = timeout_ms.unwrap_or_default();
                stderr_text.push_str(&format!("timed out after {timeout_ms}ms\n"));
                emit(
                    output_channel,
                    "system",
                    "failed",
                    &format!("stage {stage} timed out after {timeout_ms}ms"),
                );
                emit_process(TaskProcessEvent::Exited {
                    stage: stage.to_string(),
                    pid: child_pid,
                    exit_code: status.code(),
                    success: false,
                });
                return Ok(StreamingCommandOutput {
                    exit_code: status.code(),
                    success: false,
                    stdout: stdout_text,
                    stderr: stderr_text,
                });
            }
        }
    };
    emit_new_execution_events(
        event_stream_path,
        &mut emitted_event_lines,
        output_channel,
        emit,
    );
    let success = status.success();
    emit_process(TaskProcessEvent::Exited {
        stage: stage.to_string(),
        pid: child_pid,
        exit_code: status.code(),
        success,
    });
    emit(
        output_channel,
        "system",
        if success { "succeeded" } else { "failed" },
        &format!(
            "stage {stage} finished: success={} exit={:?}",
            success,
            status.code()
        ),
    );

    Ok(StreamingCommandOutput {
        exit_code: status.code(),
        success,
        stdout: stdout_text,
        stderr: stderr_text,
    })
}

fn emit_new_execution_events(
    path: Option<&Path>,
    emitted_lines: &mut usize,
    output_channel: &str,
    emit: &mut impl FnMut(&str, &str, &str, &str),
) {
    let Some(path) = path else { return };
    let Ok(content) = std::fs::read_to_string(path) else {
        return;
    };
    for line in content.lines().skip(*emitted_lines) {
        if let Ok(event) = serde_json::from_str::<ExecutionEvent>(line) {
            emit(
                output_channel,
                "system",
                &event.phase,
                &format!(
                    "[{}:{}] {}",
                    event.sequence,
                    event.stage,
                    event.detail.as_deref().unwrap_or("")
                ),
            );
        }
        *emitted_lines += 1;
    }
}

fn spawn_stream_reader(
    stream: &'static str,
    reader: impl Read + Send + 'static,
    tx: mpsc::Sender<(String, String)>,
) {
    thread::spawn(move || {
        let reader = BufReader::new(reader);
        for line_result in reader.lines() {
            let Ok(line) = line_result else {
                break;
            };
            if tx.send((stream.to_string(), line)).is_err() {
                break;
            }
        }
    });
}

fn collect_build_issues(
    stages: &[BuildStageResult],
    execution: Option<&ExecuteResult>,
) -> Vec<TaskIssue> {
    let mut issues = Vec::new();
    for stage in stages {
        issues.extend(stage.issues.clone());
    }
    if let Some(execution) = execution {
        issues.extend(execution.issues.clone());
    }
    dedupe_issues(issues)
}

fn derive_check_issues(
    target_path: &Path,
    stdout: &str,
    stderr: &str,
    exit_code: Option<i32>,
    success: bool,
) -> Vec<TaskIssue> {
    if success {
        return Vec::new();
    }

    let mut issues = parse_check_json_issues(target_path, stdout, exit_code);
    if issues.is_empty() {
        issues.extend(extract_text_issues("check", stderr, stdout, exit_code));
    }
    dedupe_issues(issues)
}

fn derive_stage_issues(
    stage: &str,
    stdout: &str,
    stderr: &str,
    exit_code: Option<i32>,
    success: bool,
) -> Vec<TaskIssue> {
    if success {
        return Vec::new();
    }
    dedupe_issues(extract_text_issues(stage, stderr, stdout, exit_code))
}

fn derive_execution_issues(
    stdout: &str,
    stderr: &str,
    exit_code: Option<i32>,
    success: bool,
) -> Vec<TaskIssue> {
    if success {
        return Vec::new();
    }
    dedupe_issues(extract_text_issues("run", stderr, stdout, exit_code))
}

fn parse_check_json_issues(
    target_path: &Path,
    stdout: &str,
    exit_code: Option<i32>,
) -> Vec<TaskIssue> {
    let payload = match serde_json::from_str::<Value>(stdout) {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let diagnostics = match payload.get("diagnostics").and_then(Value::as_array) {
        Some(items) => items,
        None => return Vec::new(),
    };

    diagnostics
        .iter()
        .filter_map(|diagnostic| {
            let message = diagnostic
                .get("message")
                .and_then(Value::as_str)?
                .trim()
                .to_string();
            let severity = severity_label_to_issue(
                diagnostic
                    .get("severity")
                    .and_then(Value::as_str)
                    .unwrap_or("error"),
            );
            let file_path = diagnostic
                .get("location")
                .and_then(|location| location.get("file"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| {
                    diagnostic
                        .get("primary")
                        .and_then(|primary| primary.get("file"))
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .or_else(|| Some(target_path.to_string_lossy().to_string()));
            let line = diagnostic
                .get("location")
                .and_then(|location| location.get("line"))
                .and_then(Value::as_u64)
                .and_then(|value| u32::try_from(value).ok())
                .or_else(|| {
                    diagnostic
                        .get("primary")
                        .and_then(|primary| primary.get("start_line"))
                        .and_then(Value::as_u64)
                        .and_then(|value| u32::try_from(value).ok())
                });
            let column = diagnostic
                .get("location")
                .and_then(|location| location.get("column"))
                .and_then(Value::as_u64)
                .and_then(|value| u32::try_from(value).ok())
                .or_else(|| {
                    diagnostic
                        .get("primary")
                        .and_then(|primary| primary.get("start_col"))
                        .and_then(Value::as_u64)
                        .and_then(|value| u32::try_from(value).ok())
                });
            let suggestion = diagnostic
                .get("structured_hints")
                .and_then(Value::as_array)
                .and_then(|hints| hints.first())
                .and_then(|hint| hint.get("title"))
                .and_then(Value::as_str)
                .map(str::to_string);
            let log_line = find_json_diagnostic_line(stdout, &message);

            Some(TaskIssue {
                kind: "compiler_diagnostic".to_string(),
                severity,
                stage: "check".to_string(),
                summary: first_meaningful_line(&message).to_string(),
                detail: message,
                file_path,
                line,
                column,
                exit_code,
                output_channel: Some("check".to_string()),
                stream_channel: Some("stdout".to_string()),
                log_line_start: log_line,
                log_line_end: log_line,
                raw_snippet: Some(diagnostic.to_string()),
                suggestion,
            })
        })
        .collect()
}

fn extract_text_issues(
    stage: &str,
    stderr: &str,
    stdout: &str,
    exit_code: Option<i32>,
) -> Vec<TaskIssue> {
    let (primary, stream_channel) = if !stderr.trim().is_empty() {
        (stderr, "stderr")
    } else {
        (stdout, "stdout")
    };
    if primary.trim().is_empty() {
        return Vec::new();
    }

    let lines = primary.lines().collect::<Vec<_>>();
    let mut issues = Vec::new();
    let (file_path, line, column) = find_location(&lines);
    let output_channel = output_channel_for_stage(stage).to_string();

    if let Some(snippet) = collect_lines_with_prefix(&lines, "error:") {
        let summary = first_meaningful_line(snippet.text.lines().next().unwrap_or("error"))
            .replace("error:", "")
            .trim()
            .to_string();
        issues.push(TaskIssue {
            kind: kind_for_stage_text(stage, primary).to_string(),
            severity: "error".to_string(),
            stage: stage.to_string(),
            summary: summary_if_empty(summary, primary),
            detail: snippet.text.clone(),
            file_path: file_path.clone(),
            line,
            column,
            exit_code,
            output_channel: Some(output_channel.clone()),
            stream_channel: Some(stream_channel.to_string()),
            log_line_start: Some(snippet.start),
            log_line_end: Some(snippet.end),
            raw_snippet: Some(snippet.text),
            suggestion: suggestion_for_summary(stage, primary),
        });
    }
    if let Some(matched_line) = first_line_containing(primary, "manifest path") {
        let snippet = capture_snippet_at(primary, matched_line.index);
        issues.push(TaskIssue {
            kind: "tool_error".to_string(),
            severity: "error".to_string(),
            stage: stage.to_string(),
            summary: matched_line.text.clone(),
            detail: matched_line.text,
            file_path: file_path.clone(),
            line,
            column,
            exit_code,
            output_channel: Some(output_channel.clone()),
            stream_channel: Some(stream_channel.to_string()),
            log_line_start: Some(snippet.start),
            log_line_end: Some(snippet.end),
            raw_snippet: Some(snippet.text),
            suggestion: suggestion_for_summary(stage, primary),
        });
    }
    if let Some(matched_line) = first_line_containing(primary, "no bin target named") {
        let snippet = capture_snippet_at(primary, matched_line.index);
        issues.push(TaskIssue {
            kind: "tool_error".to_string(),
            severity: "error".to_string(),
            stage: stage.to_string(),
            summary: matched_line.text.clone(),
            detail: matched_line.text,
            file_path: file_path.clone(),
            line,
            column,
            exit_code,
            output_channel: Some(output_channel.clone()),
            stream_channel: Some(stream_channel.to_string()),
            log_line_start: Some(snippet.start),
            log_line_end: Some(snippet.end),
            raw_snippet: Some(snippet.text),
            suggestion: suggestion_for_summary(stage, primary),
        });
    }
    if let Some(matched_line) = first_line_containing(primary, "undefined symbol") {
        let snippet = capture_snippet_at(primary, matched_line.index);
        issues.push(TaskIssue {
            kind: "linker_error".to_string(),
            severity: "error".to_string(),
            stage: stage.to_string(),
            summary: matched_line.text.clone(),
            detail: matched_line.text,
            file_path: file_path.clone(),
            line,
            column,
            exit_code,
            output_channel: Some(output_channel.clone()),
            stream_channel: Some(stream_channel.to_string()),
            log_line_start: Some(snippet.start),
            log_line_end: Some(snippet.end),
            raw_snippet: Some(snippet.text),
            suggestion: suggestion_for_summary(stage, primary),
        });
    }
    if let Some(matched_line) = first_line_containing(primary, "library 'System' not found") {
        let snippet = capture_snippet_at(primary, matched_line.index);
        issues.push(TaskIssue {
            kind: "linker_error".to_string(),
            severity: "error".to_string(),
            stage: stage.to_string(),
            summary: matched_line.text.clone(),
            detail: matched_line.text,
            file_path: file_path.clone(),
            line,
            column,
            exit_code,
            output_channel: Some(output_channel.clone()),
            stream_channel: Some(stream_channel.to_string()),
            log_line_start: Some(snippet.start),
            log_line_end: Some(snippet.end),
            raw_snippet: Some(snippet.text),
            suggestion: suggestion_for_summary(stage, primary),
        });
    }
    if let Some(matched_line) = first_line_containing(primary, "linker command failed") {
        let snippet = capture_snippet_at(primary, matched_line.index);
        issues.push(TaskIssue {
            kind: "linker_error".to_string(),
            severity: "error".to_string(),
            stage: stage.to_string(),
            summary: matched_line.text.clone(),
            detail: matched_line.text,
            file_path: file_path.clone(),
            line,
            column,
            exit_code,
            output_channel: Some(output_channel.clone()),
            stream_channel: Some(stream_channel.to_string()),
            log_line_start: Some(snippet.start),
            log_line_end: Some(snippet.end),
            raw_snippet: Some(snippet.text),
            suggestion: suggestion_for_summary(stage, primary),
        });
    }
    if let Some(matched_line) = first_line_containing(primary, "panicked at") {
        let snippet = capture_snippet_at(primary, matched_line.index);
        issues.push(TaskIssue {
            kind: "panic".to_string(),
            severity: "error".to_string(),
            stage: stage.to_string(),
            summary: matched_line.text.clone(),
            detail: matched_line.text,
            file_path: file_path.clone(),
            line,
            column,
            exit_code,
            output_channel: Some(output_channel.clone()),
            stream_channel: Some(stream_channel.to_string()),
            log_line_start: Some(snippet.start),
            log_line_end: Some(snippet.end),
            raw_snippet: Some(snippet.text),
            suggestion: suggestion_for_summary(stage, primary),
        });
    }
    if let Some(matched_line) = first_line_containing(primary, "LLVM ERROR") {
        let snippet = capture_snippet_at(primary, matched_line.index);
        issues.push(TaskIssue {
            kind: "tool_error".to_string(),
            severity: "error".to_string(),
            stage: stage.to_string(),
            summary: matched_line.text.clone(),
            detail: matched_line.text,
            file_path: file_path.clone(),
            line,
            column,
            exit_code,
            output_channel: Some(output_channel.clone()),
            stream_channel: Some(stream_channel.to_string()),
            log_line_start: Some(snippet.start),
            log_line_end: Some(snippet.end),
            raw_snippet: Some(snippet.text),
            suggestion: suggestion_for_summary(stage, primary),
        });
    }

    if issues.is_empty() {
        let summary = fallback_error_summary(primary);
        issues.push(TaskIssue {
            kind: kind_for_stage_text(stage, primary).to_string(),
            severity: "error".to_string(),
            stage: stage.to_string(),
            summary,
            detail: primary.trim().to_string(),
            file_path,
            line,
            column,
            exit_code,
            output_channel: Some(output_channel),
            stream_channel: Some(stream_channel.to_string()),
            log_line_start: Some(1),
            log_line_end: Some(u32::try_from(lines.len()).unwrap_or(u32::MAX)),
            raw_snippet: Some(primary.trim().to_string()),
            suggestion: suggestion_for_summary(stage, primary),
        });
    }

    dedupe_issues(issues)
}

fn kind_for_stage_text(stage: &str, text: &str) -> &'static str {
    if text.contains("undefined symbol")
        || text.contains("linker command failed")
        || text.contains("library 'System' not found")
    {
        return "linker_error";
    }
    if stage == "run" {
        return "runtime_error";
    }
    if text.contains("panicked at") {
        return "panic";
    }
    "tool_error"
}

fn severity_label_to_issue(label: &str) -> String {
    match label {
        "warning" => "warning".to_string(),
        "info" | "hint" => "info".to_string(),
        _ => "error".to_string(),
    }
}

fn suggestion_for_summary(stage: &str, text: &str) -> Option<String> {
    if text.contains("manifest path") && text.contains("does not exist") {
        return Some("manifest-path と作業ディレクトリの解決結果を確認してください。".to_string());
    }
    if text.contains("no bin target named") {
        return Some("Cargo.toml の bin 名と起動引数の `--bin` を一致させてください。".to_string());
    }
    if text.contains("undefined symbol") {
        return Some(
            "リンク対象のランタイム静的ライブラリとシンボル名を確認してください。".to_string(),
        );
    }
    if text.contains("library 'System' not found") {
        return Some("macOS SDK パスと linker 設定を確認してください。".to_string());
    }
    if stage == "run" && text.contains("No such file or directory") {
        return Some("実行ファイル生成フェーズと出力パスを確認してください。".to_string());
    }
    None
}

#[derive(Debug, Clone)]
struct LocatedLine {
    text: String,
    index: usize,
}

#[derive(Debug, Clone)]
struct LocatedSnippet {
    text: String,
    start: u32,
    end: u32,
}

fn first_line_containing(text: &str, needle: &str) -> Option<LocatedLine> {
    text.lines()
        .enumerate()
        .find(|(_, line)| line.contains(needle))
        .map(|(index, line)| LocatedLine {
            text: line.trim().to_string(),
            index,
        })
}

fn collect_lines_with_prefix(lines: &[&str], prefix: &str) -> Option<LocatedSnippet> {
    let mut collected = Vec::new();
    let mut active = false;
    let mut start_index = 0usize;
    let mut end_index = 0usize;

    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with(prefix) {
            active = true;
            start_index = index;
            end_index = index;
            collected.push(trimmed.to_string());
            continue;
        }
        if active
            && (trimmed.starts_with("-->")
                || trimmed.starts_with("Caused by:")
                || trimmed.starts_with("=")
                || trimmed.starts_with("note:")
                || trimmed.starts_with("help:")
                || trimmed.starts_with(">>>"))
        {
            end_index = index;
            collected.push(trimmed.to_string());
            continue;
        }
        if active {
            break;
        }
    }

    (!collected.is_empty()).then(|| LocatedSnippet {
        text: collected.join("\n"),
        start: one_based_line(start_index),
        end: one_based_line(end_index),
    })
}

fn capture_snippet_at(text: &str, start_index: usize) -> LocatedSnippet {
    let mut capture = Vec::new();
    let mut end_index = start_index;
    for (offset, line) in text.lines().skip(start_index).take(4).enumerate() {
        let trimmed = line.trim_end();
        capture.push(trimmed.to_string());
        end_index = start_index + offset;
    }
    if capture.is_empty() {
        LocatedSnippet {
            text: String::new(),
            start: one_based_line(start_index),
            end: one_based_line(start_index),
        }
    } else {
        LocatedSnippet {
            text: capture.join("\n"),
            start: one_based_line(start_index),
            end: one_based_line(end_index),
        }
    }
}

fn one_based_line(index: usize) -> u32 {
    u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX)
}

fn output_channel_for_stage(stage: &str) -> &'static str {
    match stage {
        "check" => "check",
        "run" => "run",
        "system" => "system",
        _ => "build",
    }
}

fn find_json_diagnostic_line(stdout: &str, message: &str) -> Option<u32> {
    stdout
        .lines()
        .position(|line| line.contains(message))
        .map(one_based_line)
}

fn fallback_error_summary(text: &str) -> String {
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.contains("error")
            || lower.contains("failed")
            || lower.contains("panic")
            || lower.contains("undefined")
        {
            return line.to_string();
        }
    }
    first_meaningful_line(text).to_string()
}

fn first_meaningful_line(text: &str) -> &str {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or(text.trim())
}

fn summary_if_empty(summary: String, text: &str) -> String {
    if summary.trim().is_empty() {
        fallback_error_summary(text)
    } else {
        summary
    }
}

fn find_location(lines: &[&str]) -> (Option<String>, Option<u32>, Option<u32>) {
    for line in lines {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("-->") {
            if let Some(location) = parse_file_line_column(rest.trim()) {
                return location;
            }
        }
        if let Some(location) = parse_file_line_column(trimmed) {
            return location;
        }
    }
    (None, None, None)
}

fn parse_file_line_column(text: &str) -> Option<(Option<String>, Option<u32>, Option<u32>)> {
    let candidate = text.split_whitespace().next().unwrap_or(text);
    let mut parts = candidate.rsplitn(3, ':');
    let column = parts.next()?.parse::<u32>().ok();
    let line = parts.next()?.parse::<u32>().ok();
    let file = parts.next().map(str::to_string)?;
    line?;
    Some((Some(file), line, column))
}

fn dedupe_issues(issues: Vec<TaskIssue>) -> Vec<TaskIssue> {
    let mut deduped = Vec::new();
    for issue in issues {
        let exists = deduped.iter().any(|current: &TaskIssue| {
            current.kind == issue.kind
                && current.stage == issue.stage
                && current.summary == issue.summary
                && current.file_path == issue.file_path
                && current.line == issue.line
                && current.column == issue.column
        });
        if !exists {
            deduped.push(issue);
        }
    }
    deduped
}

#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod tests {
    use super::{
        append_engine_arguments, check_invocation_from_reml, derive_execution_issues,
        derive_stage_issues, parse_check_json_issues, CanonicalEngineOptions,
        CanonicalExecutionOptions, CommandInvocation,
    };
    use reml_contracts::execution::{ExecutionEngineId, ExecutionProfileId};
    use std::collections::BTreeMap;
    use std::path::Path;

    #[test]
    fn parses_check_json_diagnostics_into_issues() {
        let stdout = r#"{
          "diagnostics": [
            {
              "message": "文の末尾にセミコロンが必要です",
              "severity": "error",
              "location": {
                "file": "/tmp/sample.reml",
                "line": 12,
                "column": 8
              },
              "structured_hints": [
                { "title": "セミコロンを追加" }
              ]
            }
          ]
        }"#;

        let issues = parse_check_json_issues(Path::new("/tmp/sample.reml"), stdout, Some(2));
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].kind, "compiler_diagnostic");
        assert_eq!(issues[0].file_path.as_deref(), Some("/tmp/sample.reml"));
        assert_eq!(issues[0].line, Some(12));
        assert_eq!(issues[0].column, Some(8));
        assert_eq!(issues[0].stream_channel.as_deref(), Some("stdout"));
        assert!(issues[0].log_line_start.is_some());
    }

    #[test]
    fn extracts_manifest_path_issue_from_backend_stage() {
        let issues = derive_stage_issues(
            "backend",
            "",
            "error: manifest path `compiler/backend/llvm/Cargo.toml` does not exist",
            Some(101),
            false,
        );
        assert!(!issues.is_empty());
        assert_eq!(issues[0].kind, "tool_error");
        assert!(issues[0].summary.contains("manifest path"));
    }

    #[test]
    fn extracts_linker_issue_from_run_output() {
        let issues = derive_stage_issues(
            "clang",
            "",
            "ld64.lld: error: undefined symbol: reml_println_str\nclang: error: linker command failed with exit code 1",
            Some(1),
            false,
        );
        assert!(!issues.is_empty());
        assert_eq!(issues[0].kind, "linker_error");
    }

    #[test]
    fn maps_text_issue_to_output_stream_and_line_range() {
        let issues = derive_stage_issues(
            "backend",
            "",
            "note: preparing backend\nerror: manifest path `compiler/backend/llvm/Cargo.toml` does not exist\nhelp: check Cargo.toml",
            Some(101),
            false,
        );
        assert!(!issues.is_empty());
        assert_eq!(issues[0].output_channel.as_deref(), Some("build"));
        assert_eq!(issues[0].stream_channel.as_deref(), Some("stderr"));
        assert_eq!(issues[0].log_line_start, Some(2));
        assert_eq!(issues[0].log_line_end, Some(3));
    }

    #[test]
    fn extracts_runtime_issue_from_execution_stderr() {
        let issues = derive_execution_issues("", "panic: runtime aborted", Some(1), false);
        assert!(!issues.is_empty());
        assert_eq!(issues[0].kind, "runtime_error");
    }

    fn canonical_options(engine: ExecutionEngineId) -> CanonicalExecutionOptions {
        CanonicalExecutionOptions {
            engine,
            profile: ExecutionProfileId::Normal,
            capabilities: Vec::new(),
            args: Vec::new(),
            env: BTreeMap::new(),
            cwd: None,
            stdin: None,
            timeout_ms: None,
            inherit_environment: false,
            engine_options: CanonicalEngineOptions::default(),
        }
    }

    #[test]
    fn canonical_engine_optionsはcross_engine指定を拒否する() {
        let mut options = canonical_options(ExecutionEngineId::Mir);
        options.engine_options.optimization = Some("2".into());
        let error = append_engine_arguments(&options, Path::new("/tmp/artifacts"), &mut Vec::new())
            .unwrap_err();
        assert!(error.contains("not valid for mir"));
    }

    #[test]
    fn jitはexecutor_isolationを既定にする() {
        let options = canonical_options(ExecutionEngineId::LlvmJit);
        let mut args = Vec::new();
        append_engine_arguments(&options, Path::new("/tmp/artifacts"), &mut args).unwrap();
        assert!(args
            .windows(2)
            .any(|items| items == ["--jit-isolation", "executor"]));
    }

    #[test]
    fn cranelift_jitはcache_directoryだけを渡す() {
        let mut options = canonical_options(ExecutionEngineId::CraneliftJit);
        options.engine_options.cache_directory = Some("/tmp/cache".into());
        let mut args = Vec::new();
        append_engine_arguments(&options, Path::new("/tmp/artifacts"), &mut args).unwrap();
        assert_eq!(args, ["--cache-dir", "/tmp/cache"]);
        assert_eq!(super::engine_name(options.engine), "cranelift_jit");
    }

    #[test]
    fn cranelift_jitは使わないengine_optionsを拒否する() {
        for set in [
            (|value| value.optimization = Some("2".into())) as fn(&mut CanonicalEngineOptions),
            |value| value.keep_artifacts = Some(true),
            |value| value.isolation = Some("executor".into()),
            |value| value.max_steps = Some(1),
        ] {
            let mut options = canonical_options(ExecutionEngineId::CraneliftJit);
            set(&mut options.engine_options);
            let error =
                append_engine_arguments(&options, Path::new("/tmp/artifacts"), &mut Vec::new())
                    .unwrap_err();
            assert!(error.contains("not valid for cranelift_jit"));
        }
    }

    #[test]
    fn checkはpublic_reml_subcommandとして構築する() {
        let invocation = check_invocation_from_reml(
            CommandInvocation {
                program: "/toolchain/bin/reml".into(),
                args: Vec::new(),
            },
            "main.reml".into(),
        );
        assert_eq!(invocation.program, "/toolchain/bin/reml");
        assert_eq!(invocation.args, ["check", "main.reml", "--output", "json"]);
    }
}

fn resolve_check_invocation(target_path: &Path) -> Result<CommandInvocation, String> {
    let target_text = target_path.to_string_lossy().to_string();
    Ok(check_invocation_from_reml(
        resolve_reml_invocation()?,
        target_text,
    ))
}

fn check_invocation_from_reml(
    mut invocation: CommandInvocation,
    target_text: String,
) -> CommandInvocation {
    invocation.args.extend([
        "check".to_string(),
        target_text,
        "--output".to_string(),
        "json".to_string(),
    ]);
    invocation
}

fn resolve_reml_invocation() -> Result<CommandInvocation, String> {
    if let Some(program) = resolve_bundled_tool("reml") {
        return Ok(CommandInvocation {
            program: program.to_string_lossy().into_owned(),
            args: Vec::new(),
        });
    }
    if let Some(program) = std::env::var_os("REML_IDE_REML_BIN").map(PathBuf::from) {
        if !program.is_file() {
            return Err(format!(
                "REML_IDE_REML_BIN is not a file: {}",
                program.display()
            ));
        }
        return Ok(CommandInvocation {
            program: program.to_string_lossy().into_owned(),
            args: Vec::new(),
        });
    }
    if let Some(root) = resolve_repo_root() {
        let binary = root
            .join("tools/reml/target/debug")
            .join(if cfg!(windows) { "reml.exe" } else { "reml" });
        if binary.is_file() {
            return Ok(CommandInvocation {
                program: binary.to_string_lossy().into_owned(),
                args: Vec::new(),
            });
        }
    }
    if let Some(program) = resolve_program_in_path("reml") {
        return Ok(CommandInvocation {
            program: program.to_string_lossy().into_owned(),
            args: Vec::new(),
        });
    }
    if let Some(root) = resolve_repo_root() {
        let manifest = root.join("tools/reml/Cargo.toml");
        if manifest.is_file() {
            return Ok(CommandInvocation {
                program: "cargo".into(),
                args: vec![
                    "run".into(),
                    "--manifest-path".into(),
                    manifest.to_string_lossy().into_owned(),
                    "--bin".into(),
                    "reml".into(),
                    "--".into(),
                ],
            });
        }
    }
    Err("canonical `reml` execution commandを解決できませんでした。".into())
}

fn resolve_frontend_invocation(target_path: &Path, mir_path: &Path) -> CommandInvocation {
    let target_text = target_path.to_string_lossy().to_string();
    let mir_text = mir_path.to_string_lossy().to_string();

    if let Some(program) = resolve_bundled_tool("reml_frontend") {
        return CommandInvocation {
            program: program.to_string_lossy().to_string(),
            args: vec!["--emit-mir".to_string(), mir_text, target_text],
        };
    }

    if let Some(program) = resolve_frontend_bin_path() {
        return CommandInvocation {
            program: program.to_string_lossy().to_string(),
            args: vec!["--emit-mir".to_string(), mir_text, target_text],
        };
    }

    if let Some(manifest_path) = resolve_frontend_manifest_path() {
        return CommandInvocation {
            program: "cargo".to_string(),
            args: vec![
                "run".to_string(),
                "--manifest-path".to_string(),
                manifest_path.to_string_lossy().to_string(),
                "--bin".to_string(),
                "reml_frontend".to_string(),
                "--".to_string(),
                "--emit-mir".to_string(),
                mir_text,
                target_text,
            ],
        };
    }

    if let Some(root) = resolve_repo_root() {
        return CommandInvocation {
            program: "cargo".to_string(),
            args: vec![
                "run".to_string(),
                "--manifest-path".to_string(),
                root.join("compiler/frontend/Cargo.toml")
                    .to_string_lossy()
                    .to_string(),
                "--bin".to_string(),
                "reml_frontend".to_string(),
                "--".to_string(),
                "--emit-mir".to_string(),
                mir_text,
                target_text,
            ],
        };
    }

    CommandInvocation {
        program: "cargo".to_string(),
        args: vec![
            "run".to_string(),
            "--manifest-path".to_string(),
            "compiler/frontend/Cargo.toml".to_string(),
            "--bin".to_string(),
            "reml_frontend".to_string(),
            "--".to_string(),
            "--emit-mir".to_string(),
            mir_text,
            target_text,
        ],
    }
}

fn resolve_backend_invocation(
    mir_path: &Path,
    llvm_path: &Path,
    module_name: &str,
) -> Result<CommandInvocation, String> {
    let mir_text = mir_path.to_string_lossy().to_string();
    let llvm_text = llvm_path.to_string_lossy().to_string();

    if let Some(program) = resolve_bundled_tool("reml_backend") {
        return Ok(CommandInvocation {
            program: program.to_string_lossy().to_string(),
            args: vec![
                "--mir".to_string(),
                mir_text,
                "--emit-llvm".to_string(),
                llvm_text,
                "--module".to_string(),
                module_name.to_string(),
                "--target".to_string(),
                "native".to_string(),
            ],
        });
    }

    let repo_root = resolve_repo_root().ok_or_else(|| {
        "compiler/backend/llvm/Cargo.toml を含むリポジトリルートを解決できませんでした。"
            .to_string()
    })?;

    Ok(CommandInvocation {
        program: "cargo".to_string(),
        args: vec![
            "run".to_string(),
            "--manifest-path".to_string(),
            repo_root
                .join("compiler/backend/llvm/Cargo.toml")
                .to_string_lossy()
                .to_string(),
            "--bin".to_string(),
            "reml_backend".to_string(),
            "--".to_string(),
            "--mir".to_string(),
            mir_text,
            "--emit-llvm".to_string(),
            llvm_text,
            "--module".to_string(),
            module_name.to_string(),
            "--target".to_string(),
            "native".to_string(),
        ],
    })
}

fn resolve_llc_invocation(
    llvm_path: &Path,
    object_path: &Path,
    debug_build: bool,
) -> Result<CommandInvocation, String> {
    let program = resolve_bundled_tool("llc")
        .or_else(|| resolve_program_in_path("llc"))
        .ok_or_else(|| "`llc` コマンドを PATH から解決できませんでした。".to_string())?;
    let mut args = vec!["-filetype=obj".to_string()];
    if debug_build {
        args.push("-O0".to_string());
    }
    args.extend([
        llvm_path.to_string_lossy().to_string(),
        "-o".to_string(),
        object_path.to_string_lossy().to_string(),
    ]);
    Ok(CommandInvocation {
        program: program.to_string_lossy().to_string(),
        args,
    })
}

fn resolve_llc_asm_invocation(
    llvm_path: &Path,
    assembly_path: &Path,
    debug_build: bool,
) -> Result<CommandInvocation, String> {
    let program = resolve_bundled_tool("llc")
        .or_else(|| resolve_program_in_path("llc"))
        .ok_or_else(|| "`llc` コマンドを PATH から解決できませんでした。".to_string())?;
    let mut args = vec!["-filetype=asm".to_string()];
    if debug_build {
        args.push("-O0".to_string());
    }
    args.extend([
        llvm_path.to_string_lossy().to_string(),
        "-o".to_string(),
        assembly_path.to_string_lossy().to_string(),
    ]);
    Ok(CommandInvocation {
        program: program.to_string_lossy().to_string(),
        args,
    })
}

fn resolve_clang_invocation(
    mir_path: &Path,
    object_path: &Path,
    executable_path: &Path,
) -> Result<CommandInvocation, String> {
    let (runtime_library, rust_runtime_library) = resolve_runtime_library_paths()?;
    let program = resolve_bundled_tool("clang")
        .or_else(|| resolve_program_in_path("clang"))
        .ok_or_else(|| "`clang` コマンドを PATH から解決できませんでした。".to_string())?;
    let mut args = vec![
        object_path.to_string_lossy().to_string(),
        runtime_library.to_string_lossy().to_string(),
        rust_runtime_library.to_string_lossy().to_string(),
        "-o".to_string(),
        executable_path.to_string_lossy().to_string(),
    ];

    if cfg!(target_os = "macos") {
        let sdk_path = resolve_macos_sdk_path()?;
        args.push("-Wl,-u,_reml_runtime_unicode_to_casefold".to_string());
        args.push("-isysroot".to_string());
        args.push(sdk_path.clone());
        args.push(format!("-Wl,-syslibroot,{}", sdk_path));
        args.push(format!("-L{}/usr/lib", sdk_path));
        args.push("-fuse-ld=lld".to_string());
        args.push("-framework".to_string());
        args.push("CoreFoundation".to_string());
        args.push("-framework".to_string());
        args.push("CoreServices".to_string());
        args.push("-lSystem".to_string());
    } else if cfg!(target_os = "linux") {
        args.push("-Wl,-u,reml_runtime_unicode_to_casefold".to_string());
        args.push("-lc".to_string());
        args.push("-lm".to_string());
    } else {
        return Err("このプラットフォームでは clang リンクをサポートしていません。".to_string());
    }
    let mir = std::fs::read(mir_path)
        .map_err(|err| format!("MIR を読めません: {} ({err})", mir_path.display()))?;
    for link in reml_mir::extern_links::used_extern_links(&mir)? {
        args.extend(
            link.linker_arguments(std::env::consts::OS)
                .ok_or_else(|| {
                    format!("フレームワーク `{}` は macOS でだけ使えます。", link.name())
                })?,
        );
    }

    Ok(CommandInvocation {
        program: program.to_string_lossy().to_string(),
        args,
    })
}

fn validate_target_path(target_path: &str) -> Result<PathBuf, String> {
    let trimmed = target_path.trim();
    if trimmed.is_empty() {
        return Err("チェック対象パスが空です。".to_string());
    }

    let candidate = PathBuf::from(trimmed);
    let metadata = std::fs::metadata(&candidate)
        .map_err(|err| format!("チェック対象を参照できません: {trimmed} ({err})"))?;
    if !metadata.is_file() && !metadata.is_dir() {
        return Err(format!(
            "チェック対象はファイルまたはディレクトリである必要があります: {trimmed}"
        ));
    }

    candidate
        .canonicalize()
        .map_err(|err| format!("チェック対象の絶対パス解決に失敗しました: {trimmed} ({err})"))
}

fn validate_target_file_path(target_path: &str) -> Result<PathBuf, String> {
    let canonical_target = validate_target_path(target_path)?;
    if canonical_target.is_dir() {
        return Err("Build / Run はファイル単位で実行してください。".to_string());
    }
    Ok(canonical_target)
}

fn resolve_working_directory(target_path: &Path) -> PathBuf {
    if target_path.is_dir() {
        return target_path.to_path_buf();
    }

    target_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn resolve_program_in_path(program: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .map(|dir| dir.join(program))
        .find(|candidate| candidate.is_file())
}

fn resolve_bundled_tool(program: &str) -> Option<PathBuf> {
    let toolchain_root = resolve_toolchain_root()?;
    let mut candidate = toolchain_root.join("bin").join(program);
    if cfg!(windows) {
        candidate.set_extension("exe");
    }
    candidate.is_file().then_some(candidate)
}

fn resolve_toolchain_root() -> Option<PathBuf> {
    let value = std::env::var_os("REML_IDE_TOOLCHAIN_ROOT")?;
    let path = PathBuf::from(value);
    path.is_dir().then_some(path)
}

fn resolve_runtime_library_paths() -> Result<(PathBuf, PathBuf), String> {
    let resolve_single = |env_key: &str, candidates: Vec<PathBuf>, label: &str| {
        if let Ok(value) = std::env::var(env_key) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                let path = PathBuf::from(trimmed);
                if path.is_file() {
                    return Ok(path);
                }
            }
        }

        for candidate in &candidates {
            if candidate.is_file() {
                return Ok(candidate.clone());
            }
        }

        let listed = candidates
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
            .join(", ");
        Err(format!("{label} が見つかりません。候補: {listed}"))
    };

    let mut native_candidates = Vec::new();
    let mut rust_candidates = Vec::new();
    if let Some(toolchain_root) = resolve_toolchain_root() {
        native_candidates.push(toolchain_root.join("lib/libreml_runtime_native.a"));
        native_candidates.push(toolchain_root.join("lib/libreml_runtime.a"));
        rust_candidates.push(toolchain_root.join("lib/libreml_runtime_rust.a"));
    }
    if let Some(root) = resolve_repo_root() {
        native_candidates.push(root.join("runtime/native/build/libreml_runtime.a"));
        rust_candidates.push(root.join("runtime/target/debug/libreml_runtime.a"));
    }
    native_candidates.push(PathBuf::from("/usr/local/lib/reml/libreml_runtime.a"));
    rust_candidates.push(PathBuf::from("/usr/local/lib/reml/libreml_runtime_rust.a"));

    let native = resolve_single(
        "REML_RUNTIME_PATH",
        native_candidates,
        "ランタイムライブラリ `libreml_runtime.a`",
    )?;
    let rust = resolve_single(
        "REML_RUST_RUNTIME_PATH",
        rust_candidates,
        "Rust runtime staticlib `libreml_runtime.a`",
    )?;
    Ok((native, rust))
}

fn resolve_macos_sdk_path() -> Result<String, String> {
    if let Ok(value) = std::env::var("SDKROOT") {
        let trimmed = value.trim();
        if !trimmed.is_empty() && PathBuf::from(trimmed).is_dir() {
            return Ok(trimmed.to_string());
        }
    }

    let output = Command::new("xcrun")
        .args(["--sdk", "macosx", "--show-sdk-path"])
        .output()
        .map_err(|err| format!("xcrun の実行に失敗しました: {err}"));
    if let Ok(output) = output {
        if output.status.success() {
            let sdk_path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if sdk_path.is_empty() {
                return Err("macOS SDK パスが空です。".to_string());
            }
            if !PathBuf::from(&sdk_path).is_dir() {
                return Err(format!("macOS SDK パスが存在しません: {}", sdk_path));
            }
            return Ok(sdk_path);
        }

        let stderr = String::from_utf8_lossy(&output.stderr);
        if !stderr.trim().is_empty() {
            eprintln!(
                "macOS SDK パスの xcrun 解決に失敗しました: {}",
                stderr.trim()
            );
        }
    }

    if let Some(toolchain_root) = resolve_toolchain_root() {
        let bundled_sdk = toolchain_root.join("sdk/MacOSX.sdk");
        if bundled_sdk.is_dir() {
            return Ok(bundled_sdk.to_string_lossy().to_string());
        }
    }

    Err(
        "macOS SDK パスを解決できませんでした。SDKROOT を設定するか、Xcode/Command Line Tools の macOS SDK を利用可能にしてください。Apple SDK は法務確認なしには Reml IDE に同梱しません。"
            .to_string(),
    )
}

fn resolve_repo_root() -> Option<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir.ancestors().find_map(|ancestor| {
        let root = ancestor.to_path_buf();
        let frontend_manifest = root.join("compiler/frontend/Cargo.toml");
        if frontend_manifest.is_file() {
            Some(root)
        } else {
            None
        }
    })
}

fn resolve_frontend_manifest_path() -> Option<PathBuf> {
    resolve_repo_root().map(|root| root.join("compiler/frontend/Cargo.toml"))
}

fn resolve_frontend_bin_path() -> Option<PathBuf> {
    let root = resolve_repo_root()?;
    let mut bin_path = root.join("compiler/frontend/target/debug/reml_frontend");
    if cfg!(windows) {
        bin_path.set_extension("exe");
    }
    bin_path.is_file().then_some(bin_path)
}

fn create_build_directory() -> Result<PathBuf, String> {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|err| format!("時刻取得に失敗しました: {err}"))?
        .as_millis();
    let directory =
        std::env::temp_dir().join(format!("reml-ide-build-{}-{}", std::process::id(), millis));
    std::fs::create_dir_all(&directory).map_err(|err| {
        format!(
            "ビルド作業ディレクトリの作成に失敗しました: {} ({err})",
            directory.display()
        )
    })?;
    Ok(directory)
}

fn sanitize_module_name(target_path: &Path) -> String {
    target_path
        .file_stem()
        .and_then(|value| value.to_str())
        .map(|name| {
            name.chars()
                .map(|ch| {
                    if ch.is_ascii_alphanumeric() || ch == '_' {
                        ch
                    } else {
                        '_'
                    }
                })
                .collect::<String>()
        })
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "main".to_string())
}
