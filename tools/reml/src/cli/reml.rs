//! CLI that explicitly selects an execution engine for Reml source.

mod add_command;
mod aot_tests;
mod architecture_command;
mod cache_command;
mod capability_command;
mod check_command;
mod commands_command;
mod completion_command;
mod discovery_command;
mod dispatch;
mod engine_command;
mod export_c_command;
mod first_class;
mod format_command;
mod help;
mod junit_report;
mod language_command;
mod lsp_command;
mod management;
mod measure_command;
mod new_command;
mod plugin_command;
mod profile_command;
mod publish_command;
mod registry_audit;
mod registry_command;
mod release_command;
mod run_build_arguments;
mod run_build_command;
mod schedule_command;
mod subsystem;
mod target_command;
mod test_command;
mod test_error;
mod test_history;
mod test_list;
mod test_support;
mod toolchain_command;
mod version_command;

use help::{detailed_execution_usage, fail, print_command_help, root_help, stage_label};
use junit_report::{junit_from_test_report, xml_escape};
use subsystem::tool_path as internal_tool_path;
use test_history::{load_failed_test_ids, persist_last_test_report};
use test_list::run as run_test_list;
use test_support::{
    emit_test_event, read_test_assertions, sha256_file_optional, test_case_report,
    test_failure_phase, test_report_diagnostic, test_report_termination, test_timeout_millis,
    CaseExecution, CaseIdentity, CasePhases, TestEventIdentity,
};

use reml_contracts::build::{
    BuildArtifactKind, BuildArtifactRequest, ProjectArtifactMetadata, RunArtifactMetadata,
    RUN_ARTIFACT_METADATA_SCHEMA,
};
use reml_contracts::cli::{
    BuildProfileId, CliGlobalOptions, CliOutputFormat, TargetSelector,
    CLI_SUBSYSTEM_PROTOCOL_SCHEMA,
};
use reml_contracts::cli_surface::{canonical_cli_surface, CliCommandStage};
use reml_contracts::execution::{
    ExecutionAvailabilityPhase, ExecutionAvailabilityProblem, ExecutionContentIdentity,
    ExecutionEngineId, ExecutionEvent, ExecutionFeatureRequirement, ExecutionOutcome,
    ExecutionOutcomeV2, ExecutionOutputCapture, ExecutionProfileId, ExecutionStreamCapture,
    ExecutionTerminationKind, EXECUTION_EVENT_SCHEMA,
};
use reml_contracts::testing::{
    stable_sha256, TestCaseResultV2, TestEventKind, TestReportCountsV2, TestReportV2,
    TestReproductionV2, TestStatus, TEST_REPORT_V2_SCHEMA,
};
use reml_driver::target_resolver::resolve_target_selector;
use reml_execution::compile_run::{
    compile_and_run, compile_native_artifact, CompileRunOptions, CompileRunToolchain,
};
use reml_execution::component_wasm::{
    compile_and_run_library_component, compile_library_component,
};
use reml_execution::core_wasm::{
    compile_and_run_core_wasm, compile_core_reactor_module, CoreWasmToolchain,
};
use reml_execution::lli::{run_lli, LliOptions, LliToolchain};
use reml_execution::mir_run::{budget_from_cli, run_mir_source, MirRunOptions, MirToolchain};
use reml_execution::orc::{check_orc_executor, run_orc, OrcOptions, OrcToolchain};
use reml_execution::project::{discover_project_root, ProjectBuildContext};
use reml_execution::source_input::{CliSourceInput, PreparedExecutionSource};
use reml_execution::testing::{
    discover_source_with_effects, execute_mir_source_with_start, select_tests, selection_counts,
    FirstClassTestOutcome, MirTestExecutionOptions, TestEffectOptions, TestSelector,
};
use reml_execution::wasi_component::{
    compile_and_run_wasi_command_component, compile_wasi_command_component, WasiCommandRunOptions,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

static ACTIVE_INLINE_TEMPORARY: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

fn register_inline_temporary(path: Option<&std::path::Path>) {
    let slot = ACTIVE_INLINE_TEMPORARY.get_or_init(|| Mutex::new(None));
    *slot.lock().expect("inline temporary lock") = path.map(PathBuf::from);
}

fn cleanup_inline_temporary() {
    let Some(slot) = ACTIVE_INLINE_TEMPORARY.get() else {
        return;
    };
    let Some(path) = slot.lock().expect("inline temporary lock").take() else {
        return;
    };
    let _ = fs::remove_dir_all(path);
}

fn parse_feature_requirement(value: &str) -> Result<ExecutionFeatureRequirement, String> {
    let (id, version) = match value.rsplit_once('@') {
        Some((id, version)) => (
            id,
            version
                .parse::<u32>()
                .map_err(|_| format!("invalid feature version: {value}"))?,
        ),
        None => (value, 1),
    };
    if id.is_empty() || version == 0 {
        return Err(format!("invalid feature requirement: {value}"));
    }
    Ok(ExecutionFeatureRequirement {
        id: id.into(),
        min_version: version,
    })
}

fn parse_profile(value: &str) -> Result<ExecutionProfileId, String> {
    match value {
        "normal" => Ok(ExecutionProfileId::Normal),
        "deterministic" => Ok(ExecutionProfileId::Deterministic),
        "debug" => Ok(ExecutionProfileId::Debug),
        "const" => Ok(ExecutionProfileId::Const),
        _ => Err(format!("unknown profile: {value}")),
    }
}

fn take_value(args: &[String], index: &mut usize, option: &str) -> Result<String, String> {
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| format!("{option} requires a value"))
}

