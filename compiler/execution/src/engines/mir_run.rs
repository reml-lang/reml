//! Coordinates source input, typed MIR generation, and interpretation.

use crate::command_output;
use reml_contracts::execution::{
    validate_execution_feature_requirements, ExecutionCacheStatus, ExecutionCompatibility,
    ExecutionDiagnostic, ExecutionEngineId, ExecutionFeatureRequirement, ExecutionOutcome,
    ExecutionProfileId, ExecutionStageTiming, ExecutionTerminationKind,
};
use reml_interpreter::{
    BreakpointSnapshot, DebugOptions, DebugStepMode, ExecutableMirProgram, HostMode,
    InterpreterOptions, MirDiagnostic, MirOperationEvent, MirValue, ProfileRecorder,
    ResourceBudget, ResourceUsage, SourceBreakpoint, TraceEvent,
};
use reml_llvm_backend::{
    codegen::evaluate_memory_layout_query, TargetMachineBuilder, Triple, TypeMappingContext,
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

const MIR_INTERPRETER_STACK_BYTES: usize = 64 * 1024 * 1024;
pub const MIR_TEST_EVENTS_AUDIT: &str = "execution.mir.test_events";

#[cfg(all(reml_audio, feature = "orc-jit"))]
#[path = "mir_audio.rs"]
mod mir_audio;

pub fn load_native_mir_program(bytes: &[u8]) -> Result<ExecutableMirProgram, MirDiagnostic> {
    #[cfg(all(reml_audio, feature = "orc-jit"))]
    let audio = Some(mir_audio::dispatch as reml_interpreter::MirAudioOperation);
    #[cfg(not(all(reml_audio, feature = "orc-jit")))]
    let audio = None;
    let program = ExecutableMirProgram::load_with_audio(bytes, audio)?;
    let target = TargetMachineBuilder::for_triple(Triple::native()).build();
    let mut mapping = TypeMappingContext::for_target(&target);
    mapping
        .register_c_structs(program.c_structs())
        .map_err(|error| {
            MirDiagnostic::new("execution.mir.c_struct.invalid_layout", error.to_string())
        })?;
    program
        .resolve_memory_layout(|query| evaluate_memory_layout_query(&mapping, query))?
        .resolve_c_struct_layouts(|name| mapping.c_struct_description(name))
}

struct MirExecutionProjection {
    exit_status: Option<i32>,
    stdout: String,
    stderr: String,
    diagnostic: Option<(String, String, BTreeMap<String, serde_json::Value>)>,
    usage: ResourceUsage,
    operations: Vec<MirOperationEvent>,
    emitted_diagnostics: Vec<serde_json::Value>,
    resource_audit: Vec<serde_json::Value>,
    test_events: Vec<serde_json::Value>,
    trace: Vec<TraceEvent>,
    breakpoints: Vec<BreakpointSnapshot>,
}

#[derive(Clone, Debug)]
pub struct MirToolchain {
    pub frontend: PathBuf,
}

impl MirToolchain {
    pub fn discover() -> Self {
        let compiler_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("execution crate is under compiler");
        Self {
            frontend: std::env::var_os("REML_FRONTEND")
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    if let Some(bundled) = std::env::current_exe()
                        .ok()
                        .and_then(|path| path.parent().map(PathBuf::from))
                        .map(|directory| {
                            directory.join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX))
                        })
                        .filter(|path| path.is_file())
                    {
                        return bundled;
                    }
                    compiler_dir.join(format!(
                        "frontend/target/debug/reml_frontend{}",
                        std::env::consts::EXE_SUFFIX
                    ))
                }),
        }
    }
}

#[derive(Clone, Debug)]
pub struct MirRunOptions {
    pub source: PathBuf,
    pub source_modules: Vec<PathBuf>,
    pub manifest: Option<crate::project::FrontendManifest>,
    pub frontend_arguments: Vec<String>,
    pub source_label: Option<String>,
    pub compiler_version: String,
    pub profile: ExecutionProfileId,
    pub target: String,
    pub program_args: Vec<String>,
    pub environment: BTreeMap<String, String>,
    pub capabilities: BTreeSet<String>,
    pub required_features: Vec<ExecutionFeatureRequirement>,
    pub trait_lock: Option<PathBuf>,
    pub trait_artifacts: Vec<PathBuf>,
    pub trait_code_artifacts: Vec<PathBuf>,
    pub stage_timeout_ms: Option<u64>,
    pub budget: ResourceBudget,
    pub resource_baselines: reml_contracts::resource_limits::ResourceBaselines,
    pub trace: bool,
    pub max_trace_events: usize,
    pub break_expr_ids: BTreeSet<usize>,
    pub source_breakpoints: Vec<SourceBreakpoint>,
    pub step_mode: DebugStepMode,
    pub step_reference_depth: usize,
    pub deterministic_seed: u64,
    pub experimental_effects: bool,
    pub production_lints: bool,
}

