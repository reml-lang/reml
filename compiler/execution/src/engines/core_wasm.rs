//! Internal build, validation, and execution for `wasm32-unknown-unknown` Core modules.

use super::compile_run::frontend_artifact_args;
use crate::compile_run::CompileRunOptions;
use reml_contracts::execution::{
    native_launch_capabilities, runtime_symbol_target_class, ExecutionCacheStatus,
    ExecutionCompatibility, ExecutionDiagnostic, ExecutionEngineId, ExecutionHostProfile,
    ExecutionOutcome, ExecutionStageTiming, ExecutionTargetContract, ExecutionTerminationKind,
    RuntimeSymbolTargetClass, WASM_OBSERVE_RUNTIME_SYMBOLS, WASM_OBSERVE_VALUE_RUNTIME_SYMBOLS,
};
use reml_contracts::wasm_artifact::{
    WasmArtifactManifest, WasmLaunchRequirement, WASM_ARTIFACT_MANIFEST_SCHEMA,
};
use reml_mir::{is_canonical_capability_id, CapabilityStage, MirCapabilityRequirement};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;
use wasmparser::{
    KnownCustom, Linking, Parser, Payload, SymbolFlags, SymbolInfo, TypeRef, Validator,
    WasmFeatures,
};
use wasmtime::{
    Config, Engine, Instance, Module, Store, StoreLimits, StoreLimitsBuilder, Trap, WasmBacktrace,
};

const CORE_WASM_FUEL: u64 = 10_000_000;
const CORE_WASM_MEMORY_BYTES: usize = 64 * 1024 * 1024;
const CORE_WASM_TIMEOUT_MS: u64 = 30_000;
const WASM_PANIC_REPORT: &str = "reml_wasm_panic_report_v1";
const WASM_PREPARE_LAUNCH_GRANTS: &str = "reml_wasm_prepare_launch_grants_v1";
const WASM_PANIC_REPORT_LIMIT: usize = 16_384;
const WASI_PANIC_PREFIX: &str = "REML_WASM_PANIC_V1 ";

struct CoreWasmState {
    limits: StoreLimits,
}

#[derive(Clone, Debug)]
pub struct CoreWasmToolchain {
    pub frontend: PathBuf,
    pub backend: PathBuf,
    pub llc: PathBuf,
    pub wasm_ld: PathBuf,
    pub clang: PathBuf,
    pub portable_runtime_source: PathBuf,
    pub component_adapter_source: PathBuf,
    pub wasi_command_adapter_source: PathBuf,
}

impl CoreWasmToolchain {
    pub fn discover() -> Self {
        let compiler_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("execution crate is under compiler");
        Self {
            frontend: std::env::var_os("REML_FRONTEND")
                .map(PathBuf::from)
                .unwrap_or_else(|| compiler_dir.join("frontend/target/debug/reml_frontend")),
            backend: std::env::var_os("REML_BACKEND")
                .map(PathBuf::from)
                .unwrap_or_else(|| compiler_dir.join("backend/llvm/target/debug/reml_backend")),
            llc: std::env::var_os("REML_WASM_LLC")
                .or_else(|| std::env::var_os("REML_LLC"))
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("llc")),
            wasm_ld: std::env::var_os("REML_WASM_LD")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("wasm-ld")),
            clang: std::env::var_os("REML_WASM_CLANG")
                .or_else(|| std::env::var_os("REML_CLANG"))
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("clang")),
            portable_runtime_source: compiler_dir.join("../runtime/wasm/portable_core.c"),
            component_adapter_source: compiler_dir.join("../runtime/wasm/component_adapter.c"),
            wasi_command_adapter_source: compiler_dir
                .join("../runtime/wasm/wasi_command_adapter.c"),
        }
    }
}

pub(crate) fn sha256_bytes(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub(crate) fn sha256_file(path: &Path) -> Result<String, String> {
    fs::read(path)
        .map(|bytes| sha256_bytes(&bytes))
        .map_err(|error| error.to_string())
}

pub(super) fn tool_version(path: &Path) -> Result<String, String> {
    let output = crate::command_output(path, &["--version".into()], None, Some(3000), false)
        .map_err(|error| error.to_string())?;
    if output.timed_out || !output.status.success() {
        return Err(format!("{} --version failed", path.display()));
    }
    let text = if output.stdout.is_empty() {
        String::from_utf8_lossy(&output.stderr)
    } else {
        String::from_utf8_lossy(&output.stdout)
    };
    tool_version_line(&text)
        .map(str::to_owned)
        .ok_or_else(|| format!("{} --version returned no version", path.display()))
}

fn tool_version_line(text: &str) -> Option<&str> {
    let mut lines = text.lines().map(str::trim);
    lines
        .clone()
        .find(|line| tool_major(line).is_some())
        .or_else(|| lines.find(|line| !line.is_empty()))
}

fn tool_major(version: &str) -> Option<u32> {
    version.split_whitespace().find_map(|token| {
        let numeric = token.trim_start_matches(|ch: char| !ch.is_ascii_digit());
        if numeric.is_empty() {
            None
        } else {
            numeric.split('.').next()?.parse().ok()
        }
    })
}

pub fn validate_wasm_toolchain_versions(
    toolchain: &CoreWasmToolchain,
) -> Result<BTreeMap<String, String>, (String, String)> {
    let versions = [
        ("clang", toolchain.clang.as_path()),
        ("llc", toolchain.llc.as_path()),
        ("wasm_ld", toolchain.wasm_ld.as_path()),
    ]
    .into_iter()
    .map(|(name, path)| {
        tool_version(path)
            .map(|version| (name.to_string(), version))
            .map_err(|message| ("execution.wasm.toolchain_unavailable".into(), message))
    })
    .collect::<Result<BTreeMap<_, _>, _>>()?;
    validate_wasm_tool_version_map(&versions)?;
    for (path, name) in [
        (&toolchain.frontend, "frontend"),
        (&toolchain.backend, "backend"),
    ] {
        let in_path = path.components().count() == 1
            && std::env::var_os("PATH").is_some_and(|paths| {
                std::env::split_paths(&paths).any(|directory| {
                    directory.join(path).is_file()
                        || cfg!(windows) && directory.join(path).with_extension("exe").is_file()
                })
            });
        if !path.is_file() && !in_path {
            return Err((
                "execution.wasm.toolchain_unavailable".into(),
                format!("{name} is unavailable: {}", path.display()),
            ));
        }
    }
    Ok(versions)
}

fn validate_wasm_tool_version_map(
    versions: &BTreeMap<String, String>,
) -> Result<(), (String, String)> {
    for name in ["clang", "llc"] {
        let version = &versions[name];
        if tool_major(version) != Some(19) {
            return Err((
                "execution.wasm.toolchain_version_unsupported".into(),
                format!("{name} requires major 19, found {version}"),
            ));
        }
    }
    let linker_version = &versions["wasm_ld"];
    if !matches!(tool_major(linker_version), Some(19..=21)) {
        return Err((
            "execution.wasm.toolchain_version_unsupported".into(),
            format!("wasm_ld requires supported major 19 through 21, found {linker_version}"),
        ));
    }
    Ok(())
}

pub(crate) fn write_wasm_artifact_manifest(
    directory: &Path,
    manifest: &WasmArtifactManifest,
) -> Result<(), String> {
    manifest.validate().map_err(str::to_owned)?;
    fs::write(
        directory.join("manifest.json"),
        serde_json::to_vec_pretty(manifest).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())
}

fn outcome(
    options: &CompileRunOptions,
    termination: ExecutionTerminationKind,
    exit_status: Option<i32>,
    diagnostics: Vec<ExecutionDiagnostic>,
    audit: Vec<serde_json::Value>,
    timings: Vec<ExecutionStageTiming>,
    artifact_directory: Option<String>,
) -> ExecutionOutcome {
    ExecutionOutcome {
        compatibility: ExecutionCompatibility::current(&options.compiler_version),
        engine: ExecutionEngineId::Aot,
        profile: options.profile,
        target: options.target.clone(),
        termination,
        exit_status,
        signal: None,
        stdout: String::new(),
        stderr: String::new(),
        diagnostics,
        audit,
        timings,
        artifact_directory,
        cache_key: None,
        cache_status: ExecutionCacheStatus::Disabled,
    }
}

fn rejected(
    options: &CompileRunOptions,
    code: &str,
    stage: &str,
    message: String,
) -> ExecutionOutcome {
    outcome(
        options,
        ExecutionTerminationKind::Rejected,
        None,
        vec![ExecutionDiagnostic {
            code: code.into(),
            message,
            stage: Some(stage.into()),
            details: Default::default(),
        }],
        Vec::new(),
        Vec::new(),
        None,
    )
}

pub(super) fn wasm_execution_diagnostic_code(error: &wasmtime::Error) -> &'static str {
    let message = error.to_string();
    match error.downcast_ref::<Trap>() {
        Some(Trap::OutOfFuel | Trap::StackOverflow | Trap::Interrupt) => {
            "execution.wasm.resource_limit"
        }
        _ if message.contains("memory")
            && (message.contains("limit") || message.contains("minimum size")) =>
        {
            "execution.wasm.resource_limit"
        }
        _ if message.contains("reml_int_add_checked")
            || message.contains("reml_int_sub_checked")
            || message.contains("reml_int_mul_checked")
            || message.contains("reml_int_div_checked")
            || message.contains("reml_int_rem_checked")
            || message.contains("reml_fixed_int_checked") =>
        {
            "execution.program.panic"
        }
        _ => "execution.wasm.trap",
    }
}