pub fn main() {
    configure_bundled_tool_path();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some(reml_execution::native_aot::INTERNAL_CODEGEN) {
        let [_, backend, mir, output, optimization] = args.as_slice() else {
            fail("内部コード生成の引数が不足しています".into());
        };
        let backend = reml_execution::native_aot::NativeBackend::parse(backend)
            .unwrap_or_else(|| fail("内部コード生成のバックエンドが不明です".into()));
        if let Err(error) = reml_execution::native_aot::emit(
            backend,
            std::path::Path::new(mir),
            std::path::Path::new(output),
            optimization,
        ) {
            error.report();
        }
        return;
    }
    #[cfg(feature = "cranelift-jit")]
    if args.first().map(String::as_str) == Some(reml_execution::native_aot::INTERNAL_CRANELIFT_JIT) {
        let [_, mir, optimization] = args.as_slice() else {
            fail("内部 Cranelift JIT 実行の引数が不足しています".into());
        };
        match reml_execution::native_aot::run_cranelift_jit(
            std::path::Path::new(mir),
            optimization,
        ) {
            Ok(code) => std::process::exit(code),
            Err(error) => error.report(),
        }
    }
    if dispatch::handled(&args) {
        return;
    }
    run_build_command::run(&args);
}

fn content_identity(path: &std::path::Path) -> ExecutionContentIdentity {
    let logical_id = path
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned);
    let sha256 = fs::read(path).ok().map(|bytes| {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        format!("{:x}", hasher.finalize())
    });
    ExecutionContentIdentity { logical_id, sha256 }
}

fn json_identity(logical_id: &str, value: &serde_json::Value) -> ExecutionContentIdentity {
    let mut hasher = Sha256::new();
    hasher.update(serde_json::to_vec(value).expect("identity JSON must serialize"));
    ExecutionContentIdentity {
        logical_id: Some(logical_id.into()),
        sha256: Some(format!("{:x}", hasher.finalize())),
    }
}