fn outcome_base(options: &MirRunOptions) -> ExecutionOutcome {
    ExecutionOutcome {
        compatibility: ExecutionCompatibility::current(&options.compiler_version),
        engine: ExecutionEngineId::Mir,
        profile: options.profile,
        target: options.target.clone(),
        termination: ExecutionTerminationKind::InternalFailure,
        exit_status: None,
        signal: None,
        stdout: String::new(),
        stderr: String::new(),
        diagnostics: Vec::new(),
        audit: Vec::new(),
        timings: Vec::new(),
        artifact_directory: None,
        cache_key: None,
        cache_status: ExecutionCacheStatus::Disabled,
    }
}

pub fn run_mir_source(options: &MirRunOptions, toolchain: &MirToolchain) -> ExecutionOutcome {
    run_mir_source_with_profile(options, toolchain, None)
}

pub fn run_mir_source_with_profile(
    options: &MirRunOptions,
    toolchain: &MirToolchain,
    profiling: Option<(&ProfileRecorder, Option<Duration>)>,
) -> ExecutionOutcome {
    let mut outcome = outcome_base(options);
    if let Err(error) =
        validate_execution_feature_requirements(ExecutionEngineId::Mir, &options.required_features)
    {
        outcome.termination = ExecutionTerminationKind::Rejected;
        outcome.diagnostics.push(ExecutionDiagnostic {
            code: error.code.into(),
            message: error.message(ExecutionEngineId::Mir),
            stage: Some("feature_preflight".into()),
            details: error.diagnostic_details(ExecutionEngineId::Mir),
        });
        return outcome;
    }
    if options.profile == ExecutionProfileId::Const && !options.capabilities.is_empty() {
        outcome.termination = ExecutionTerminationKind::Rejected;
        outcome.diagnostics.push(ExecutionDiagnostic {
            code: "execution.capability.denied".into(),
            message: "const profile cannot grant effect capabilities".into(),
            stage: Some("policy".into()),
            details: Default::default(),
        });
        return outcome;
    }
    if !options.source.is_file() {
        outcome.termination = ExecutionTerminationKind::Rejected;
        outcome.diagnostics.push(ExecutionDiagnostic {
            code: "execution.mir.source_unavailable".into(),
            message: "source is not a file".into(),
            stage: None,
            details: Default::default(),
        });
        return outcome;
    }
    let workspace = match tempfile::Builder::new().prefix("reml-mir-").tempdir() {
        Ok(value) => value,
        Err(error) => {
            outcome.diagnostics.push(ExecutionDiagnostic {
                code: "execution.mir.internal_failure".into(),
                message: error.to_string(),
                stage: Some("load".into()),
                details: Default::default(),
            });
            return outcome;
        }
    };
    let mir_path = workspace.path().join("module.mir.json");
    let started = Instant::now();
    let mut args = vec!["--output".into(), "json".into()];
    args.extend(super::frontend_capability_args(&options.capabilities));
    args.extend_from_slice(&options.frontend_arguments);
    if let Some(manifest) = &options.manifest {
        manifest.append_args(&mut args);
    }
    if options.experimental_effects {
        args.push("--experimental-effects".into());
    }
    if options.production_lints {
        args.extend(["--build-profile".into(), "release".into()]);
    }
    if let Some(label) = options.source_label.as_deref() {
        args.extend(["--source-label".into(), label.into()]);
    }
    args.extend(["--emit-mir".into(), mir_path.to_string_lossy().into_owned()]);
    if let Some(lock) = &options.trait_lock {
        args.extend(["--trait-lock".into(), lock.to_string_lossy().into_owned()]);
    }
    for artifact in &options.trait_artifacts {
        args.extend([
            "--trait-artifact".into(),
            artifact.to_string_lossy().into_owned(),
        ]);
    }
    for artifact in &options.trait_code_artifacts {
        args.extend([
            "--trait-code-artifact".into(),
            artifact.to_string_lossy().into_owned(),
        ]);
    }
    for source_module in &options.source_modules {
        args.extend([
            "--source-module".into(),
            source_module.to_string_lossy().into_owned(),
        ]);
    }
    args.push(options.source.to_string_lossy().into_owned());
    let frontend = command_output(
        &toolchain.frontend,
        &args,
        None,
        options.stage_timeout_ms,
        false,
    );
    outcome.timings.push(ExecutionStageTiming {
        stage: "frontend".into(),
        elapsed_ns: u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX),
    });
    if let Ok(output) = &frontend {
        outcome
            .audit
            .extend(crate::frontend_config_audit(&output.stdout));
    }
    match frontend {
        Ok(value) if value.status.success() && !value.timed_out => {}
        Ok(value)
            if !value.timed_out
                && crate::frontend_emitted_mir_with_warnings(value.status, &mir_path) =>
        {
            outcome.diagnostics = crate::frontend_warning_diagnostics(&value.stdout);
        }
        Ok(value) if value.timed_out => {
            outcome.termination = ExecutionTerminationKind::TimedOut;
            outcome.diagnostics.push(ExecutionDiagnostic {
                code: "execution.mir.frontend_timed_out".into(),
                message: "frontend timed out".into(),
                stage: Some("frontend".into()),
                details: Default::default(),
            });
            return outcome;
        }
        Ok(value) => {
            outcome.termination = ExecutionTerminationKind::Rejected;
            outcome.stderr = String::from_utf8_lossy(&value.stderr).into_owned();
            outcome.diagnostics = crate::sanitized_frontend_diagnostics(
                &value.stdout,
                "execution.mir.frontend_failed",
                "frontend rejected source before MIR execution",
            );
            return outcome;
        }
        Err(error) => {
            outcome.diagnostics.push(ExecutionDiagnostic {
                code: "execution.mir.frontend_unavailable".into(),
                message: error.to_string(),
                stage: Some("frontend".into()),
                details: Default::default(),
            });
            return outcome;
        }
    }

    let started = Instant::now();
    let bytes = match fs::read(&mir_path) {
        Ok(value) => value,
        Err(error) => {
            outcome.diagnostics.push(ExecutionDiagnostic {
                code: "execution.mir.internal_failure".into(),
                message: error.to_string(),
                stage: Some("prelink".into()),
                details: Default::default(),
            });
            return outcome;
        }
    };
    let trait_witness_audit = crate::trait_witness_audit_event(&bytes);
    let program = match load_native_mir_program(&bytes) {
        Ok(value) => value,
        Err(error) => {
            outcome.termination = ExecutionTerminationKind::Rejected;
            outcome.diagnostics.push(ExecutionDiagnostic {
                code: error.code.into(),
                message: error.message.into(),
                stage: Some("prelink".into()),
                details: error.details,
            });
            return outcome;
        }
    };
    outcome.timings.push(ExecutionStageTiming {
        stage: "mir_prelink".into(),
        elapsed_ns: u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX),
    });

    let host = match options.profile {
        ExecutionProfileId::Deterministic => {
            let mut host = HostMode::deterministic(options.deterministic_seed);
            if let HostMode::Deterministic {
                unix_time_ns,
                monotonic_ns,
                environment,
                ..
            } = &mut host
            {
                if let Some(seconds) = options
                    .environment
                    .get("REML_E2E_TIME_START_EPOCH")
                    .and_then(|value| value.parse::<i128>().ok())
                {
                    *unix_time_ns = seconds.saturating_mul(1_000_000_000);
                }
                if let Some(seconds) = options
                    .environment
                    .get("REML_E2E_TIME_MONOTONIC_EPOCH")
                    .and_then(|value| value.parse::<i128>().ok())
                {
                    *monotonic_ns = seconds.saturating_mul(1_000_000_000);
                }
                *environment = options.environment.clone();
            }
            host
        }
        ExecutionProfileId::Const => HostMode::Deny,
        ExecutionProfileId::Normal | ExecutionProfileId::Debug => HostMode::Normal {
            environment: options.environment.clone(),
        },
    };
    let entry_arity = program.entry_arity("main");
    let program_args = options.program_args.clone();
    let started = Instant::now();
    let interpreter_options = InterpreterOptions {
        profile: options.profile,
        capabilities: options.capabilities.clone(),
        capability_stages: Default::default(),
        program_args: options.program_args.clone(),
        test_case_id: None,
        budget: options.budget.clone(),
        resource_baselines: options.resource_baselines,
        debug: DebugOptions {
            trace: options.trace,
            max_trace_events: options.max_trace_events,
            break_expr_ids: options.break_expr_ids.clone(),
            source_breakpoints: options.source_breakpoints.clone(),
            conditional_breakpoints: Vec::new(),
            step_mode: options.step_mode,
            step_reference_depth: options.step_reference_depth,
            controller: None,
        },
        host,
        cancellation: Arc::new(AtomicBool::new(false)),
    };
    // ResourceBudget limits the number of MIR frames. Evaluate on a dedicated stack so recursion
    // in the Rust evaluator does not exhaust the main thread's platform stack first.
    let interpreted = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("reml-mir-interpreter".into())
            .stack_size(MIR_INTERPRETER_STACK_BYTES)
            .spawn_scoped(scope, move || {
                let args = match entry_arity {
                    Some(0) => Vec::new(),
                    Some(1) => vec![MirValue::Array(
                        program_args.into_iter().map(MirValue::String).collect(),
                    )],
                    _ => Vec::new(),
                };
                let interpreted = match profiling {
                    Some((recorder, interval)) => std::thread::scope(|scope| {
                        let (finished, wait) = std::sync::mpsc::channel::<()>();
                        if let Some(interval) = interval {
                            scope.spawn(move || {
                                while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
                                    wait.recv_timeout(interval)
                                {
                                    recorder.sample();
                                }
                            });
                        }
                        let result =
                            program.run_profiled("main", args, interpreter_options, recorder);
                        drop(finished);
                        result
                    }),
                    None => program.run("main", args, interpreter_options),
                };
                MirExecutionProjection {
                    exit_status: interpreted.exit_status,
                    stdout: interpreted.stdout,
                    stderr: interpreted.stderr,
                    diagnostic: interpreted
                        .diagnostic
                        .map(|error| (error.code.into(), error.message.into(), error.details)),
                    usage: interpreted.usage,
                    operations: interpreted.operations,
                    emitted_diagnostics: interpreted.emitted_diagnostics,
                    resource_audit: interpreted.resource_audit,
                    test_events: interpreted.advanced_test_events,
                    trace: interpreted.trace,
                    breakpoints: interpreted.breakpoints,
                }
            })
            .map_err(|error| error.to_string())?
            .join()
            .map_err(|_| "MIR interpreter thread panicked".to_string())
    });
    let interpreted = match interpreted {
        Ok(value) => value,
        Err(message) => {
            outcome.termination = ExecutionTerminationKind::InternalFailure;
            outcome.diagnostics.push(ExecutionDiagnostic {
                code: "execution.mir.internal_failure".into(),
                message,
                stage: Some("mir_execute".into()),
                details: Default::default(),
            });
            return outcome;
        }
    };
    outcome.timings.push(ExecutionStageTiming {
        stage: "mir_execute".into(),
        elapsed_ns: u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX),
    });
    outcome.stdout = interpreted.stdout;
    outcome.stderr = interpreted.stderr;
    outcome.audit.extend([
        json!({"event":"execution.started","engine":"mir","profile":format!("{:?}", options.profile).to_lowercase()}),
        json!({"event":"execution.mir.usage","steps":interpreted.usage.steps,"peak_call_depth":interpreted.usage.peak_call_depth,"allocation_bytes":interpreted.usage.allocation_bytes,"operation_count":interpreted.usage.operation_count}),
        json!({"event":"execution.mir.operations","operations":interpreted.operations}),
        json!({"event":"execution.mir.emitted_diagnostics","diagnostics":interpreted.emitted_diagnostics}),
        json!({"event":"execution.mir.trace","events":interpreted.trace,"breakpoints":interpreted.breakpoints}),
        json!({"event":"execution.completed","engine":"mir"}),
    ]);
    outcome.audit.extend(interpreted.resource_audit);
    // 互換runnerには詳細を渡し、v1のイベントファイルは公開スキーマに合わせる。
    if !interpreted.test_events.is_empty()
        && std::env::var_os("REML_TEST_EVENTS_PATH").is_some_and(|path| !path.is_empty())
    {
        outcome.audit.push(json!({
            "event": MIR_TEST_EVENTS_AUDIT,
            "events": interpreted.test_events,
        }));
    }
    if let Some(event) = trait_witness_audit {
        outcome.audit.push(event);
    }
    if let Some((code, message, details)) = interpreted.diagnostic {
        outcome.termination = if code == "execution.mir.budget_exhausted" {
            ExecutionTerminationKind::TimedOut
        } else if code == "execution.program.panic" || code == reml_mir::MODULE_INITIALIZATION_CYCLE
        {
            ExecutionTerminationKind::Exited
        } else if code == "execution.mir.internal_failure" {
            ExecutionTerminationKind::InternalFailure
        } else {
            ExecutionTerminationKind::Rejected
        };
        outcome.exit_status =
            (outcome.termination == ExecutionTerminationKind::Exited).then_some(1);
        let stage = details.get("stage").and_then(serde_json::Value::as_str);
        outcome.diagnostics.push(ExecutionDiagnostic {
            code,
            message,
            stage: Some(stage.unwrap_or("mir_execute").into()),
            details,
        });
    } else {
        outcome.termination = ExecutionTerminationKind::Exited;
        outcome.exit_status = interpreted.exit_status;
    }
    outcome
}

pub fn budget_from_cli(
    max_steps: u64,
    max_call_depth: usize,
    max_allocation_bytes: u64,
    wall_timeout_ms: u64,
) -> ResourceBudget {
    ResourceBudget {
        max_steps,
        max_cleanup_steps: ResourceBudget::default().max_cleanup_steps,
        max_call_depth,
        max_allocation_bytes,
        wall_time: Duration::from_millis(wall_timeout_ms),
        cleanup_wall_time: ResourceBudget::default().cleanup_wall_time,
    }
}