#[derive(
    Clone, Copy, PartialEq, Eq, wasmtime::component::ComponentType, wasmtime::component::Lift,
)]
#[component(enum)]
#[repr(u8)]
pub(super) enum WasmFailureOrigin {
    #[component(name = "body")]
    Body,
    #[component(name = "cleanup")]
    Cleanup,
}

#[derive(
    Clone, Copy, PartialEq, Eq, wasmtime::component::ComponentType, wasmtime::component::Lift,
)]
#[component(enum)]
#[repr(u8)]
pub(super) enum WasmFailureKind {
    #[component(name = "panic")]
    Panic,
    #[component(name = "returned-error")]
    ReturnedError,
    #[component(name = "capability-denied")]
    CapabilityDenied,
}

#[derive(wasmtime::component::ComponentType, wasmtime::component::Lift)]
#[component(record)]
pub(super) struct WasmFailure {
    kind: WasmFailureKind,
    message: String,
    truncated: bool,
}

impl WasmFailure {
    fn capability_diagnostic(&self) -> Option<ExecutionDiagnostic> {
        if self.kind != WasmFailureKind::CapabilityDenied {
            return None;
        }
        let (id, stages) = self.message.split_once('@')?;
        let (required, actual) = stages.split_once('@').unwrap_or((stages, ""));
        let required = CapabilityStage::parse(required)?;
        let actual = if actual.is_empty() {
            None
        } else {
            Some(CapabilityStage::parse(actual)?)
        };
        if (!self.truncated && !is_canonical_capability_id(id))
            || actual.is_some_and(|stage| stage >= required)
        {
            return None;
        }
        let (code, reason, description) = if actual.is_some() {
            (
                "execution.capability.stage_insufficient",
                "stage_mismatch",
                "実行時権限のStageが不足しています",
            )
        } else {
            (
                "execution.capability.denied",
                "grant_missing",
                "必要な実行時権限が付与されていません",
            )
        };
        let mut details = BTreeMap::from([
            ("required_capability".into(), json!(id)),
            ("required_stage".into(), json!(required.as_str())),
            ("reason".into(), json!(reason)),
        ]);
        if let Some(actual) = actual {
            details.insert("actual_stage".into(), json!(actual.as_str()));
        }
        Some(ExecutionDiagnostic {
            code: code.into(),
            message: description.into(),
            stage: Some("execute".into()),
            details,
        })
    }

    fn diagnostic_message(&self) -> String {
        match self.kind {
            WasmFailureKind::Panic | WasmFailureKind::CapabilityDenied => self.message.clone(),
            WasmFailureKind::ReturnedError => {
                let suffix = if self.truncated { "…" } else { "" };
                format!("Err({}{suffix})", self.message)
            }
        }
    }
}

#[derive(wasmtime::component::ComponentType, wasmtime::component::Lift)]
#[component(record)]
pub(super) struct WasmRunFailure {
    origin: WasmFailureOrigin,
    primary: WasmFailure,
    #[component(name = "cleanup-failures")]
    cleanup_failures: Vec<WasmFailure>,
    #[component(name = "cleanup-failures-truncated")]
    cleanup_failures_truncated: bool,
}

impl WasmRunFailure {
    pub(super) fn diagnostic(&self) -> ExecutionDiagnostic {
        const CODE: &str = "execution.program.panic";
        let mut details = BTreeMap::new();
        if self.primary.kind == WasmFailureKind::ReturnedError {
            details.insert("failure_origin".into(), json!("body"));
            details.insert("body_error".into(), json!(self.primary.message));
            if self.primary.truncated {
                details.insert("body_error_truncated".into(), json!(true));
            }
        } else {
            if self.origin == WasmFailureOrigin::Cleanup {
                details.insert("failure_origin".into(), json!("cleanup"));
            }
            if self.primary.truncated {
                details.insert("message_truncated".into(), json!(true));
            }
        }
        if !self.cleanup_failures.is_empty() {
            let cleanup: Vec<_> = self
                .cleanup_failures
                .iter()
                .map(|entry| {
                    let mut failure = if let Some(capability) = entry.capability_diagnostic() {
                        let mut failure =
                            json!({"code": capability.code, "message": capability.message});
                        if let Some(details) = failure.as_object_mut() {
                            details.extend(capability.details);
                        }
                        failure
                    } else {
                        json!({"code": CODE, "message": entry.diagnostic_message()})
                    };
                    if entry.truncated {
                        failure["message_truncated"] = json!(true);
                    }
                    failure
                })
                .collect();
            details.insert("cleanup_failures".into(), json!(cleanup));
        }
        if self.cleanup_failures_truncated {
            details.insert("cleanup_failures_truncated".into(), json!(true));
        }
        if let Some(mut capability) = self.primary.capability_diagnostic() {
            capability.details.extend(details);
            return capability;
        }
        ExecutionDiagnostic {
            code: CODE.into(),
            message: self.primary.diagnostic_message(),
            stage: Some("execute".into()),
            details,
        }
    }
}

fn read_wasm_failure(entries: &mut &[u8]) -> Option<(u8, WasmFailure)> {
    let [kind, low, high] = *entries.first_chunk::<3>()?;
    let size = usize::from(u16::from_le_bytes([low, high]));
    let (data, rest) = entries[3..].split_at_checked(size)?;
    *entries = rest;
    let truncated = kind & 128 != 0;
    let tag = kind & 127;
    let kind = match tag {
        0 => WasmFailureKind::Panic,
        1 | 2 => WasmFailureKind::ReturnedError,
        3 => WasmFailureKind::CapabilityDenied,
        _ => return None,
    };
    let failure = WasmFailure {
        kind,
        message: String::from_utf8_lossy(data).into_owned(),
        truncated,
    };
    if kind == WasmFailureKind::CapabilityDenied {
        failure.capability_diagnostic()?;
    }
    Some((tag, failure))
}

pub(super) fn wasm_panic_diagnostic(frame: &[u8]) -> Option<ExecutionDiagnostic> {
    let (&flags, mut entries) = frame.split_first()?;
    if flags & !3 != 0 || frame.len() > WASM_PANIC_REPORT_LIMIT {
        return None;
    }
    let (primary_tag, primary) = read_wasm_failure(&mut entries)?;
    let origin = match (primary_tag, flags & 1 != 0) {
        (0 | 3, false) | (1, true) => WasmFailureOrigin::Body,
        (0 | 3, true) => WasmFailureOrigin::Cleanup,
        _ => return None,
    };
    let mut cleanup_failures = Vec::new();
    while !entries.is_empty() {
        let (tag, entry) = read_wasm_failure(&mut entries)?;
        if tag == 1 {
            return None;
        }
        cleanup_failures.push(entry);
    }
    Some(
        WasmRunFailure {
            origin,
            primary,
            cleanup_failures,
            cleanup_failures_truncated: flags & 2 != 0,
        }
        .diagnostic(),
    )
}

pub(super) fn wasi_panic_diagnostic(stderr: &mut String) -> Option<ExecutionDiagnostic> {
    let report = stderr.strip_suffix('\n').unwrap_or(stderr);
    let start = report.rfind('\n').map_or(0, |index| index + 1);
    let encoded = report[start..].strip_prefix(WASI_PANIC_PREFIX)?;
    if encoded.len() > WASM_PANIC_REPORT_LIMIT * 2
        || encoded.len() % 2 != 0
        || !encoded.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return None;
    }
    let frame = (0..encoded.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&encoded[index..index + 2], 16))
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let diagnostic = wasm_panic_diagnostic(&frame)?;
    stderr.truncate(start.saturating_sub(1));
    Some(diagnostic)
}

fn wasm_checked_cast_failure(error: &wasmtime::Error) -> Option<&'static str> {
    if !matches!(
        error.downcast_ref::<Trap>(),
        Some(Trap::UnreachableCodeReached)
    ) {
        return None;
    }
    let frame = error.downcast_ref::<WasmBacktrace>()?.frames().first()?;
    match frame.func_name()? {
        "reml_cast_int_checked" => Some("E7101: integer cast out of range"),
        "reml_cast_float_to_int_checked" => Some("E7102: float to int cast out of range"),
        _ => None,
    }
}

fn run_stage(
    stage: &str,
    command: &mut Command,
    timings: &mut Vec<ExecutionStageTiming>,
    audit: &mut Vec<serde_json::Value>,
    frontend_mir: Option<&Path>,
) -> Result<Vec<ExecutionDiagnostic>, Vec<ExecutionDiagnostic>> {
    let started = Instant::now();
    let output = command.output().map_err(|error| {
        vec![ExecutionDiagnostic {
            code: format!("execution.wasm.{stage}_unavailable"),
            message: error.to_string(),
            stage: Some(stage.into()),
            details: Default::default(),
        }]
    })?;
    if stage == "frontend" {
        audit.extend(crate::frontend_config_audit(&output.stdout));
    }
    timings.push(ExecutionStageTiming {
        stage: stage.into(),
        elapsed_ns: u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX),
    });
    let frontend_warnings = if output.status.success() {
        Vec::new()
    } else if frontend_mir
        .is_some_and(|path| crate::frontend_emitted_mir_with_warnings(output.status, path))
    {
        crate::frontend_warning_diagnostics(&output.stdout)
    } else {
        if stage == "frontend" {
            let diagnostics = crate::sanitized_frontend_diagnostics(
                &output.stdout,
                "execution.wasm.frontend_failed",
                "frontend rejected source before Wasm compilation",
            );
            if diagnostics.iter().any(|diagnostic| {
                diagnostic
                    .stage
                    .as_deref()
                    .is_some_and(|phase| phase.starts_with("manifest_"))
                    || matches!(
                        diagnostic.code.as_str(),
                        "target.wasm.asm_unsupported" | "target.wasm.llvm_ir_unsupported"
                    )
            }) {
                return Err(diagnostics);
            }
            return Err(vec![ExecutionDiagnostic {
                code: "execution.wasm.frontend_failed".into(),
                message: diagnostics
                    .into_iter()
                    .next()
                    .expect("sanitized frontend diagnostics are non-empty")
                    .message,
                stage: Some(stage.into()),
                details: Default::default(),
            }]);
        }
        let message = String::from_utf8_lossy(&output.stderr).into_owned();
        let code = if stage == "backend" {
            if let Some((code, _)) = crate::stdlib_backend_rejection(&message) {
                code.into()
            } else if message.contains("target.wasm.runtime_symbol_unavailable") {
                "target.wasm.runtime_symbol_unavailable".into()
            } else {
                "execution.wasm.backend_failed".into()
            }
        } else {
            format!("execution.wasm.{stage}_failed")
        };
        return Err(vec![ExecutionDiagnostic {
            code,
            message,
            stage: Some(stage.into()),
            details: Default::default(),
        }]);
    };
    audit.push(json!({"event":"execution.stage_completed","stage":stage}));
    Ok(frontend_warnings)
}