fn capture_from_audit(audit: &[serde_json::Value]) -> Option<ExecutionOutputCapture> {
    let event = audit
        .iter()
        .rev()
        .find(|event| event["event"] == "execution.output_capture")?;
    let stream = |name: &str| -> Option<ExecutionStreamCapture> {
        let value = event.get(name)?;
        Some(ExecutionStreamCapture {
            limit_bytes: value.get("limit_bytes").and_then(serde_json::Value::as_u64),
            captured_bytes: value
                .get("captured_bytes")
                .and_then(serde_json::Value::as_u64),
            discarded_bytes: value
                .get("discarded_bytes")
                .and_then(serde_json::Value::as_u64),
            complete: value.get("complete").and_then(serde_json::Value::as_bool),
        })
    };
    Some(ExecutionOutputCapture {
        policy: event
            .get("policy")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("unknown")
            .into(),
        stdout: stream("stdout")?,
        stderr: stream("stderr")?,
    })
}

fn audit_string(audit: &[serde_json::Value], field: &str) -> Option<String> {
    audit
        .iter()
        .rev()
        .find_map(|event| event.get(field).and_then(serde_json::Value::as_str))
        .map(str::to_owned)
}

fn populate_resources_from_audit(outcome: &mut ExecutionOutcomeV2, audit: &[serde_json::Value]) {
    for (field, canonical) in [
        ("fuel", "fuel"),
        ("memory_limit_bytes", "memory_bytes"),
        ("allocation_limit_bytes", "allocation_bytes"),
        ("applied_scheduler_slots", "scheduler_slots"),
        ("timeout_ms", "timeout_ms"),
        ("stdout_limit", "stdout_bytes"),
    ] {
        if let Some(value) = audit
            .iter()
            .rev()
            .filter(|event| {
                event.get("consumer").and_then(serde_json::Value::as_str) != Some("mir_graph")
            })
            .find_map(|event| event.get(field).and_then(serde_json::Value::as_u64))
        {
            outcome.resources.ceilings.insert(canonical.into(), value);
        }
    }
    if outcome.resources.ceilings.is_empty() {
        outcome.resources.not_applicable.insert(
            "host_resource_observation".into(),
            "producer did not report resource ceilings".into(),
        );
    }
    if outcome.resources.ceilings.contains_key("memory_bytes") {
        outcome.resources.not_applicable.insert(
            "peak_memory_bytes".into(),
            "Wasmtime StoreLimits does not expose a stable peak observation".into(),
        );
    }
}

fn append_execution_event(
    path: &std::path::Path,
    sequence: u64,
    engine: ExecutionEngineId,
    profile: ExecutionProfileId,
    stage: &str,
    phase: &str,
    detail: Option<String>,
) {
    let event = ExecutionEvent {
        schema: EXECUTION_EVENT_SCHEMA.into(),
        sequence,
        engine,
        profile,
        stage: stage.into(),
        phase: phase.into(),
        detail,
    };
    let encoded = serde_json::to_string(&event).unwrap_or_else(|error| fail(error.to_string()));
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap_or_else(|error| fail(error.to_string()));
    writeln!(file, "{encoded}").unwrap_or_else(|error| fail(error.to_string()));
}

fn run_commands_command(args: &[String]) {
    commands_command::run(args)
}

fn run_version_command(args: &[String]) {
    version_command::run(args)
}

fn run_language_command(args: &[String]) {
    language_command::run(args)
}

fn parse_common_option(args: &[String], index: &mut usize, options: &mut CliGlobalOptions) -> bool {
    management::parse_common_option(args, index, options)
}

fn finish_management_command(command_id: &str, options: &CliGlobalOptions, item_count: usize) {
    management::finish(command_id, options, item_count)
}

fn run_completion_command(args: &[String]) {
    completion_command::run(args)
}