fn guest_function_definitions(bytes: &[u8]) -> Result<BTreeSet<&str>, String> {
    for payload in Parser::new(0).parse_all(bytes) {
        let Payload::CustomSection(section) = payload.map_err(|error| error.to_string())? else {
            continue;
        };
        if let KnownCustom::Linking(linking) = section.as_known() {
            for subsection in linking {
                let Linking::SymbolTable(symbols) =
                    subsection.map_err(|error| error.to_string())?
                else {
                    continue;
                };
                let mut defined = BTreeSet::new();
                for symbol in symbols {
                    if let SymbolInfo::Func {
                        flags,
                        name: Some(name),
                        ..
                    } = symbol.map_err(|error| error.to_string())?
                    {
                        if !flags.intersects(SymbolFlags::UNDEFINED | SymbolFlags::BINDING_LOCAL) {
                            defined.insert(name);
                        }
                    }
                }
                return Ok(defined);
            }
        }
    }
    Err("Wasmゲストのオブジェクトにリンク用シンボル表がありません。".into())
}

fn wasi_dependency_defines_transform(bytes: &[u8]) -> Result<bool, String> {
    let has_transform = |object| -> Result<bool, String> {
        Ok(guest_function_definitions(object)?.contains("transform_byte"))
    };
    if bytes.starts_with(b"\0asm") {
        return has_transform(bytes);
    }
    let archive =
        object::read::archive::ArchiveFile::parse(bytes).map_err(|error| error.to_string())?;
    if archive.is_thin() {
        return Err("thin archives cannot be used as WASI command dependencies".into());
    }
    let mut found = false;
    for member in archive.members() {
        let member = member.map_err(|error| error.to_string())?;
        let object = member.data(bytes).map_err(|error| error.to_string())?;
        found |= has_transform(object)?;
    }
    Ok(found)
}

fn missing_core_runtime_symbols<'a>(
    program: &'a [u8],
    runtime: &[u8],
    has_observe_provider: bool,
) -> Result<BTreeSet<&'a str>, String> {
    let defined = guest_function_definitions(runtime)?;
    let mut missing = BTreeSet::new();
    for payload in Parser::new(0).parse_all(program) {
        let Payload::ImportSection(section) = payload.map_err(|error| error.to_string())? else {
            continue;
        };
        for import in section.into_imports() {
            let import = import.map_err(|error| error.to_string())?;
            let name = import.name;
            if !matches!(import.ty, TypeRef::Func(_) | TypeRef::FuncExact(_))
                || defined.contains(name)
                || (has_observe_provider
                    && (WASM_OBSERVE_RUNTIME_SYMBOLS.contains(&name)
                        || WASM_OBSERVE_VALUE_RUNTIME_SYMBOLS.contains(&name)))
            {
                continue;
            }
            if runtime_symbol_target_class(name) == Some(RuntimeSymbolTargetClass::PortableCore) {
                missing.insert(name);
            }
        }
    }
    Ok(missing)
}

fn verify_core_runtime_symbols(
    program: &Path,
    runtime: &Path,
    has_observe_provider: bool,
) -> Result<(), ExecutionDiagnostic> {
    let stage = Some("guest_runtime".into());
    let read = |path: &Path| fs::read(path).map_err(|error| error.to_string());
    let check = || -> Result<Vec<String>, String> {
        let program = read(program)?;
        let runtime = read(runtime)?;
        Ok(
            missing_core_runtime_symbols(&program, &runtime, has_observe_provider)?
                .into_iter()
                .map(str::to_owned)
                .collect(),
        )
    };
    let missing = check().map_err(|message| ExecutionDiagnostic {
        code: "execution.wasm.artifact_unavailable".into(),
        message,
        stage: stage.clone(),
        details: Default::default(),
    })?;
    if missing.is_empty() {
        return Ok(());
    }
    Err(ExecutionDiagnostic {
        code: "target.wasm.runtime_symbol_unavailable".into(),
        message: format!(
            "Wasm Coreのゲストランタイムが提供しない関数です。{}",
            missing.join(", ")
        ),
        stage,
        details: BTreeMap::from([("symbols".into(), json!(missing))]),
    })
}

#[derive(Debug, Eq, PartialEq)]
struct CoreModuleSurface {
    imports: BTreeSet<String>,
    exports: BTreeSet<String>,
    memories: u32,
    tables: u32,
}

fn validate_surface(
    bytes: &[u8],
    public_exports: &BTreeSet<String>,
) -> Result<CoreModuleSurface, String> {
    let features = WasmFeatures::MVP
        .union(WasmFeatures::MUTABLE_GLOBAL)
        .union(WasmFeatures::SIGN_EXTENSION)
        .union(WasmFeatures::REFERENCE_TYPES)
        .union(WasmFeatures::BULK_MEMORY);
    Validator::new_with_features(features)
        .validate_all(bytes)
        .map_err(|error| error.to_string())?;
    let mut surface = CoreModuleSurface {
        imports: BTreeSet::new(),
        exports: BTreeSet::new(),
        memories: 0,
        tables: 0,
    };
    for payload in Parser::new(0).parse_all(bytes) {
        match payload.map_err(|error| error.to_string())? {
            Payload::ImportSection(section) => {
                for import in section.into_imports() {
                    let import = import.map_err(|error| error.to_string())?;
                    surface
                        .imports
                        .insert(format!("{}::{}", import.module, import.name));
                }
            }
            Payload::ExportSection(section) => {
                for export in section {
                    surface
                        .exports
                        .insert(export.map_err(|error| error.to_string())?.name.into());
                }
            }
            Payload::MemorySection(section) => surface.memories += section.count(),
            Payload::TableSection(section) => surface.tables += section.count(),
            _ => {}
        }
    }
    if !surface.imports.is_empty() {
        return Err(format!(
            "Core reactor has undeclared imports: {:?}",
            surface.imports
        ));
    }
    if !surface.exports.contains("reml_core_entry_v1") {
        return Err("Core reactor is missing reml_core_entry_v1".into());
    }
    let mut allowed_exports = BTreeSet::from([
        "memory".to_string(),
        "reml_core_entry_v1".to_string(),
        WASM_PANIC_REPORT.to_string(),
    ]);
    allowed_exports.extend(public_exports.iter().cloned());
    let undeclared = surface
        .exports
        .difference(&allowed_exports)
        .cloned()
        .collect::<Vec<_>>();
    if !undeclared.is_empty() {
        return Err(format!(
            "Core reactor has undeclared exports: {undeclared:?}"
        ));
    }
    Ok(surface)
}