fn reject_unavailable_or_unknown(command: &str) -> ! {
    let prefix = format!("reml {command}");
    let descriptors: Vec<_> = canonical_cli_surface()
        .commands
        .into_iter()
        .filter(|descriptor| {
            descriptor.public
                && (descriptor.invocation == prefix
                    || descriptor.invocation.starts_with(&format!("{prefix} ")))
        })
        .collect();
    if descriptors.is_empty() {
        eprintln!("cli.command.unknown: {command}");
        std::process::exit(2);
    }
    let stage = descriptors
        .iter()
        .map(|descriptor| descriptor.stage)
        .min_by_key(|stage| match stage {
            CliCommandStage::Stable => 0,
            CliCommandStage::Experimental => 1,
            CliCommandStage::Planned => 2,
            CliCommandStage::Deferred => 3,
            CliCommandStage::Internal => 4,
        })
        .unwrap_or(CliCommandStage::Deferred);
    let code = if matches!(stage, CliCommandStage::Planned | CliCommandStage::Deferred) {
        "cli.command.unavailable"
    } else {
        "cli.command.not_integrated"
    };
    eprintln!("{code}: reml {command} is {}", stage_label(stage));
    std::process::exit(1);
}

fn run_plugin_command(args: &[String]) -> ! {
    plugin_command::run(args)
}

fn run_format_command(args: &[String]) -> ! {
    format_command::run(args)
}

fn run_lsp_command(args: &[String]) -> ! {
    lsp_command::run(args)
}

fn run_check_command(args: &[String]) -> ! {
    check_command::run(args)
}

fn run_architecture_command(args: &[String]) -> ! {
    architecture_command::run(args)
}

fn run_measure_command(args: &[String]) -> ! {
    measure_command::run(args)
}

fn run_release_command(args: &[String]) -> ! {
    release_command::run(args)
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut digest = Sha256::new();
    digest.update(bytes);
    format!("{:x}", digest.finalize())
}

fn run_test_command(args: &[String]) -> ! {
    test_command::run(args)
}

struct FirstClassRunRequest<'a> {
    selector: &'a TestSelector,
    capabilities: &'a [String],
    environment: &'a BTreeMap<String, String>,
    io_fixture: Option<&'a reml_interpreter::TestIoFixture>,
    effects: &'a TestEffectOptions,
    engine: &'a str,
    profile: &'a str,
    target: &'a str,
    report: &'a str,
    retry: u32,
    suite_timeout_ms: Option<u64>,
    infrastructure_timeout_ms: u64,
    cleanup_timeout_ms: u64,
}

fn execute_aot_test_descriptors(
    source: &std::path::Path,
    descriptors: &[reml_contracts::testing::TestDescriptor],
    request: &FirstClassRunRequest<'_>,
    suite_deadline: Option<Instant>,
    on_start: &mut dyn FnMut(&str),
) -> Vec<FirstClassTestOutcome> {
    aot_tests::execute(
        source,
        descriptors,
        &aot_tests::Settings {
            selector: request.selector,
            capabilities: request.capabilities,
            environment: request.environment,
            io_fixture: request.io_fixture,
            effects: request.effects,
            profile: request.profile,
            infrastructure_timeout_ms: request.infrastructure_timeout_ms,
            cleanup_timeout_ms: request.cleanup_timeout_ms,
        },
        suite_deadline,
        on_start,
    )
}

fn run_new_command(args: &[String]) -> ! {
    new_command::run(args)
}

fn run_add_command(args: &[String]) -> ! {
    add_command::run(args, "add")
}

fn run_target_command(args: &[String]) -> ! {
    target_command::run(args)
}

fn run_toolchain_command(args: &[String]) -> ! {
    toolchain_command::run(args)
}

fn run_publish_command(args: &[String]) -> ! {
    publish_command::run(args)
}

fn run_registry_command(args: &[String]) -> ! {
    registry_command::run(args)
}

fn run_capability_command(args: &[String]) -> ! {
    capability_command::run(args)
}

fn run_engine_command(args: &[String]) {
    engine_command::run(args)
}

fn engine_problem(
    phase: ExecutionAvailabilityPhase,
    code: impl Into<String>,
    component: impl Into<String>,
    message: impl Into<String>,
) -> ExecutionAvailabilityProblem {
    ExecutionAvailabilityProblem {
        phase,
        code: code.into(),
        component: component.into(),
        message: message.into(),
        required: None,
        actual: None,
    }
}