fn validate_wasi_command_surface(bytes: &[u8]) -> Result<CoreModuleSurface, String> {
    let features = WasmFeatures::MVP
        .union(WasmFeatures::MUTABLE_GLOBAL)
        .union(WasmFeatures::SIGN_EXTENSION)
        .union(WasmFeatures::REFERENCE_TYPES)
        .union(WasmFeatures::BULK_MEMORY);
    Validator::new_with_features(features)
        .validate_all(bytes)
        .map_err(|error| error.to_string())?;
    let mut surface = CoreModuleSurface {
        imports: BTreeSet::new(),
        exports: BTreeSet::new(),
        memories: 0,
        tables: 0,
    };
    for payload in Parser::new(0).parse_all(bytes) {
        match payload.map_err(|error| error.to_string())? {
            Payload::ImportSection(section) => {
                for import in section.into_imports() {
                    let import = import.map_err(|error| error.to_string())?;
                    surface
                        .imports
                        .insert(format!("{}::{}", import.module, import.name));
                }
            }
            Payload::ExportSection(section) => {
                for export in section {
                    surface
                        .exports
                        .insert(export.map_err(|error| error.to_string())?.name.into());
                }
            }
            Payload::MemorySection(section) => surface.memories += section.count(),
            Payload::TableSection(section) => surface.tables += section.count(),
            _ => {}
        }
    }
    let allowed_imports = BTreeSet::from([
        "wasi_snapshot_preview1::args_get".to_string(),
        "wasi_snapshot_preview1::args_sizes_get".to_string(),
        "wasi_snapshot_preview1::clock_time_get".to_string(),
        "wasi_snapshot_preview1::environ_get".to_string(),
        "wasi_snapshot_preview1::environ_sizes_get".to_string(),
        "wasi_snapshot_preview1::fd_close".to_string(),
        "wasi_snapshot_preview1::fd_read".to_string(),
        "wasi_snapshot_preview1::fd_write".to_string(),
        "wasi_snapshot_preview1::path_open".to_string(),
        "wasi_snapshot_preview1::random_get".to_string(),
        "cm32p2|wasi:cli/exit@0.2::exit-with-code".to_string(),
        "cm32p2|wasi:cli/stdin@0.2::get-stdin".to_string(),
        "cm32p2|wasi:cli/stdout@0.2::get-stdout".to_string(),
        "cm32p2|wasi:cli/stderr@0.2::get-stderr".to_string(),
        "cm32p2|wasi:io/streams@0.2::[method]output-stream.blocking-write-and-flush".to_string(),
        "cm32p2|wasi:io/streams@0.2::output-stream_drop".to_string(),
        "cm32p2|wasi:io/streams@0.2::input-stream_drop".to_string(),
        "cm32p2|wasi:io/streams@0.2::[method]input-stream.blocking-read".to_string(),
        "cm32p2|wasi:io/error@0.2::error_drop".to_string(),
    ]);
    let undeclared_imports = surface
        .imports
        .difference(&allowed_imports)
        .cloned()
        .collect::<Vec<_>>();
    if !undeclared_imports.is_empty() {
        return Err(format!(
            "WASI command adapter input has undeclared imports: {undeclared_imports:?}"
        ));
    }
    let allowed_exports = BTreeSet::from([
        "cm32p2|wasi:cli/run@0.2|run".to_string(),
        "cm32p2_memory".to_string(),
        "cm32p2_realloc".to_string(),
    ]);
    let undeclared_exports = surface
        .exports
        .difference(&allowed_exports)
        .cloned()
        .collect::<Vec<_>>();
    if !undeclared_exports.is_empty() || !allowed_exports.is_subset(&surface.exports) {
        return Err(format!(
            "WASI command adapter input has invalid exports: {:?}",
            surface.exports
        ));
    }
    Ok(surface)
}

const CORE_WASM_TRIPLE: &str = "wasm32-unknown-unknown";
const WASI_P2_TRIPLE: &str = "wasm32-unknown-wasip2";

pub fn compile_core_wasm_module(
    options: &CompileRunOptions,
    toolchain: &CoreWasmToolchain,
) -> ExecutionOutcome {
    compile_core_wasm_impl(options, toolchain, false, true, false, CORE_WASM_TRIPLE)
}

/// Builds a private reactor without imports or execution.
/// Used for artifacts such as browser deployment packages that need no component adapter.
pub fn compile_core_reactor_module(
    options: &CompileRunOptions,
    toolchain: &CoreWasmToolchain,
) -> ExecutionOutcome {
    compile_core_wasm_impl(options, toolchain, false, false, false, CORE_WASM_TRIPLE)
}

pub(crate) fn compile_library_component_core_module(
    options: &CompileRunOptions,
    toolchain: &CoreWasmToolchain,
) -> ExecutionOutcome {
    compile_core_wasm_impl(options, toolchain, false, true, false, WASI_P2_TRIPLE)
}

/// Links the Reml object and WASI command shim into one internal Core module.
///
/// The generated Preview 1 imports are internal. A later stage must replace them
/// using the pinned Preview 1 to WASI 0.2 component adapter.
pub(crate) fn compile_wasi_command_core_module(
    options: &CompileRunOptions,
    toolchain: &CoreWasmToolchain,
) -> ExecutionOutcome {
    compile_core_wasm_impl(options, toolchain, false, false, true, WASI_P2_TRIPLE)
}

pub fn compile_and_run_core_wasm(
    options: &CompileRunOptions,
    toolchain: &CoreWasmToolchain,
) -> ExecutionOutcome {
    compile_core_wasm_impl(options, toolchain, true, false, false, CORE_WASM_TRIPLE)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PortableObserve {
    Event,
    Builders,
}

fn portable_observe(llvm: &str) -> Option<PortableObserve> {
    let mut observe = None;
    for name in llvm.lines().filter_map(|line| {
        let declaration = line.trim_start().strip_prefix("declare ")?;
        let (_, callee) = declaration.split_once('@')?;
        let (name, _) = callee.split_once('(')?;
        Some(name)
    }) {
        if WASM_OBSERVE_VALUE_RUNTIME_SYMBOLS.contains(&name) {
            return Some(PortableObserve::Builders);
        }
        if WASM_OBSERVE_RUNTIME_SYMBOLS.contains(&name) {
            observe = Some(PortableObserve::Event);
        }
    }
    observe
}

fn read_wasm_launch_requirements(path: &Path) -> Result<Vec<WasmLaunchRequirement>, String> {
    #[derive(serde::Deserialize)]
    struct ModuleRequirements {
        functions: Vec<FunctionRequirements>,
    }
    #[derive(serde::Deserialize)]
    struct FunctionRequirements {
        name: String,
        #[serde(default)]
        capability_requirements: Vec<MirCapabilityRequirement>,
    }
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    let module: ModuleRequirements =
        serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    let mut requirements = Vec::new();
    for function in module.functions {
        for requirement in function.capability_requirements {
            let id = requirement.id.ok_or("Wasmの権限要求にIDがありません")?;
            let stage = CapabilityStage::parse(&requirement.stage)
                .ok_or("Wasmの権限要求のStageが不正です")?;
            requirements.push(WasmLaunchRequirement {
                function: function.name.clone(),
                id,
                stage: stage.as_str().into(),
            });
        }
    }
    requirements.sort();
    Ok(requirements)
}

fn compile_portable_observe(
    observe: PortableObserve,
    rustc: &Path,
    source: &Path,
    archive: &Path,
    workspace: &Path,
    timings: &mut Vec<ExecutionStageTiming>,
    audit: &mut Vec<serde_json::Value>,
) -> Result<(), Vec<ExecutionDiagnostic>> {
    if observe == PortableObserve::Builders {
        let artifact_error = |error: std::io::Error| {
            vec![ExecutionDiagnostic {
                code: "execution.wasm.artifact_unavailable".into(),
                stage: Some("guest_observe".into()),
                message: error.to_string(),
                details: Default::default(),
            }]
        };
        let target = tempfile::Builder::new()
            .prefix("observe-build-")
            .tempdir_in(workspace)
            .map_err(artifact_error)?;
        let mut compile = Command::new("cargo");
        compile
            .args([
                "build",
                "--locked",
                "--offline",
                "--release",
                "--target",
                "wasm32-unknown-unknown",
            ])
            .arg("--manifest-path")
            .arg(source.with_file_name("observe").join("Cargo.toml"))
            .arg("--target-dir")
            .arg(target.path())
            .env("CARGO_BUILD_BUILD_DIR", target.path())
            .env("RUSTC", rustc)
            .env_remove("RUSTFLAGS")
            .env_remove("CARGO_ENCODED_RUSTFLAGS");
        run_stage("guest_observe", &mut compile, timings, audit, None)?;
        fs::copy(
            target
                .path()
                .join("wasm32-unknown-unknown/release/libreml_wasm_observe.a"),
            archive,
        )
        .map_err(artifact_error)?;
    } else {
        let mut compile = Command::new(rustc);
        compile
            .args([
                "--edition",
                "2021",
                "--target",
                "wasm32-unknown-unknown",
                "--crate-type",
                "staticlib",
                "-C",
                "panic=abort",
                "-C",
                "opt-level=z",
                "-C",
                "lto=fat",
                "-C",
                "codegen-units=1",
                "-C",
                "strip=debuginfo",
            ])
            .arg(source)
            .arg("-o")
            .arg(archive);
        run_stage("guest_observe", &mut compile, timings, audit, None)?;
    }
    Ok(())
}

fn compile_core_wasm_impl(
    options: &CompileRunOptions,
    toolchain: &CoreWasmToolchain,
    execute: bool,
    export_public_functions: bool,
    wasi_command: bool,
    source_target_triple: &str,
) -> ExecutionOutcome {
    let contract = ExecutionTargetContract::wasm32_core(if execute {
        ExecutionHostProfile::Wasmtime
    } else {
        ExecutionHostProfile::None
    });
    if options.target != contract.canonical_target {
        return rejected(
            options,
            "execution.target.mismatch",
            "policy",
            "Core Wasm lane requires wasm32-unknown-unknown".into(),
        );
    }
    if let Err(code) = contract.validate() {
        return rejected(
            options,
            code,
            "policy",
            "invalid Core Wasm target contract".into(),
        );
    }
    if !options.source.is_file() {
        return rejected(
            options,
            "execution.aot.source_unavailable",
            "frontend",
            format!("source does not exist: {}", options.source.display()),
        );
    }
    let toolchain_versions = match validate_wasm_toolchain_versions(toolchain) {
        Ok(versions) => versions,
        Err((code, message)) => return rejected(options, &code, "toolchain_preflight", message),
    };
    let retained = options.keep_artifacts.as_ref();
    let temporary;
    let workspace = if let Some(path) = retained {
        if let Err(error) = fs::create_dir_all(path) {
            return rejected(
                options,
                "execution.aot.artifact_directory_invalid",
                "prepare",
                error.to_string(),
            );
        }
        path.as_path()
    } else {
        temporary = match tempfile::Builder::new().prefix("reml-wasm-").tempdir() {
            Ok(value) => value,
            Err(error) => {
                return rejected(
                    options,
                    "execution.aot.artifact_directory_invalid",
                    "prepare",
                    error.to_string(),
                )
            }
        };
        temporary.path()
    };
    let mir = workspace.join("module.mir.json");
    let llvm = workspace.join("module.ll");
    let object = workspace.join("module.o");
    let runtime_object = workspace.join("portable_core.o");
    let observe_archive = workspace.join("portable_observe.a");
    let component_adapter_object = workspace.join("component_adapter.o");
    let wasi_command_adapter_object = workspace.join("wasi_command_adapter.o");
    let module_path = workspace.join("module.wasm");
    let mut audit = vec![
        json!({
            "event":"execution.started",
            "engine":"aot",
            "target_contract": contract,
        }),
        super::toolchain_audit(toolchain_versions.clone()),
    ];
    let mut timings = Vec::new();
    let (backend_target, target_triple) = if wasi_command {
        ("wasm32-wasip2", WASI_P2_TRIPLE)
    } else {
        (CORE_WASM_TRIPLE, CORE_WASM_TRIPLE)
    };
    let mut frontend = Command::new(&toolchain.frontend);
    frontend
        .env("REML_TARGET_TRIPLE", source_target_triple)
        .args(["--output", "json"])
        .args(super::frontend_capability_args(&options.capabilities));
    if options.production_lints {
        frontend.args(["--build-profile", "release"]);
    }
    if let Some(label) = options.source_label.as_deref() {
        frontend.args(["--source-label", label]);
    }
    frontend
        .arg("--emit-mir")
        .arg(&mir)
        .args(frontend_artifact_args(options))
        .arg(&options.source);
    let mut backend = Command::new(&toolchain.backend);
    backend
        .arg("--mir")
        .arg(&mir)
        .arg("--emit-llvm")
        .arg(&llvm)
        .args(["--target", backend_target, "--opt-level"])
        .arg(&options.optimization);
    let mut llc = Command::new(&toolchain.llc);
    llc.arg(format!("-mtriple={target_triple}"))
        .arg("-filetype=obj")
        .arg(&llvm)
        .arg("-o")
        .arg(&object);
    let mut link = Command::new(&toolchain.wasm_ld);
    link.arg("--no-entry");
    if wasi_command {
        link.arg("--export-memory=cm32p2_memory");
    } else {
        link.arg("--export=reml_core_entry_v1");
    }
    link.arg(&object).arg(&runtime_object);
    let mut dependency_transform = false;
    if wasi_command {
        link.arg(&wasi_command_adapter_object);
        for (index, dependency) in options.dependencies.iter().enumerate() {
            let verified = (|| {
                let bytes = fs::read(dependency).map_err(|error| error.to_string())?;
                let has_transform = wasi_dependency_defines_transform(&bytes)?;
                let sha256 = sha256_bytes(&bytes);
                let extension = if bytes.starts_with(b"\0asm") {
                    "o"
                } else {
                    "a"
                };
                let path = workspace.join(format!("dependency-{index}.{extension}"));
                fs::write(&path, bytes).map_err(|error| error.to_string())?;
                let path = fs::canonicalize(path).map_err(|error| error.to_string())?;
                Ok::<_, String>((path, has_transform, sha256))
            })();
            let (dependency, has_transform, sha256) = match verified {
                Ok(value) => value,
                Err(message) => {
                    return rejected(
                        options,
                        "execution.wasi.dependency_invalid",
                        "link",
                        format!("{}: {message}", dependency.display()),
                    )
                }
            };
            dependency_transform |= has_transform;
            audit.push(json!({"event": "execution.wasi.dependency", "sha256": sha256}));
            link.arg(dependency);
        }
    }
    link.arg("-o").arg(&module_path);
    let mut runtime = Command::new(&toolchain.clang);
    runtime
        .args([
            "--target=wasm32-unknown-unknown",
            "-Oz",
            "-ffreestanding",
            "-fno-builtin",
            "-nostdlib",
            "-c",
        ])
        .arg(&toolchain.portable_runtime_source)
        .arg("-o")
        .arg(&runtime_object);
    let mut component_adapter = Command::new(&toolchain.clang);
    component_adapter
        .args([
            "--target=wasm32-unknown-unknown",
            "-Oz",
            "-ffreestanding",
            "-fno-builtin",
            "-nostdlib",
            "-c",
        ])
        .arg(&toolchain.component_adapter_source)
        .arg("-o")
        .arg(&component_adapter_object);
    let mut wasi_command_adapter = Command::new(&toolchain.clang);
    wasi_command_adapter
        .args([
            "--target=wasm32-unknown-unknown",
            "-Oz",
            "-ffreestanding",
            "-fno-builtin",
            "-nostdlib",
            "-c",
        ])
        .arg(&toolchain.wasi_command_adapter_source)
        .arg("-o")
        .arg(&wasi_command_adapter_object);
    let mut frontend_warnings = match run_stage(
        "frontend",
        &mut frontend,
        &mut timings,
        &mut audit,
        Some(&mir),
    ) {
        Ok(warnings) => warnings,
        Err(diagnostics) => {
            return outcome(
                options,
                ExecutionTerminationKind::Rejected,
                None,
                diagnostics,
                audit,
                timings,
                retained.map(|path| path.to_string_lossy().into_owned()),
            )
        }
    };
    let profile_diagnostics =
        super::native_fixture_profiles::wasm_diagnostics(&mir, &options.target);
    if !profile_diagnostics.is_empty() {
        return outcome(
            options,
            ExecutionTerminationKind::Rejected,
            None,
            profile_diagnostics,
            audit,
            timings,
            retained.map(|path| path.to_string_lossy().into_owned()),
        );
    }
    let engine = if wasi_command { "wasi" } else { "wasm" };
    if let Some(diagnostic) =
        reml_driver::preflight::unsupported_mir_engine_diagnostic(&mir, engine)
            .or_else(|| crate::native_links::unsupported_engine(&mir, engine))
    {
        return outcome(
            options,
            ExecutionTerminationKind::Rejected,
            None,
            vec![diagnostic],
            audit,
            timings,
            retained.map(|path| path.to_string_lossy().into_owned()),
        );
    }
    let launch_requirements = match read_wasm_launch_requirements(&mir) {
        Ok(requirements) => requirements,
        Err(message) => {
            return rejected(
                options,
                "execution.wasm.capability_requirements_invalid",
                "validate",
                message,
            );
        }
    };
    let launch_capabilities = !launch_requirements.is_empty();
    if launch_capabilities {
        if export_public_functions {
            component_adapter.arg("-DREML_WASM_LAUNCH_CAPABILITIES=1");
        } else if wasi_command {
            wasi_command_adapter.arg("-DREML_WASM_LAUNCH_CAPABILITIES=1");
        } else {
            link.arg(format!("--export={WASM_PREPARE_LAUNCH_GRANTS}"));
        }
    }
    let mut public_exports = BTreeSet::new();
    if launch_capabilities && !wasi_command && !export_public_functions {
        public_exports.insert(WASM_PREPARE_LAUNCH_GRANTS.into());
    }
    if export_public_functions {
        match public_component_export_names(&mir) {
            Ok(exports) => {
                if !launch_capabilities {
                    for export in exports {
                        link.arg(format!("--export={export}"));
                        public_exports.insert(export);
                    }
                }
            }
            Err(diagnostic) => {
                return outcome(
                    options,
                    ExecutionTerminationKind::Rejected,
                    None,
                    vec![diagnostic],
                    audit,
                    timings,
                    retained.map(|path| path.to_string_lossy().into_owned()),
                )
            }
        }
        link.arg(&component_adapter_object);
        let function_exports: &[&str] = if launch_capabilities {
            [
                "reml_component_prepare_launch_grants",
                "reml_component_guarded_post4",
                "reml_component_guarded_post8",
                "reml_component_guarded_echo_int",
                "reml_component_guarded_echo_string",
                "reml_component_guarded_echo_list",
                "reml_component_guarded_echo_record",
                "reml_component_guarded_echo_variant",
                "reml_component_guarded_echo_option",
                "reml_component_guarded_echo_result",
            ]
            .as_slice()
        } else {
            [
                "reml_component_echo_string",
                "reml_component_echo_list",
                "reml_component_echo_record",
                "reml_component_echo_variant",
                "reml_component_echo_option",
                "reml_component_echo_result",
            ]
            .as_slice()
        };
        for export in [
            "reml_component_realloc",
            "reml_component_initialize",
            "reml_component_run",
            "reml_component_run_post_return",
        ]
        .into_iter()
        .chain(function_exports.iter().copied())
        {
            link.arg(format!("--export={export}"));
            public_exports.insert(export.into());
        }
    }
    for (stage, command) in [
        ("backend", &mut backend),
        ("llvm_object", &mut llc),
        ("guest_runtime", &mut runtime),
    ] {
        if let Err(diagnostics) = run_stage(stage, command, &mut timings, &mut audit, None) {
            return outcome(
                options,
                ExecutionTerminationKind::Rejected,
                None,
                diagnostics,
                audit,
                timings,
                retained.map(|path| path.to_string_lossy().into_owned()),
            );
        }
    }
    let observe = match fs::read_to_string(&llvm) {
        Ok(ir) => {
            if launch_capabilities != ir.contains("@reml_wasm_check_launch_capability_v1(") {
                return rejected(
                    options,
                    "execution.wasm.capability_requirements_invalid",
                    "validate",
                    "Wasmの権限要求と関数入口での照合が一致しません".into(),
                );
            }
            if wasi_command {
                if dependency_transform
                    || ir.lines().any(|line| {
                        line.starts_with("define ") && line.contains("@transform_byte(")
                    })
                {
                    wasi_command_adapter.arg("-DREML_WASI_FILE_TRANSFORM=1");
                }
                if ir.contains("call i32 @reml_wasm_panic_finish_v1()") {
                    wasi_command_adapter.arg("-DREML_WASI_REPORT_PANICS=1");
                }
            }
            if !wasi_command
                && !export_public_functions
                && ir.contains("call i32 @reml_wasm_panic_finish_v1()")
            {
                link.arg(format!("--export={WASM_PANIC_REPORT}"))
                    .arg("--export-memory");
            }
            portable_observe(&ir)
        }
        Err(error) => {
            return rejected(
                options,
                "execution.wasm.artifact_unavailable",
                "guest_runtime",
                error.to_string(),
            );
        }
    };
    if wasi_command {
        if let Err(diagnostics) = run_stage(
            "wasi_command_adapter",
            &mut wasi_command_adapter,
            &mut timings,
            &mut audit,
            None,
        ) {
            return outcome(
                options,
                ExecutionTerminationKind::Rejected,
                None,
                diagnostics,
                audit,
                timings,
                retained.map(|path| path.to_string_lossy().into_owned()),
            );
        }
    }
    let observe_rustc = if let Some(observe) = observe {
        let rustc = std::env::var_os("REML_WASM_RUSTC").unwrap_or_else(|| "rustc".into());
        let rustc = PathBuf::from(rustc);
        let source = toolchain
            .portable_runtime_source
            .with_file_name("portable_observe.rs");
        if let Err(diagnostics) = compile_portable_observe(
            observe,
            &rustc,
            &source,
            &observe_archive,
            workspace,
            &mut timings,
            &mut audit,
        ) {
            return outcome(
                options,
                ExecutionTerminationKind::Rejected,
                None,
                diagnostics,
                audit,
                timings,
                retained.map(|path| path.to_string_lossy().into_owned()),
            );
        }
        link.arg(&observe_archive);
        Some(rustc)
    } else {
        None
    };
    if export_public_functions {
        if let Err(diagnostics) = run_stage(
            "component_adapter",
            &mut component_adapter,
            &mut timings,
            &mut audit,
            None,
        ) {
            return outcome(
                options,
                ExecutionTerminationKind::Rejected,
                None,
                diagnostics,
                audit,
                timings,
                retained.map(|path| path.to_string_lossy().into_owned()),
            );
        }
    }
    if !wasi_command && !export_public_functions {
        let started = Instant::now();
        let verified =
            verify_core_runtime_symbols(&object, &runtime_object, observe_rustc.is_some());
        timings.push(ExecutionStageTiming {
            stage: "guest_runtime_symbols".into(),
            elapsed_ns: u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX),
        });
        if let Err(diagnostic) = verified {
            return outcome(
                options,
                ExecutionTerminationKind::Rejected,
                None,
                vec![diagnostic],
                audit,
                timings,
                retained.map(|path| path.to_string_lossy().into_owned()),
            );
        }
    }
    if let Err(diagnostics) = run_stage("link", &mut link, &mut timings, &mut audit, None) {
        return outcome(
            options,
            ExecutionTerminationKind::Rejected,
            None,
            diagnostics,
            audit,
            timings,
            retained.map(|path| path.to_string_lossy().into_owned()),
        );
    }
    let bytes = match fs::read(&module_path) {
        Ok(value) => value,
        Err(error) => {
            return rejected(
                options,
                "execution.wasm.artifact_unavailable",
                "validate",
                error.to_string(),
            )
        }
    };
    let validation_started = Instant::now();
    let surface = match if wasi_command {
        validate_wasi_command_surface(&bytes)
    } else {
        validate_surface(&bytes, &public_exports)
    } {
        Ok(value) => value,
        Err(error) => {
            return rejected(
                options,
                "execution.wasm.validation_failed",
                "validate",
                error,
            )
        }
    };
    timings.push(ExecutionStageTiming {
        stage: "validate".into(),
        elapsed_ns: u64::try_from(validation_started.elapsed().as_nanos()).unwrap_or(u64::MAX),
    });
    let imports = surface.imports.iter().cloned().collect::<Vec<_>>();
    let exports = surface.exports.iter().cloned().collect::<Vec<_>>();
    audit.push(json!({
        "event":"execution.wasm.surface_validated",
        "imports":imports,
        "exports":exports,
        "memories":surface.memories,
        "tables":surface.tables,
    }));
    if retained.is_some() {
        let manifest_result = (|| -> Result<WasmArtifactManifest, String> {
            let mut digests = BTreeMap::from([
                ("source".into(), sha256_file(&options.source)?),
                ("mir".into(), sha256_file(&mir)?),
                ("llvm_ir".into(), sha256_file(&llvm)?),
                ("object".into(), sha256_file(&object)?),
                ("portable_runtime".into(), sha256_file(&runtime_object)?),
                ("module".into(), sha256_bytes(&bytes)),
            ]);
            if export_public_functions {
                digests.insert(
                    "component_adapter".into(),
                    sha256_file(&component_adapter_object)?,
                );
            }
            if wasi_command {
                digests.insert(
                    "wasi_command_adapter".into(),
                    sha256_file(&wasi_command_adapter_object)?,
                );
            }
            if observe.is_some() {
                digests.insert("portable_observe".into(), sha256_file(&observe_archive)?);
            }
            Ok(WasmArtifactManifest {
                schema: WASM_ARTIFACT_MANIFEST_SCHEMA.into(),
                compiler_version: options.compiler_version.clone(),
                target_contract: contract.clone(),
                artifact_kind: "core_module".into(),
                entry_model: if wasi_command { "command" } else { "reactor" }.into(),
                toolchain: {
                    let mut versions = toolchain_versions.clone();
                    versions.insert("wasmparser".into(), "0.255.0".into());
                    if let Some(rustc) = &observe_rustc {
                        versions.insert("rustc".into(), tool_version(rustc)?);
                    }
                    versions
                },
                digests,
                imports: imports.clone(),
                exports: exports.clone(),
                capabilities: Vec::new(),
                launch_capability_requirements: launch_requirements.clone(),
                validation_passed: true,
                size_bytes: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
                limits: BTreeMap::from([
                    ("fuel".into(), CORE_WASM_FUEL),
                    (
                        "memory_bytes".into(),
                        options.wasm_memory_bytes.unwrap_or(CORE_WASM_MEMORY_BYTES) as u64,
                    ),
                    (
                        "timeout_ms".into(),
                        options.timeout_ms.unwrap_or(CORE_WASM_TIMEOUT_MS),
                    ),
                ]),
            })
        })();
        match manifest_result.and_then(|manifest| {
            write_wasm_artifact_manifest(workspace, &manifest)?;
            Ok(manifest)
        }) {
            Ok(manifest) => audit.push(json!({
                "event": "execution.wasm.artifact_manifest_written",
                "schema": manifest.schema,
                "path": "manifest.json"
            })),
            Err(error) => {
                let code = if error.starts_with("execution.wasm.") {
                    error.clone()
                } else {
                    "execution.wasm.artifact_manifest_failed".into()
                };
                return rejected(options, &code, "publish", error);
            }
        }
    }
    if !execute {
        audit.push(json!({
            "event":"execution.artifact_built",
            "kind": if wasi_command { "wasi-command-adapter-input" } else { "core-module" }
        }));
        return outcome(
            options,
            ExecutionTerminationKind::Exited,
            Some(0),
            frontend_warnings,
            audit,
            timings,
            retained.map(|path| path.to_string_lossy().into_owned()),
        );
    }
    let execution_started = Instant::now();
    let memory_limit = options.wasm_memory_bytes.unwrap_or(CORE_WASM_MEMORY_BYTES);
    audit.push(json!({
        "event": "execution.wasm.store_limits",
        "fuel": CORE_WASM_FUEL,
        "memory_limit_bytes": memory_limit,
        "timeout_ms": options.timeout_ms.unwrap_or(CORE_WASM_TIMEOUT_MS),
    }));
    let execution = (|| -> wasmtime::Result<(i32, Option<ExecutionDiagnostic>)> {
        let mut config = Config::new();
        config.consume_fuel(true);
        config.epoch_interruption(true);
        let engine = Engine::new(&config)?;
        let module = Module::new(&engine, &bytes)?;
        let mut store = Store::new(
            &engine,
            CoreWasmState {
                limits: StoreLimitsBuilder::new().memory_size(memory_limit).build(),
            },
        );
        store.limiter(|state| &mut state.limits);
        store.set_fuel(CORE_WASM_FUEL)?;
        store.set_epoch_deadline(1);
        let instance = Instance::new(&mut store, &module, &[])?;
        if launch_capabilities {
            let grant = native_launch_capabilities(&options.capabilities);
            if !grant.is_empty() {
                let prepare =
                    instance.get_typed_func::<u32, u32>(&mut store, WASM_PREPARE_LAUNCH_GRANTS)?;
                let length = u32::try_from(grant.len())?;
                let offset = prepare.call(&mut store, length)?;
                if offset == 0 {
                    return Err(wasmtime::Error::msg(
                        "Wasm起動時の権限を書き込む領域がありません",
                    ));
                }
                instance
                    .get_memory(&mut store, "memory")
                    .ok_or_else(|| {
                        wasmtime::Error::msg("Wasm起動時の権限に必要なメモリがありません")
                    })?
                    .write(&mut store, offset as usize, grant.as_bytes())?;
            }
        }
        let entry = instance.get_typed_func::<(), i32>(&mut store, "reml_core_entry_v1")?;
        let (cancel_timeout, wait_timeout) = std::sync::mpsc::channel();
        let deadline_engine = engine.clone();
        let timeout =
            std::time::Duration::from_millis(options.timeout_ms.unwrap_or(CORE_WASM_TIMEOUT_MS));
        let deadline = std::thread::spawn(move || {
            if wait_timeout.recv_timeout(timeout).is_err() {
                deadline_engine.increment_epoch();
            }
        });
        let result = entry.call(&mut store, ()).and_then(|exit_status| {
            if exit_status != 1 {
                return Ok((exit_status, None));
            }
            let Ok(report) = instance.get_typed_func::<(), u64>(&mut store, WASM_PANIC_REPORT)
            else {
                return Ok((exit_status, None));
            };
            let location = report.call(&mut store, ())?;
            let size = (location >> 32) as usize;
            let offset = location as u32 as usize;
            if size == 0 {
                return Ok((exit_status, None));
            }
            let diagnostic = instance
                .get_memory(&mut store, "memory")
                .and_then(|memory| memory.data(&store).get(offset..offset.checked_add(size)?))
                .and_then(wasm_panic_diagnostic)
                .unwrap_or_else(|| ExecutionDiagnostic {
                    code: "execution.program.panic".into(),
                    message: "Reml runtime reported a program panic".into(),
                    stage: Some("execute".into()),
                    details: Default::default(),
                });
            Ok((exit_status, Some(diagnostic)))
        });
        let _ = cancel_timeout.send(());
        let _ = deadline.join();
        result
    })();
    timings.push(ExecutionStageTiming {
        stage: "execute".into(),
        elapsed_ns: u64::try_from(execution_started.elapsed().as_nanos()).unwrap_or(u64::MAX),
    });
    match execution {
        Ok((exit_status, diagnostic)) => {
            frontend_warnings.extend(diagnostic);
            audit.push(json!({"event":"execution.completed","engine":"wasmtime-core"}));
            outcome(
                options,
                ExecutionTerminationKind::Exited,
                Some(exit_status),
                frontend_warnings,
                audit,
                timings,
                retained.map(|path| path.to_string_lossy().into_owned()),
            )
        }
        Err(error) => {
            let (code, message) = if let Some(reason) = wasm_checked_cast_failure(&error) {
                ("execution.program.panic", format!("{reason}\n{error}"))
            } else {
                (wasm_execution_diagnostic_code(&error), error.to_string())
            };
            frontend_warnings.push(ExecutionDiagnostic {
                code: code.into(),
                message,
                stage: Some("execute".into()),
                details: Default::default(),
            });
            outcome(
                options,
                ExecutionTerminationKind::Rejected,
                None,
                frontend_warnings,
                audit,
                timings,
                retained.map(|path| path.to_string_lossy().into_owned()),
            )
        }
    }
}