fn orc_preflight_problem(
    toolchain: Result<&CompileRunToolchain, &String>,
) -> Option<ExecutionAvailabilityProblem> {
    if !cfg!(feature = "orc-jit") {
        return Some(engine_problem(
            ExecutionAvailabilityPhase::BuildConfiguration,
            "execution.jit.orc_unavailable",
            "orc-jit-feature",
            "reml was built without the orc-jit feature",
        ));
    }
    let executor = std::env::current_exe()
        .ok()
        .map(|path| path.with_file_name(executable_name("reml_orc_executor")));
    if let Err(message) = executor
        .ok_or_else(|| "current executable path is unavailable".to_string())
        .and_then(|path| check_orc_executor(&path))
    {
        return Some(engine_problem(
            ExecutionAvailabilityPhase::ExecutorDiscovery,
            "execution.jit.executor_unavailable",
            "reml_orc_executor",
            message,
        ));
    }
    match toolchain {
        Ok(toolchain) => compile_toolchain_problem(toolchain, false).map(|message| {
            engine_problem(
                ExecutionAvailabilityPhase::ToolchainDiscovery,
                "execution.jit.compiler_unavailable",
                "jit-compiler-toolchain",
                message,
            )
        }),
        Err(error) => Some(engine_problem(
            ExecutionAvailabilityPhase::ToolchainDiscovery,
            "execution.jit.compiler_unavailable",
            "jit-compiler-toolchain",
            error.clone(),
        )),
    }
}

fn compile_toolchain_problem(
    toolchain: &CompileRunToolchain,
    require_codegen_tools: bool,
) -> Option<String> {
    let mut required = vec![
        (&toolchain.frontend, "frontend"),
        (&toolchain.backend, "backend"),
        (&toolchain.opt, "opt"),
        (&toolchain.runtime_native, "native runtime"),
        (&toolchain.runtime_rust, "Rust runtime"),
    ];
    if require_codegen_tools {
        required.extend([(&toolchain.llc, "llc"), (&toolchain.linker, "linker")]);
    }
    required.into_iter().find_map(|(path, label)| {
        (!command_path_available(path))
            .then(|| format!("{label} is unavailable: {}", path.display()))
    })
}

fn aot_preflight_problem(
    toolchain: Result<&CompileRunToolchain, &String>,
    check_llvm_tools: bool,
) -> Option<ExecutionAvailabilityProblem> {
    let message = match toolchain {
        Ok(toolchain) if check_llvm_tools => compile_toolchain_problem(toolchain, true),
        Ok(_) => None,
        Err(error) => Some(error.clone()),
    };
    message.map(|message| {
        engine_problem(
            ExecutionAvailabilityPhase::ToolchainDiscovery,
            "execution.aot.toolchain_unavailable",
            "native-toolchain",
            message,
        )
    })
}

fn configure_bundled_tool_path() {
    let Some(bin) = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(PathBuf::from))
    else {
        return;
    };
    let Some(current) = std::env::var_os("PATH") else {
        std::env::set_var("PATH", &bin);
        return;
    };
    let mut paths = vec![bin.clone()];
    paths.extend(std::env::split_paths(&current).filter(|path| path != &bin));
    if let Ok(joined) = std::env::join_paths(paths) {
        std::env::set_var("PATH", joined);
    }
}

fn command_path_available(path: &std::path::Path) -> bool {
    path.is_file()
        || (path.components().count() == 1 && path.to_str().and_then(find_command).is_some())
}

fn find_command(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|path| path.join(executable_name(name)))
            .find(|path| path.is_file())
    })
}

fn executable_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.into()
    }
}

fn run_cache_command(args: &[String]) {
    cache_command::run(args)
}

fn command_failed(message: String) -> ! {
    cleanup_inline_temporary();
    eprintln!("{message}");
    std::process::exit(1);
}