fn public_surface_diagnostic(code: &str, message: String) -> ExecutionDiagnostic {
    ExecutionDiagnostic {
        code: code.into(),
        message,
        stage: Some("frontend".into()),
        details: Default::default(),
    }
}

pub(crate) fn public_component_export_names(
    mir: &Path,
) -> Result<Vec<String>, ExecutionDiagnostic> {
    let invalid_mir =
        |message| public_surface_diagnostic("execution.component.public_surface_invalid", message);
    let value: serde_json::Value =
        serde_json::from_slice(&fs::read(mir).map_err(|error| invalid_mir(error.to_string()))?)
            .map_err(|error| invalid_mir(error.to_string()))?;
    let functions = value
        .get("functions")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| invalid_mir("フロントエンドのMIRに関数の配列がありません".into()))?;
    let mut exports = BTreeSet::new();
    for function in functions {
        if function
            .get("is_public")
            .and_then(serde_json::Value::as_bool)
            != Some(true)
        {
            continue;
        }
        let name = function
            .get("name")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| invalid_mir("MIRの公開関数に名前がありません".into()))?;
        reml_contracts::wasm_component::reml_name_to_wit(name)
            .map_err(|error| public_surface_diagnostic(&error.code, error.message))?;
        if let Some(params) = function.get("params").and_then(serde_json::Value::as_array) {
            for (index, parameter) in params.iter().enumerate() {
                let ty = parameter
                    .get("ty")
                    .and_then(serde_json::Value::as_str)
                    .ok_or_else(|| {
                        invalid_mir(format!("MIRの公開関数 `{name}` に型のない引数があります"))
                    })?;
                validate_public_component_type(ty, &format!("{name}.parameter[{index}]"))?;
            }
        }
        if let Some(return_type) = function
            .get("return_type")
            .and_then(serde_json::Value::as_str)
        {
            validate_public_component_type(return_type, &format!("{name}.return"))?;
        }
        exports.insert(name.to_string());
    }
    Ok(exports.into_iter().collect())
}

fn validate_public_component_type(ty: &str, path: &str) -> Result<(), ExecutionDiagnostic> {
    let ty = ty.trim();
    let explicitly_unsupported = ty.contains("->")
        || ty.contains("Pointer")
        || ty.contains("Ref<")
        || ty.contains("Effect")
        || ty.contains("Resource")
        || ty.contains("Handle")
        || ty.contains("'t")
        || (ty.len() == 1 && ty.as_bytes()[0].is_ascii_uppercase());
    if explicitly_unsupported {
        let mut diagnostic = public_surface_diagnostic(
            "target.wasm.unsupported_wit_type",
            format!("`{path}` の型 `{ty}` はComponentのWIT公開境界に対応していません"),
        );
        diagnostic.details.insert("path".into(), json!(path));
        diagnostic.details.insert("type".into(), json!(ty));
        return Err(diagnostic);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasm_panic_report_retains_body_error_and_lifo_cleanup_order() {
        let frame = b"\x01\x01\x03\x00a\0b\x02\x05\x00inner\x00\x05\x00first\x00\x04\x00last";
        let diagnostic = wasm_panic_diagnostic(frame).expect("panic report");
        assert_eq!(diagnostic.code, "execution.program.panic");
        assert_eq!(diagnostic.details["failure_origin"], "body");
        assert_eq!(diagnostic.details["body_error"], "a\0b");
        assert_eq!(
            diagnostic.details["cleanup_failures"],
            json!([
                {"code": "execution.program.panic", "message": "Err(inner)"},
                {"code": "execution.program.panic", "message": "first"},
                {"code": "execution.program.panic", "message": "last"},
            ])
        );
        assert!(wasm_panic_diagnostic(&frame[..frame.len() - 1]).is_none());
        let encoded = frame
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let mut stderr = format!("user output\n\n{WASI_PANIC_PREFIX}{encoded}\n");
        let via_wasi = wasi_panic_diagnostic(&mut stderr).expect("WASI panic report");
        assert_eq!(via_wasi.details, diagnostic.details);
        assert_eq!(stderr, "user output\n");
    }

    #[test]
    fn wasm_capability_reports_distinguish_missing_low_and_cleanup_grants() {
        fn report(entries: &[(u8, &[u8])]) -> ExecutionDiagnostic {
            let mut frame = vec![0];
            for (tag, text) in entries {
                frame.push(*tag);
                frame.extend((text.len() as u16).to_le_bytes());
                frame.extend_from_slice(text);
            }
            wasm_panic_diagnostic(&frame).unwrap()
        }
        let missing = report(&[(3, b"launch.test@stable"), (0, b"cleanup")]);
        assert_eq!(missing.code, "execution.capability.denied");
        assert_eq!(missing.details["required_capability"], "launch.test");
        assert_eq!(missing.details["cleanup_failures"][0]["message"], "cleanup");
        let low = report(&[(3, b"launch.test@stable@beta")]);
        assert_eq!(low.code, "execution.capability.stage_insufficient");
        assert_eq!(low.details["actual_stage"], "beta");
        let normal = report(&[(0, b"launch.test@stable@beta"), (3, b"launch.test@beta")]);
        assert_eq!(normal.code, "execution.program.panic");
        assert_eq!(
            normal.details["cleanup_failures"][0]["code"],
            "execution.capability.denied"
        );
    }

    #[test]
    fn validator_rejects_missing_private_entry() {
        let bytes = wat::parse_str("(module)").unwrap();
        assert!(validate_surface(&bytes, &BTreeSet::new())
            .unwrap_err()
            .contains("missing reml_core_entry_v1"));
    }

    #[test]
    fn validator_accepts_minimal_private_entry() {
        let bytes = wat::parse_str(
            "(module (func (export \"reml_core_entry_v1\") (result i32) i32.const 7))",
        )
        .unwrap();
        let surface = validate_surface(&bytes, &BTreeSet::new()).unwrap();
        assert!(surface.imports.is_empty());
        assert!(surface.exports.contains("reml_core_entry_v1"));
    }

    #[test]
    fn validator_rejects_imports_and_simd_outside_initial_allowlist() {
        let imported = wat::parse_str(
            "(module (import \"host\" \"read\" (func)) (func (export \"reml_core_entry_v1\") (result i32) i32.const 0))",
        )
        .unwrap();
        assert!(validate_surface(&imported, &BTreeSet::new())
            .unwrap_err()
            .contains("undeclared imports"));

        let simd = wat::parse_str(
            "(module (func (export \"reml_core_entry_v1\") (result i32) v128.const i32x4 0 0 0 0 drop i32.const 0))",
        )
        .unwrap();
        assert!(validate_surface(&simd, &BTreeSet::new()).is_err());

        let extra = wat::parse_str(
            "(module
                (memory (export \"memory\") 1)
                (func (export \"reml_core_entry_v1\") (result i32) i32.const 0)
                (func (export \"unexpected\")))",
        )
        .unwrap();
        assert!(validate_surface(&extra, &BTreeSet::new())
            .unwrap_err()
            .contains("undeclared exports"));
        validate_surface(&extra, &BTreeSet::from(["unexpected".into()])).unwrap();
    }

    #[test]
    fn resource_traps_have_stable_limit_diagnostic() {
        for trap in [Trap::OutOfFuel, Trap::StackOverflow, Trap::Interrupt] {
            let error: wasmtime::Error = trap.into();
            assert_eq!(
                wasm_execution_diagnostic_code(&error),
                "execution.wasm.resource_limit"
            );
        }
    }

    #[test]
    fn actual_fuel_exhaustion_has_stable_limit_diagnostic() {
        let mut config = Config::new();
        config.consume_fuel(true);
        let engine = Engine::new(&config).unwrap();
        let module = Module::new(
            &engine,
            wat::parse_str(
                "(module
                    (func (export \"reml_core_entry_v1\") (result i32)
                      (loop $forever br $forever)
                      i32.const 0))",
            )
            .unwrap(),
        )
        .unwrap();
        let mut store = Store::new(&engine, ());
        store.set_fuel(100).unwrap();
        let instance = Instance::new(&mut store, &module, &[]).unwrap();
        let entry = instance
            .get_typed_func::<(), i32>(&mut store, "reml_core_entry_v1")
            .unwrap();
        let error = entry.call(&mut store, ()).unwrap_err();
        assert_eq!(
            wasm_execution_diagnostic_code(&error),
            "execution.wasm.resource_limit"
        );
    }

    #[test]
    fn wasm_tool_major_parser_accepts_supported_output_shapes() {
        let llvm_windows = "LLVM (http://llvm.org/):\r\n  LLVM version 19.1.7\r\n";
        assert_eq!(tool_version_line(llvm_windows), Some("LLVM version 19.1.7"));
        assert_eq!(tool_version_line("\nunknown\n"), Some("unknown"));
        assert_eq!(tool_major("Homebrew LLVM version 19.1.7"), Some(19));
        assert_eq!(tool_major("clang version 19.1.7"), Some(19));
        assert_eq!(tool_major("Homebrew LLD 21.1.8"), Some(21));
        assert_eq!(tool_major("not available"), None);
        let supported = BTreeMap::from([
            ("clang".into(), "clang version 19.1.7".into()),
            ("llc".into(), "LLVM version 19.1.7".into()),
            ("wasm_ld".into(), "LLD 21.1.8".into()),
        ]);
        assert_eq!(validate_wasm_tool_version_map(&supported), Ok(()));
        let mut unsupported = supported;
        unsupported.insert("llc".into(), "LLVM version 20.0.0".into());
        assert_eq!(
            validate_wasm_tool_version_map(&unsupported).unwrap_err().0,
            "execution.wasm.toolchain_version_unsupported"
        );
    }

    #[test]
    fn memory_limit_rejects_oversized_core_instance() {
        let mut config = Config::new();
        config.consume_fuel(true);
        let engine = Engine::new(&config).unwrap();
        let module = Module::new(
            &engine,
            wat::parse_str(
                "(module
                    (memory 1025)
                    (func (export \"reml_core_entry_v1\") (result i32) i32.const 0))",
            )
            .unwrap(),
        )
        .unwrap();
        let mut store = Store::new(
            &engine,
            CoreWasmState {
                limits: StoreLimitsBuilder::new()
                    .memory_size(CORE_WASM_MEMORY_BYTES)
                    .build(),
            },
        );
        store.limiter(|state| &mut state.limits);
        let error = Instance::new(&mut store, &module, &[]).unwrap_err();
        assert_eq!(
            wasm_execution_diagnostic_code(&error),
            "execution.wasm.resource_limit"
        );
    }

    #[test]
    fn portable_runtime_checks_memory_parse_and_multiplication() {
        let toolchain = CoreWasmToolchain::discover();
        let wasm_target_available = Command::new(&toolchain.clang)
            .arg("--print-targets")
            .output()
            .ok()
            .filter(|output| output.status.success())
            .is_some_and(|output| String::from_utf8_lossy(&output.stdout).contains("wasm32"));
        if !wasm_target_available {
            eprintln!("skipping portable runtime test: clang has no WebAssembly target");
            return;
        }
        let workspace = tempfile::tempdir().unwrap();
        let object = workspace.path().join("portable_core.o");
        let module_path = workspace.path().join("portable_core_selftest.wasm");
        let compile = Command::new(&toolchain.clang)
            .args([
                "--target=wasm32-unknown-unknown",
                "-Oz",
                "-ffreestanding",
                "-fno-builtin",
                "-nostdlib",
                "-c",
            ])
            .arg(&toolchain.portable_runtime_source)
            .arg("-o")
            .arg(&object)
            .output()
            .unwrap();
        assert!(
            compile.status.success(),
            "{}",
            String::from_utf8_lossy(&compile.stderr)
        );
        let imports = wat::parse_str(
            r#"(module
                (import "env" "reml_std_collections_list_singleton" (func (param i32) (result i32)))
                (import "env" "reml_std_collections_list_push_front" (func (param i32 i32) (result i32)))
                (import "env" "reml_wasm_log_field_v1" (func))
            )"#,
        )
        .unwrap();
        let guest = fs::read(&object).unwrap();
        assert_eq!(
            missing_core_runtime_symbols(&imports, &guest, false).unwrap(),
            BTreeSet::from([
                "reml_std_collections_list_push_front",
                "reml_wasm_log_field_v1",
            ])
        );
        assert_eq!(
            missing_core_runtime_symbols(&imports, &guest, true).unwrap(),
            BTreeSet::from(["reml_std_collections_list_push_front"])
        );
        let link = Command::new(&toolchain.wasm_ld)
            .args([
                "--no-entry",
                "--export=reml_portable_runtime_selftest",
                "--export=reml_int_mul_checked",
                "--export=reml_std_parse_wasm_session_new_v1",
                "--export=reml_std_parse_wasm_session_status_v1",
                "--export=reml_std_parse_wasm_session_dispose_v1",
                "--export=reml_std_parse_wasm_provider_selftest_v1",
            ])
            .arg(&object)
            .arg("-o")
            .arg(&module_path)
            .output()
            .unwrap();
        assert!(
            link.status.success(),
            "{}",
            String::from_utf8_lossy(&link.stderr)
        );
        let bytes = fs::read(module_path).unwrap();
        Validator::new().validate_all(&bytes).unwrap();
        let mut exports = BTreeSet::new();
        for payload in Parser::new(0).parse_all(&bytes) {
            if let Payload::ExportSection(section) = payload.unwrap() {
                for export in section {
                    exports.insert(export.unwrap().name.to_string());
                }
            }
        }
        for expected in [
            "reml_std_parse_wasm_session_new_v1",
            "reml_std_parse_wasm_session_status_v1",
            "reml_std_parse_wasm_session_dispose_v1",
            "reml_std_parse_wasm_provider_selftest_v1",
        ] {
            assert!(
                exports.contains(expected),
                "missing portable export {expected}"
            );
        }
        let engine = Engine::default();
        let module = Module::new(&engine, bytes).unwrap();
        let mut store = Store::new(&engine, ());
        let instance = Instance::new(&mut store, &module, &[]).unwrap();
        let selftest = instance
            .get_typed_func::<(), i32>(&mut store, "reml_portable_runtime_selftest")
            .unwrap();
        assert_eq!(selftest.call(&mut store, ()).unwrap(), 0);
        let parser_selftest = instance
            .get_typed_func::<(), i32>(&mut store, "reml_std_parse_wasm_provider_selftest_v1")
            .unwrap();
        assert_eq!(parser_selftest.call(&mut store, ()).unwrap(), 0);
        let multiply = instance
            .get_typed_func::<(i64, i64), i64>(&mut store, "reml_int_mul_checked")
            .unwrap();
        for (left, right, expected) in [
            (i64::MIN, 0, 0),
            (i64::MIN, 1, i64::MIN),
            (1, i64::MAX, i64::MAX),
            (i64::MIN / 2, 2, i64::MIN),
            (-6, -7, 42),
        ] {
            assert_eq!(multiply.call(&mut store, (left, right)).unwrap(), expected);
        }
        for operands in [(i64::MIN, -1), (i64::MAX, 2), (i64::MIN, 2)] {
            let error = multiply.call(&mut store, operands).unwrap_err();
            assert_eq!(
                error.downcast_ref::<Trap>(),
                Some(&Trap::UnreachableCodeReached)
            );
        }
    }

    #[test]
    fn component_exports_only_explicit_public_snake_case_functions() {
        let workspace = tempfile::tempdir().unwrap();
        let mir = workspace.path().join("module.mir.json");
        fs::write(
            &mir,
            br#"{"functions":[
                {"name":"echo_int","is_public":true},
                {"name":"main"},
                {"name":"helper","is_public":false}
            ]}"#,
        )
        .unwrap();
        assert_eq!(
            public_component_export_names(&mir).unwrap(),
            vec!["echo_int".to_string()]
        );

        fs::write(
            &mir,
            br#"{"functions":[{"name":"BadName","is_public":true}]}"#,
        )
        .unwrap();
        assert_eq!(
            public_component_export_names(&mir).unwrap_err().code,
            "target.wasm.invalid_wit_name"
        );

        fs::write(
            &mir,
            br#"{"functions":[{
                "name":"apply_callback",
                "is_public":true,
                "params":[{"name":"callback","ty":"(i64) -> i64"}],
                "return_type":"i64"
            }]}"#,
        )
        .unwrap();
        let diagnostic = public_component_export_names(&mir).unwrap_err();
        assert_eq!(diagnostic.code, "target.wasm.unsupported_wit_type");
        assert_eq!(diagnostic.details["path"], "apply_callback.parameter[0]");
    }
}
