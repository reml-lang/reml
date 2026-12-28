//! In-process LLVM ORC bridge and symbol allowlist checks.

use crate::{command_output, exit_signal, validate_execution_policy};
use reml_contracts::execution::{
    jit_runtime_symbols, ExecutionCacheStatus, ExecutionCompatibility, ExecutionDiagnostic,
    ExecutionEngineId, ExecutionFeatureRequirement, ExecutionOutcome, ExecutionProfileId,
    ExecutionRequest, ExecutionStageTiming, ExecutionTerminationKind, JIT_PLUGIN_BOOTSTRAP_SYMBOL,
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub const ORC_EXECUTOR_HEALTH_SCHEMA: &str = "reml.execution.orc-executor-health/1";
pub const ORC_INTERNAL_SANITIZE_MALLOC_ENV: &str = "REML_ORC_INTERNAL_SANITIZE_MALLOC_ENV";

/// Validates the executor's self-check output.
pub fn validate_orc_executor_health(
    success: bool,
    stdout: &str,
    stderr: &str,
) -> Result<(), String> {
    if !success {
        let detail = stderr.trim();
        return Err(if detail.is_empty() {
            "executor self-check failed".into()
        } else {
            detail.into()
        });
    }
    let value: serde_json::Value = serde_json::from_str(stdout)
        .map_err(|error| format!("executor self-check returned invalid JSON: {error}"))?;
    if value.get("schema").and_then(serde_json::Value::as_str) != Some(ORC_EXECUTOR_HEALTH_SCHEMA) {
        return Err("executor self-check schema mismatch".into());
    }
    if value.get("orc_jit").and_then(serde_json::Value::as_bool) != Some(true) {
        return Err("executor was built without the orc-jit feature".into());
    }
    Ok(())
}

/// Checks that the executor exists and supports the same ORC contract as its parent.
pub fn check_orc_executor(path: &Path) -> Result<(), String> {
    orc_executor_version(path).map(|_| ())
}

fn orc_executor_version(path: &Path) -> Result<Option<String>, String> {
    let output = command_output(path, &["--self-check".into()], None, Some(10_000), false)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if output.timed_out {
        return Err("executor self-check timed out".into());
    }
    validate_orc_executor_health(
        output.status.success(),
        &String::from_utf8_lossy(&output.stdout),
        &String::from_utf8_lossy(&output.stderr),
    )?;
    let health: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|error| error.to_string())?;
    Ok(health["llvm_version"].as_str().map(str::to_owned))
}

/// LLVM APIが返す、実行器に実際にリンクされている版。
pub fn linked_llvm_version() -> Option<String> {
    #[cfg(feature = "orc-jit")]
    {
        unsafe extern "C" {
            fn LLVMGetVersion(major: *mut u32, minor: *mut u32, patch: *mut u32);
        }
        let (mut major, mut minor, mut patch) = (0, 0, 0);
        unsafe { LLVMGetVersion(&mut major, &mut minor, &mut patch) };
        Some(format!("{major}.{minor}.{patch}"))
    }
    #[cfg(not(feature = "orc-jit"))]
    None
}

fn executor_environment(options: &OrcOptions) -> BTreeMap<String, String> {
    let mut environment = options.environment.clone();
    crate::set_native_launch_capabilities(&mut environment, &options.capabilities);
    // Disable the macOS nano allocator only at startup to make the executor's allocation behavior reproducible.
    // The executor removes the internal control marker in main.
    if cfg!(target_os = "macos") && !options.inherit_environment {
        environment.insert("MallocNanoZone".into(), "0".into());
        environment
            .entry("TMPDIR".into())
            .or_insert_with(|| std::env::temp_dir().to_string_lossy().into_owned());
        environment
            .entry("LC_ALL".into())
            .or_insert_with(|| std::env::var("LC_ALL").unwrap_or_else(|_| "C.UTF-8".into()));
        environment.insert(ORC_INTERNAL_SANITIZE_MALLOC_ENV.into(), "1".into());
    }
    environment
}

pub fn external_symbols(ir: &str) -> BTreeSet<String> {
    ir.lines()
        .filter_map(|line| {
            let line = line.trim_start();
            if !line.starts_with("declare ") {
                return None;
            }
            let start = line.find('@')? + 1;
            let rest = &line[start..];
            let end = rest.find('(')?;
            Some(rest[..end].trim_matches('"').to_string())
        })
        .collect()
}

pub fn validate_symbol_allowlist(ir: &str, extra: &[&str]) -> Result<(), Vec<String>> {
    let allowed: BTreeSet<String> = jit_runtime_symbols()
        .map(str::to_owned)
        .chain(extra.iter().map(|symbol| (*symbol).to_owned()))
        .collect();
    let rejected: Vec<String> = external_symbols(ir)
        .into_iter()
        .filter(|symbol| !symbol.starts_with("llvm.") && !allowed.contains(symbol))
        .collect();
    if rejected.is_empty() {
        Ok(())
    } else {
        Err(rejected)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntryAbiErrorKind {
    MissingDefinition,
    MalformedDefinition,
    CallingConvention,
    ReturnType,
    Arity,
    ParameterType,
    PointerWidth,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EntryAbiError {
    pub kind: EntryAbiErrorKind,
    pub entry: String,
    pub found: String,
}

impl std::fmt::Display for EntryAbiError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "execution.jit.entry_abi_mismatch: expected ccc i32 @{}(i32, ptr); kind={:?}; found={}",
            self.entry, self.kind, self.found
        )
    }
}

impl std::error::Error for EntryAbiError {}

#[derive(Clone, Debug, Eq, PartialEq)]
struct LlvmFunctionHeader {
    calling_convention: String,
    result: String,
    parameters: Vec<String>,
}

pub fn validate_entry_abi(ir: &str, entry: &str) -> Result<(), EntryAbiError> {
    if let Some(bits) = llvm_default_pointer_width(ir) {
        let host_bits = usize::BITS;
        if bits != host_bits {
            return Err(entry_abi_error(
                EntryAbiErrorKind::PointerWidth,
                entry,
                format!("target pointer width {bits}, host pointer width {host_bits}"),
            ));
        }
    }
    let header = llvm_function_definitions(ir)
        .into_iter()
        .find_map(|(name, header)| (name == entry).then_some(header))
        .ok_or_else(|| {
            entry_abi_error(
                EntryAbiErrorKind::MissingDefinition,
                entry,
                "definition not found".into(),
            )
        })?;
    if header.calling_convention != "ccc" {
        return Err(entry_abi_error(
            EntryAbiErrorKind::CallingConvention,
            entry,
            header.calling_convention,
        ));
    }
    if header.result != "i32" {
        return Err(entry_abi_error(
            EntryAbiErrorKind::ReturnType,
            entry,
            header.result,
        ));
    }
    if header.parameters.len() != 2 {
        return Err(entry_abi_error(
            EntryAbiErrorKind::Arity,
            entry,
            format!("{} parameters", header.parameters.len()),
        ));
    }
    let first = llvm_parameter_type(&header.parameters[0]);
    let second = llvm_parameter_type(&header.parameters[1]);
    if first != "i32" || second != "ptr" {
        return Err(entry_abi_error(
            EntryAbiErrorKind::ParameterType,
            entry,
            format!("({first}, {second})"),
        ));
    }
    Ok(())
}

fn entry_abi_error(kind: EntryAbiErrorKind, entry: &str, found: String) -> EntryAbiError {
    EntryAbiError {
        kind,
        entry: entry.into(),
        found,
    }
}

fn llvm_parameter_type(parameter: &str) -> String {
    parameter
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_string()
}

fn llvm_default_pointer_width(ir: &str) -> Option<u32> {
    let marker = "target datalayout";
    let line = ir
        .lines()
        .find(|line| line.trim_start().starts_with(marker))?;
    let layout = line.split_once('"')?.1.split_once('"')?.0;
    layout.split('-').find_map(|component| {
        let rest = component
            .strip_prefix("p:")
            .or_else(|| component.strip_prefix("p0:"))?;
        rest.split(':').next()?.parse().ok()
    })
}

fn llvm_function_definitions(ir: &str) -> Vec<(String, LlvmFunctionHeader)> {
    let chars = ir.chars().collect::<Vec<_>>();
    let mut definitions = Vec::new();
    let mut index = 0usize;
    let mut quoted = false;
    let mut comment = false;
    while index < chars.len() {
        let ch = chars[index];
        if comment {
            comment = ch != '\n';
            index += 1;
            continue;
        }
        if quoted {
            if ch == '\\' {
                index = (index + 2).min(chars.len());
                continue;
            }
            quoted = ch != '"';
            index += 1;
            continue;
        }
        if ch == ';' {
            comment = true;
            index += 1;
            continue;
        }
        if ch == '"' {
            quoted = true;
            index += 1;
            continue;
        }
        if keyword_at(&chars, index, "define") {
            if let Some((next, name, header)) = parse_llvm_definition(&chars, index + 6) {
                definitions.push((name, header));
                index = next;
                continue;
            }
        }
        index += 1;
    }
    definitions
}

fn keyword_at(chars: &[char], index: usize, keyword: &str) -> bool {
    let keyword = keyword.chars().collect::<Vec<_>>();
    chars.get(index..index + keyword.len()) == Some(keyword.as_slice())
        && index
            .checked_sub(1)
            .and_then(|previous| chars.get(previous))
            .is_none_or(|ch| !ch.is_alphanumeric() && *ch != '_')
        && chars
            .get(index + keyword.len())
            .is_none_or(|ch| !ch.is_alphanumeric() && *ch != '_')
}

fn parse_llvm_definition(
    chars: &[char],
    mut index: usize,
) -> Option<(usize, String, LlvmFunctionHeader)> {
    let prefix_start = index;
    let mut symbol_start = None;
    while index < chars.len() {
        match chars[index] {
            ';' | '{' => return None,
            '@' => {
                symbol_start = Some(index);
                break;
            }
            _ => index += 1,
        }
    }
    let symbol_start = symbol_start?;
    let prefix = chars[prefix_start..symbol_start].iter().collect::<String>();
    index = symbol_start + 1;
    let name = if chars.get(index) == Some(&'"') {
        index += 1;
        let start = index;
        while index < chars.len() && chars[index] != '"' {
            if chars[index] == '\\' {
                index += 1;
            }
            index += 1;
        }
        let name = chars[start..index].iter().collect::<String>();
        index += 1;
        name
    } else {
        let start = index;
        while index < chars.len()
            && !chars[index].is_whitespace()
            && !matches!(chars[index], '(' | '{')
        {
            index += 1;
        }
        chars[start..index].iter().collect()
    };
    while chars.get(index).is_some_and(|ch| ch.is_whitespace()) {
        index += 1;
    }
    if chars.get(index) != Some(&'(') {
        return None;
    }
    let parameter_start = index + 1;
    let mut depth = 1usize;
    let mut quoted = false;
    index += 1;
    while index < chars.len() && depth > 0 {
        let ch = chars[index];
        if quoted {
            if ch == '\\' {
                index += 1;
            } else if ch == '"' {
                quoted = false;
            }
        } else {
            match ch {
                '"' => quoted = true,
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
        }
        index += 1;
    }
    if depth != 0 {
        return None;
    }
    let parameter_end = index - 1;
    let parameters = split_llvm_parameters(&chars[parameter_start..parameter_end]);
    let prefix_tokens = prefix.split_whitespace().collect::<Vec<_>>();
    let result = prefix_tokens.last()?.to_string();
    let calling_convention = prefix_tokens
        .iter()
        .find(|token| token.ends_with("cc"))
        .copied()
        .unwrap_or("ccc")
        .to_string();
    Some((
        index,
        name,
        LlvmFunctionHeader {
            calling_convention,
            result,
            parameters,
        },
    ))
}

fn split_llvm_parameters(chars: &[char]) -> Vec<String> {
    let mut parameters = Vec::new();
    let mut start = 0usize;
    let mut depth = 0usize;
    for (index, ch) in chars.iter().enumerate() {
        match ch {
            '(' | '[' | '{' | '<' => depth += 1,
            ')' | ']' | '}' | '>' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parameters.push(chars[start..index].iter().collect::<String>());
                start = index + 1;
            }
            _ => {}
        }
    }
    let tail = chars[start..].iter().collect::<String>();
    if !tail.trim().is_empty() {
        parameters.push(tail);
    }
    parameters
        .into_iter()
        .map(|value| value.trim().into())
        .collect()
}

#[derive(Clone, Debug)]
pub struct OrcToolchain {
    pub frontend: PathBuf,
    pub backend: PathBuf,
    pub executor: PathBuf,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OrcIsolation {
    InProcess,
    Executor,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OrcMaterialization {
    Eager,
    Lazy,
}

#[derive(Clone, Debug)]
pub struct OrcOptions {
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
    pub inherit_environment: bool,
    pub capabilities: Vec<String>,
    pub required_features: Vec<ExecutionFeatureRequirement>,
    pub allowed_symbols: Vec<String>,
    pub timeout_ms: Option<u64>,
    pub stage_timeout_ms: Option<u64>,
    pub isolation: OrcIsolation,
    pub materialization: OrcMaterialization,
    pub experimental_effects: bool,
    pub production_lints: bool,
}

fn policy_symbols(options: &OrcOptions) -> Result<Vec<&str>, (&'static str, String)> {
    let native_or_ffi = options
        .capabilities
        .iter()
        .any(|value| value == "native" || value == "ffi");
    if !options.allowed_symbols.is_empty() && !native_or_ffi {
        return Err((
            "execution.capability.denied",
            "explicit JIT symbols require native or ffi capability".into(),
        ));
    }
    if options
        .capabilities
        .iter()
        .any(|value| value == "dynamic_library")
    {
        return Err((
            "execution.jit.dynamic_library_unsupported",
            "dynamic library loading is fail-closed until path, ABI and hash are declared".into(),
        ));
    }
    let mut symbols: Vec<&str> = options.allowed_symbols.iter().map(String::as_str).collect();
    if options.capabilities.iter().any(|value| value == "plugin") {
        symbols.push(JIT_PLUGIN_BOOTSTRAP_SYMBOL);
    }
    Ok(symbols)
}

fn failure(
    options: &OrcOptions,
    code: &str,
    message: impl Into<String>,
    stage: Option<&str>,
    timings: Vec<ExecutionStageTiming>,
    stderr: String,
) -> ExecutionOutcome {
    ExecutionOutcome {
        compatibility: ExecutionCompatibility::current(&options.compiler_version),
        engine: ExecutionEngineId::LlvmJit,
        profile: options.profile,
        target: options.target.clone(),
        termination: ExecutionTerminationKind::InternalFailure,
        exit_status: None,
        signal: None,
        stdout: String::new(),
        stderr,
        diagnostics: vec![ExecutionDiagnostic {
            code: code.into(),
            message: message.into(),
            stage: stage.map(str::to_owned),
            details: Default::default(),
        }],
        audit: Vec::new(),
        timings,
        artifact_directory: None,
        cache_key: None,
        cache_status: ExecutionCacheStatus::Disabled,
    }
}

fn rejection(
    options: &OrcOptions,
    code: &str,
    message: impl Into<String>,
    timings: Vec<ExecutionStageTiming>,
) -> ExecutionOutcome {
    let mut outcome = failure(options, code, message, None, timings, String::new());
    outcome.termination = ExecutionTerminationKind::Rejected;
    outcome
}

fn classify_program_stderr(stderr: &str) -> Vec<ExecutionDiagnostic> {
    crate::program_panic_diagnostic(stderr, "jit_execute")
        .map(|(diagnostic, _)| diagnostic)
        .into_iter()
        .collect()
}

/// Runs canonical frontend and backend lowering and hands the completed LLVM module to ORC in the same process.
pub fn run_orc(options: &OrcOptions, toolchain: &OrcToolchain) -> ExecutionOutcome {
    let mut timings = Vec::new();
    if !options.source.is_file() {
        return rejection(
            options,
            "execution.jit.source_unavailable",
            "source is not a file",
            timings,
        );
    }
    if !options.capabilities.iter().any(|value| value == "jit") {
        return rejection(
            options,
            "execution.capability.denied",
            "llvm_jit requires the explicit jit capability",
            timings,
        );
    }
    if options.isolation == OrcIsolation::InProcess
        && (!options.environment.is_empty() || !options.inherit_environment)
    {
        return rejection(
            options,
            "execution.jit.environment_isolation_required",
            "in-process JIT necessarily inherits the host environment; pass --inherit-env as explicit consent and do not pass --env, or use an executor process",
            timings,
        );
    }
    let llvm_version = if options.isolation == OrcIsolation::Executor {
        let started = Instant::now();
        let health = orc_executor_version(&toolchain.executor);
        timings.push(ExecutionStageTiming {
            stage: "jit_preflight".into(),
            elapsed_ns: u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX),
        });
        match health {
            Ok(version) => version,
            Err(error) => {
                return failure(
                    options,
                    "execution.jit.executor_unavailable",
                    "ORC executor is unavailable or incompatible",
                    Some("jit_preflight"),
                    timings,
                    format!("execution.jit.executor_unavailable: {error}\n"),
                )
            }
        }
    } else {
        linked_llvm_version()
    };
    let workspace = match tempfile::Builder::new().prefix("reml-orc-").tempdir() {
        Ok(value) => value,
        Err(error) => {
            return failure(
                options,
                "execution.jit.artifact_directory_invalid",
                error.to_string(),
                None,
                timings,
                String::new(),
            )
        }
    };
    let mir = workspace.path().join("module.mir.json");
    let llvm = workspace.path().join("module.ll");
    let request = ExecutionRequest {
        compatibility: ExecutionCompatibility::current(&options.compiler_version),
        engine: ExecutionEngineId::LlvmJit,
        profile: options.profile,
        target: options.target.clone(),
        target_contract: None,
        mir_path: mir.to_string_lossy().into_owned(),
        args: options.program_args.clone(),
        environment: options.environment.clone(),
        capabilities: options.capabilities.clone(),
        required_features: options.required_features.clone(),
        inherit_environment: options.inherit_environment,
        timeout_ms: options.timeout_ms,
    };
    if let Err(diagnostic) = validate_execution_policy(&request) {
        let mut outcome = rejection(
            options,
            &diagnostic.code,
            diagnostic.message.clone(),
            timings,
        );
        outcome.diagnostics = vec![diagnostic];
        return outcome;
    }
    let policy_symbols = match policy_symbols(options) {
        Ok(value) => value,
        Err((code, message)) => return rejection(options, code, message, timings),
    };

    let mut frontend_warnings = Vec::new();
    let mut config_audit = None;
    for (stage, program, args) in [
        (
            "frontend",
            &toolchain.frontend,
            super::jit_frontend_args(
                options.experimental_effects,
                options.production_lints,
                &mir,
                &options.source,
                &options.source_modules,
                options.manifest.as_ref(),
                &options.frontend_arguments,
                options.source_label.as_deref(),
                &options.capabilities,
            ),
        ),
        (
            "backend",
            &toolchain.backend,
            vec![
                "--mir".into(),
                mir.to_string_lossy().into_owned(),
                "--emit-llvm".into(),
                llvm.to_string_lossy().into_owned(),
                "--target".into(),
                "native".into(),
                "--opt-level".into(),
                "0".into(),
            ],
        ),
    ] {
        let started = Instant::now();
        let output = command_output(program, &args, None, options.stage_timeout_ms, false);
        if stage == "frontend" {
            config_audit = output
                .as_ref()
                .ok()
                .and_then(|value| crate::frontend_config_audit(&value.stdout));
        }
        timings.push(ExecutionStageTiming {
            stage: stage.into(),
            elapsed_ns: u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX),
        });
        match output {
            Ok(value) if value.status.success() && !value.timed_out => {}
            Ok(value)
                if stage == "frontend"
                    && !value.timed_out
                    && crate::frontend_emitted_mir_with_warnings(value.status, &mir) =>
            {
                frontend_warnings = crate::frontend_warning_diagnostics(&value.stdout);
            }
            Ok(value) if value.timed_out => {
                return failure(
                    options,
                    "execution.jit.compile_timed_out",
                    format!("{stage} timed out"),
                    Some(stage),
                    timings,
                    String::from_utf8_lossy(&value.stderr).into_owned(),
                )
            }
            Ok(value) => {
                let mut outcome = failure(
                    options,
                    if stage == "frontend" {
                        "execution.jit.frontend_failed"
                    } else {
                        "execution.jit.backend_failed"
                    },
                    format!("{stage} failed before ORC materialization"),
                    Some(stage),
                    timings,
                    String::from_utf8_lossy(&value.stderr).into_owned(),
                );
                if stage == "frontend" {
                    outcome.termination = ExecutionTerminationKind::Rejected;
                    outcome.diagnostics = crate::sanitized_frontend_diagnostics(
                        &value.stdout,
                        "execution.jit.frontend_failed",
                        "frontend failed before ORC materialization",
                    );
                }
                return outcome;
            }
            Err(error) => {
                return failure(
                    options,
                    "execution.jit.compiler_unavailable",
                    error.to_string(),
                    Some(stage),
                    timings,
                    String::new(),
                )
            }
        }
        if stage == "frontend" {
            if let Some(diagnostic) =
                reml_driver::preflight::unsupported_mir_engine_diagnostic(&mir, "orc")
                    .or_else(|| crate::native_links::unsupported_engine(&mir, "orc"))
            {
                let mut outcome = rejection(
                    options,
                    &diagnostic.code,
                    diagnostic.message.clone(),
                    timings,
                );
                outcome.diagnostics = vec![diagnostic];
                return outcome;
            }
        }
    }
    let ir = match fs::read_to_string(&llvm) {
        Ok(value) => value,
        Err(error) => {
            return failure(
                options,
                "execution.jit.module_unavailable",
                error.to_string(),
                Some("materialize"),
                timings,
                String::new(),
            )
        }
    };
    if let Err(symbols) = validate_symbol_allowlist(&ir, &policy_symbols) {
        return rejection(
            options,
            "execution.jit.symbol_denied",
            format!(
                "module declares non-allowlisted symbols: {}",
                symbols.join(", ")
            ),
            timings,
        );
    }
    if let Err(message) = validate_entry_abi(&ir, "main") {
        return rejection(
            options,
            "execution.jit.entry_abi_mismatch",
            message.to_string(),
            timings,
        );
    }
    let started = Instant::now();
    let result = if options.isolation == OrcIsolation::InProcess {
        let run = || {
            if options.materialization == OrcMaterialization::Lazy {
                run_ir_lazy_with_symbols(&ir, "main", &options.program_args, &policy_symbols)
            } else {
                run_ir_with_symbols(&ir, "main", &options.program_args, &policy_symbols)
            }
        };
        #[cfg(feature = "orc-jit")]
        let execution = reml_runtime::with_native_launch_capabilities(
            reml_contracts::execution::native_launch_capabilities(&options.capabilities),
            run,
        );
        #[cfg(not(feature = "orc-jit"))]
        let execution = run();
        execution.map(|status| (status, None, String::new(), String::new(), None))
    } else {
        let mut args = Vec::new();
        if options.materialization == OrcMaterialization::Lazy {
            args.push("--lazy".into());
        }
        for symbol in &policy_symbols {
            args.push("--allow-symbol".into());
            args.push((*symbol).into());
        }
        args.push("--".into());
        args.push(llvm.to_string_lossy().into_owned());
        args.push("main".into());
        args.extend(options.program_args.iter().cloned());
        let executor_environment = executor_environment(options);
        match command_output(
            &toolchain.executor,
            &args,
            Some((&executor_environment, options.inherit_environment)),
            options.timeout_ms,
            true,
        ) {
            Ok(output) => {
                let capture = crate::output_capture_audit(&output);
                let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
                let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
                if output.timed_out {
                    Err("execution.jit.timed_out: executor process exceeded timeout".into())
                } else if exit_signal(&output.status).is_some() {
                    Ok((
                        output.status.code().unwrap_or(1),
                        exit_signal(&output.status),
                        stdout,
                        stderr,
                        Some(capture),
                    ))
                } else if output.status.code() == Some(125)
                    && stderr.contains("execution.jit.materialization_failed:")
                {
                    Err(stderr)
                } else {
                    Ok((
                        output.status.code().unwrap_or(1),
                        None,
                        stdout,
                        stderr,
                        Some(capture),
                    ))
                }
            }
            Err(error) => Err(format!("execution.jit.executor_unavailable: {error}")),
        }
    };
    timings.push(ExecutionStageTiming {
        stage: "jit_execute".into(),
        elapsed_ns: u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX),
    });
    let mut outcome = match result {
        Ok((exit_status, signal, stdout, stderr, capture)) => {
            let diagnostics =
                crate::module_reentry_diagnostic(&stderr, Some(exit_status), "jit_execute")
                    .map_or_else(
                        || classify_program_stderr(&stderr),
                        |diagnostic| vec![diagnostic],
                    );
            let mut audit = vec![
                json!({"event": "execution.started", "engine": "llvm_jit", "implementation": if options.isolation == OrcIsolation::InProcess { "in_process_orc" } else { "orc_executor" }, "materialization": if options.materialization == OrcMaterialization::Lazy { "lazy" } else { "eager" }, "allowed_native_symbols": options.allowed_symbols}),
                json!({"event": "execution.completed", "engine": "llvm_jit"}),
            ];
            if let Some(capture) = capture {
                audit.push(capture);
            } else {
                audit.push(json!({
                    "event": "execution.output_capture_not_applicable",
                    "reason": "in-process ORC writes directly to inherited process streams"
                }));
            }
            ExecutionOutcome {
                compatibility: ExecutionCompatibility::current(&options.compiler_version),
                engine: ExecutionEngineId::LlvmJit,
                profile: options.profile,
                target: options.target.clone(),
                termination: if signal.is_some() {
                    ExecutionTerminationKind::Signaled
                } else {
                    ExecutionTerminationKind::Exited
                },
                exit_status: signal.is_none().then_some(exit_status),
                signal,
                stdout,
                stderr,
                diagnostics,
                audit,
                timings,
                artifact_directory: None,
                cache_key: None,
                cache_status: ExecutionCacheStatus::Disabled,
            }
        }
        Err(error) => {
            let (code, termination) = if error.starts_with("execution.jit.timed_out:") {
                (
                    "execution.jit.timed_out",
                    ExecutionTerminationKind::TimedOut,
                )
            } else if error.starts_with("execution.jit.executor_unavailable:") {
                (
                    "execution.jit.executor_unavailable",
                    ExecutionTerminationKind::InternalFailure,
                )
            } else {
                (
                    "execution.jit.materialization_failed",
                    ExecutionTerminationKind::InternalFailure,
                )
            };
            let mut outcome = failure(
                options,
                code,
                "ORC could not materialize or execute the module",
                Some("jit_execute"),
                timings,
                error,
            );
            outcome.termination = termination;
            outcome
        }
    };
    outcome.diagnostics.splice(..0, frontend_warnings);
    outcome.audit.extend(config_audit);
    if let Some(version) = llvm_version {
        outcome.audit.push(super::toolchain_audit(BTreeMap::from([(
            "llvm_orc".into(),
            version,
        )])));
    }
    outcome
}

#[cfg(feature = "orc-jit")]
pub fn run_ir(ir: &str, entry: &str, args: &[String]) -> Result<i32, String> {
    run_ir_with_symbols(ir, entry, args, &[])
}

#[cfg(feature = "orc-jit")]
pub fn run_ir_with_symbols(
    ir: &str,
    entry: &str,
    args: &[String],
    allowed_symbols: &[&str],
) -> Result<i32, String> {
    use std::ffi::CString;
    use std::os::raw::{c_char, c_int};

    unsafe extern "C" {
        fn reml_orc_run_ir(
            ir: *const c_char,
            entry: *const c_char,
            argc: c_int,
            argv: *const *const c_char,
            exit_code: *mut c_int,
            error: *mut c_char,
            error_capacity: usize,
        ) -> c_int;
    }
    validate_symbol_allowlist(ir, allowed_symbols)
        .map_err(|symbols| format!("symbols not allowed: {}", symbols.join(", ")))?;
    validate_entry_abi(ir, entry).map_err(|error| error.to_string())?;
    let ir = CString::new(ir).map_err(|_| "LLVM IR contains NUL".to_string())?;
    let entry = CString::new(entry).map_err(|_| "entry contains NUL".to_string())?;
    let args: Vec<CString> = args
        .iter()
        .map(|value| CString::new(value.as_str()).map_err(|_| "argument contains NUL".to_string()))
        .collect::<Result<_, _>>()?;
    let pointers: Vec<*const c_char> = args.iter().map(|value| value.as_ptr()).collect();
    let mut exit_code = 0;
    let mut error: Vec<c_char> = vec![0; 4096];
    // SAFETY: The CString values and pointer arrays stay valid for the call, and the output buffer capacity is exact.
    let status = unsafe {
        reml_orc_run_ir(
            ir.as_ptr(),
            entry.as_ptr(),
            pointers.len() as c_int,
            pointers.as_ptr(),
            &mut exit_code,
            error.as_mut_ptr(),
            error.len(),
        )
    };
    if status == 0 {
        Ok(exit_code)
    } else {
        // SAFETY: The bridge always NUL-terminates the error buffer.
        let message = unsafe { std::ffi::CStr::from_ptr(error.as_ptr()) };
        Err(message.to_string_lossy().into_owned())
    }
}

#[cfg(feature = "orc-jit")]
pub fn run_ir_lazy(ir: &str, entry: &str, args: &[String]) -> Result<i32, String> {
    run_ir_lazy_with_symbols(ir, entry, args, &[])
}

#[cfg(feature = "orc-jit")]
pub fn run_ir_lazy_with_symbols(
    ir: &str,
    entry: &str,
    args: &[String],
    allowed_symbols: &[&str],
) -> Result<i32, String> {
    use std::ffi::CString;
    use std::os::raw::{c_char, c_int};
    unsafe extern "C" {
        fn reml_orc_run_ir_lazy(
            ir: *const c_char,
            entry: *const c_char,
            argc: c_int,
            argv: *const *const c_char,
            exit_code: *mut c_int,
            error: *mut c_char,
            error_capacity: usize,
        ) -> c_int;
    }
    validate_symbol_allowlist(ir, allowed_symbols)
        .map_err(|symbols| format!("symbols not allowed: {}", symbols.join(", ")))?;
    validate_entry_abi(ir, entry).map_err(|error| error.to_string())?;
    let ir = CString::new(ir).map_err(|_| "LLVM IR contains NUL".to_string())?;
    let entry = CString::new(entry).map_err(|_| "entry contains NUL".to_string())?;
    let args: Vec<CString> = args
        .iter()
        .map(|value| CString::new(value.as_str()).map_err(|_| "argument contains NUL".to_string()))
        .collect::<Result<_, _>>()?;
    let pointers: Vec<*const c_char> = args.iter().map(|value| value.as_ptr()).collect();
    let mut exit_code = 0;
    let mut error: Vec<c_char> = vec![0; 4096];
    // SAFETY: CString and output buffers remain valid for the bridge call.
    let status = unsafe {
        reml_orc_run_ir_lazy(
            ir.as_ptr(),
            entry.as_ptr(),
            pointers.len() as c_int,
            pointers.as_ptr(),
            &mut exit_code,
            error.as_mut_ptr(),
            error.len(),
        )
    };
    if status == 0 {
        Ok(exit_code)
    } else {
        // SAFETY: bridge NUL-terminates the error buffer.
        Err(unsafe { std::ffi::CStr::from_ptr(error.as_ptr()) }
            .to_string_lossy()
            .into_owned())
    }
}

#[cfg(feature = "orc-jit")]
pub struct OrcSession {
    handle: *mut std::ffi::c_void,
}

#[cfg(feature = "orc-jit")]
impl OrcSession {
    pub fn new() -> Result<Self, String> {
        use std::os::raw::c_char;
        unsafe extern "C" {
            fn reml_orc_session_create(
                error: *mut c_char,
                error_capacity: usize,
            ) -> *mut std::ffi::c_void;
        }
        let mut error: Vec<c_char> = vec![0; 4096];
        // SAFETY: bridge writes at most the supplied capacity and returns an owned opaque handle.
        let handle = unsafe { reml_orc_session_create(error.as_mut_ptr(), error.len()) };
        if handle.is_null() {
            // SAFETY: bridge NUL-terminates the error buffer.
            return Err(unsafe { std::ffi::CStr::from_ptr(error.as_ptr()) }
                .to_string_lossy()
                .into_owned());
        }
        Ok(Self { handle })
    }

    pub fn add_and_run(
        &mut self,
        ir: &str,
        entry: &str,
        args: &[String],
    ) -> Result<(u64, i32), String> {
        use std::ffi::CString;
        use std::os::raw::{c_char, c_int};
        unsafe extern "C" {
            fn reml_orc_session_add_and_run(
                handle: *mut std::ffi::c_void,
                ir: *const c_char,
                entry: *const c_char,
                argc: c_int,
                argv: *const *const c_char,
                exit_code: *mut c_int,
                generation: *mut u64,
                error: *mut c_char,
                error_capacity: usize,
            ) -> c_int;
        }
        validate_symbol_allowlist(ir, &[])
            .map_err(|symbols| format!("symbols not allowed: {}", symbols.join(", ")))?;
        validate_entry_abi(ir, entry).map_err(|error| error.to_string())?;
        let ir = CString::new(ir).map_err(|_| "LLVM IR contains NUL".to_string())?;
        let entry = CString::new(entry).map_err(|_| "entry contains NUL".to_string())?;
        let args: Vec<CString> = args
            .iter()
            .map(|value| {
                CString::new(value.as_str()).map_err(|_| "argument contains NUL".to_string())
            })
            .collect::<Result<_, _>>()?;
        let pointers: Vec<*const c_char> = args.iter().map(|value| value.as_ptr()).collect();
        let mut exit_code = 0;
        let mut generation = 0;
        let mut error: Vec<c_char> = vec![0; 4096];
        // SAFETY: all buffers and pointers remain valid for the call.
        let status = unsafe {
            reml_orc_session_add_and_run(
                self.handle,
                ir.as_ptr(),
                entry.as_ptr(),
                pointers.len() as c_int,
                pointers.as_ptr(),
                &mut exit_code,
                &mut generation,
                error.as_mut_ptr(),
                error.len(),
            )
        };
        if status == 0 {
            Ok((generation, exit_code))
        } else {
            // SAFETY: bridge NUL-terminates the error buffer.
            Err(unsafe { std::ffi::CStr::from_ptr(error.as_ptr()) }
                .to_string_lossy()
                .into_owned())
        }
    }
}

#[cfg(feature = "orc-jit")]
impl Drop for OrcSession {
    fn drop(&mut self) {
        unsafe extern "C" {
            fn reml_orc_session_destroy(handle: *mut std::ffi::c_void);
        }
        // SAFETY: handle was created by the paired bridge function and is dropped once.
        unsafe { reml_orc_session_destroy(self.handle) };
    }
}

#[cfg(not(feature = "orc-jit"))]
pub fn run_ir(_ir: &str, _entry: &str, _args: &[String]) -> Result<i32, String> {
    Err("execution.jit.orc_unavailable: build with --features orc-jit".into())
}

#[cfg(not(feature = "orc-jit"))]
pub fn run_ir_with_symbols(
    _ir: &str,
    _entry: &str,
    _args: &[String],
    _allowed_symbols: &[&str],
) -> Result<i32, String> {
    Err("execution.jit.orc_unavailable: build with --features orc-jit".into())
}

#[cfg(not(feature = "orc-jit"))]
pub fn run_ir_lazy(_ir: &str, _entry: &str, _args: &[String]) -> Result<i32, String> {
    Err("execution.jit.orc_unavailable: build with --features orc-jit".into())
}

#[cfg(not(feature = "orc-jit"))]
pub fn run_ir_lazy_with_symbols(
    _ir: &str,
    _entry: &str,
    _args: &[String],
    _allowed_symbols: &[&str],
) -> Result<i32, String> {
    Err("execution.jit.orc_unavailable: build with --features orc-jit".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    // On Windows, ORC looks up symbols in the PE export table. The library unit tests
    // link separately from the executables whose exports are set in build.rs.
    #[cfg(all(target_os = "windows", feature = "orc-jit"))]
    #[used]
    #[link_section = ".drectve"]
    static PLUGIN_BOOTSTRAP_LINK_DIRECTIVE: [u8; 50] =
        *b" /EXPORT:reml_std_system_runtime_bootstrap_plugin ";

    fn options() -> OrcOptions {
        OrcOptions {
            source: PathBuf::from("main.reml"),
            source_modules: Vec::new(),
            manifest: None,
            frontend_arguments: Vec::new(),
            source_label: None,
            compiler_version: "0".into(),
            profile: ExecutionProfileId::Normal,
            target: "native".into(),
            program_args: Vec::new(),
            environment: BTreeMap::new(),
            inherit_environment: false,
            capabilities: vec!["jit".into()],
            required_features: Vec::new(),
            allowed_symbols: Vec::new(),
            timeout_ms: None,
            stage_timeout_ms: None,
            isolation: OrcIsolation::Executor,
            materialization: OrcMaterialization::Eager,
            experimental_effects: false,
            production_lints: false,
        }
    }

    #[test]
    fn executor_health_requires_the_orc_feature_and_schema() {
        let healthy = format!(
            "{{\"schema\":\"{}\",\"orc_jit\":true}}",
            ORC_EXECUTOR_HEALTH_SCHEMA
        );
        assert_eq!(validate_orc_executor_health(true, &healthy, ""), Ok(()));
        assert!(validate_orc_executor_health(
            true,
            "{\"schema\":\"reml.execution.orc-executor-health/1\",\"orc_jit\":false}",
            ""
        )
        .unwrap_err()
        .contains("without the orc-jit feature"));
        assert!(validate_orc_executor_health(true, "{}", "")
            .unwrap_err()
            .contains("schema mismatch"));
    }

    #[test]
    fn symbol_allowlist_rejects_unknown_symbols() {
        let ir = "declare i64 @reml_box_i64(i64)\ndeclare void @undeclared_host_api()";
        assert_eq!(
            validate_symbol_allowlist(ir, &[]).unwrap_err(),
            vec!["undeclared_host_api"]
        );
    }

    #[test]
    fn default_allowlist_includes_pure_standard_library_runtime_symbols() {
        let ir = concat!(
            "declare i1 @string_eq(ptr, ptr)\n",
            "declare void @reml_string_retain({ptr, i64})\n",
            "declare void @reml_string_release({ptr, i64})\n",
            "declare ptr @reml_std_parse_run(ptr, ptr, ptr)\n",
            "declare {ptr, ptr} @reml_private_parse_run_with_span_v1(ptr, ptr, ptr)\n",
            "declare i1 @reml_private_parse_result_recovered_v1({ptr, ptr})\n",
            "declare i1 @reml_std_parse_result_release({ptr, ptr})\n",
            "declare i1 @reml_std_parse_result_retain({ptr, ptr})\n",
            "declare void @reml_std_parse_parser_release(ptr)\n",
            "declare i1 @reml_std_parse_run_config_release_v1(ptr)\n",
            "declare ptr @reml_std_parse_parse_limits_retain_v1(ptr)\n",
            "declare i1 @reml_std_parse_parse_limits_release_v1(ptr)\n",
            "declare i32 @string_compare(ptr, ptr)\n",
            "declare ptr @reml_std_collections_map_empty_map()\n",
            "declare ptr @reml_std_collections_set_empty_set()\n",
            "declare void @reml_std_collections_set_retain_v1(ptr)\n",
            "declare void @reml_std_collections_set_release_v1(ptr)\n",
            "declare i64 @std_u002Eparse_u002Eparse_i64(ptr)\n",
            "declare ptr @reml_option_some(ptr)\n",
            "declare ptr @reml_option_payload(ptr)\n",
            "declare ptr @reml_take_ctor_payload_Some(ptr)\n",
        );
        assert_eq!(validate_symbol_allowlist(ir, &[]), Ok(()));
    }

    #[test]
    fn sanitized_macos_executor_environment_disables_nano_allocator_only_at_startup() {
        let options = options();
        let environment = executor_environment(&options);
        if cfg!(target_os = "macos") {
            assert_eq!(
                environment.get("MallocNanoZone").map(String::as_str),
                Some("0")
            );
            assert_eq!(
                environment
                    .get(ORC_INTERNAL_SANITIZE_MALLOC_ENV)
                    .map(String::as_str),
                Some("1")
            );
            assert!(environment.contains_key("TMPDIR"));
            assert!(environment.contains_key("LC_ALL"));
        } else {
            assert!(!environment.contains_key(ORC_INTERNAL_SANITIZE_MALLOC_ENV));
        }
    }

    #[test]
    fn entry_abi_mismatch_is_rejected_before_materialization() {
        assert_eq!(
            validate_entry_abi("define i64 @main() { ret i64 0 }", "main")
                .unwrap_err()
                .kind,
            EntryAbiErrorKind::ReturnType
        );
    }

    #[test]
    fn entry_abi_parser_accepts_formatting_attributes_and_quoted_name() {
        let ir = r#"
@description = private constant [24 x i8] c"define i64 @main() {}\00"
declare i32 @main(i32, ptr)

define dso_local ccc noundef i32
@"main"(
  i32 noundef %argc,
  ptr nocapture readonly %argv
) #0 {
  ret i32 0
}
"#;
        assert_eq!(validate_entry_abi(ir, "main"), Ok(()));
    }

    #[test]
    fn entry_abi_parser_rejects_alias_declaration_and_structural_mismatches() {
        let not_a_definition = r#"
declare i32 @main(i32, ptr)
@main_alias = alias i32 (i32, ptr), ptr @other
@text = private constant [32 x i8] c"define i32 @main(i32, ptr)\00"
"#;
        assert_eq!(
            validate_entry_abi(not_a_definition, "main")
                .unwrap_err()
                .kind,
            EntryAbiErrorKind::MissingDefinition
        );

        let cases = [
            (
                "define fastcc i32 @main(i32 %argc, ptr %argv) { ret i32 0 }",
                EntryAbiErrorKind::CallingConvention,
            ),
            (
                "define i64 @main(i32 %argc, ptr %argv) { ret i64 0 }",
                EntryAbiErrorKind::ReturnType,
            ),
            (
                "define i32 @main(i32 %argc) { ret i32 0 }",
                EntryAbiErrorKind::Arity,
            ),
            (
                "define i32 @main(i64 %argc, ptr %argv) { ret i32 0 }",
                EntryAbiErrorKind::ParameterType,
            ),
            (
                "define i32 @main(i32 %argc, i8** %argv) { ret i32 0 }",
                EntryAbiErrorKind::ParameterType,
            ),
            (
                "target datalayout = \"e-p:32:32\"\ndefine i32 @main(i32 %argc, ptr %argv) { ret i32 0 }",
                EntryAbiErrorKind::PointerWidth,
            ),
        ];
        for (ir, expected) in cases {
            assert_eq!(validate_entry_abi(ir, "main").unwrap_err().kind, expected);
        }
    }

    #[test]
    fn runtime_panics_are_reported_as_program_diagnostics() {
        let diagnostics = classify_program_stderr("PANIC: Runtime Error: expected fixture");
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].code, "execution.program.panic");
        assert!(classify_program_stderr("LLVM materialization failed").is_empty());
    }

    #[test]
    fn native_symbols_require_a_capability_and_an_explicit_declaration() {
        let mut options = OrcOptions {
            source: PathBuf::from("main.reml"),
            source_modules: Vec::new(),
            manifest: None,
            frontend_arguments: Vec::new(),
            source_label: None,
            compiler_version: "0".into(),
            profile: ExecutionProfileId::Normal,
            target: "native".into(),
            program_args: Vec::new(),
            environment: BTreeMap::new(),
            inherit_environment: false,
            capabilities: Vec::new(),
            required_features: Vec::new(),
            allowed_symbols: vec!["puts".into()],
            timeout_ms: None,
            stage_timeout_ms: None,
            isolation: OrcIsolation::Executor,
            materialization: OrcMaterialization::Eager,
            experimental_effects: false,
            production_lints: false,
        };
        assert_eq!(
            policy_symbols(&options).unwrap_err().0,
            "execution.capability.denied"
        );
        options.capabilities.push("ffi".into());
        assert_eq!(policy_symbols(&options).unwrap(), vec!["puts"]);
    }

    #[cfg(feature = "orc-jit")]
    #[test]
    fn executes_a_trivial_module_in_process() {
        let ir = r#"
            define i32 @main(i32 %argc, ptr %argv) {
            entry:
              ret i32 7
            }
        "#;
        assert_eq!(run_ir(ir, "main", &[]).unwrap(), 7);
    }

    #[cfg(feature = "orc-jit")]
    #[test]
    fn executes_a_trivial_module_with_lazy_materialization() {
        let ir = r#"
            define i32 @main(i32 %argc, ptr %argv) {
            entry:
              ret i32 9
            }
        "#;
        assert_eq!(run_ir_lazy(ir, "main", &[]).unwrap(), 9);
    }

    #[cfg(feature = "orc-jit")]
    #[test]
    fn releases_resource_trackers_across_100_requests() {
        let ir = r#"
            define i32 @main(i32 %argc, ptr %argv) {
            entry:
              ret i32 0
            }
        "#;
        for _ in 0..100 {
            assert_eq!(run_ir(ir, "main", &[]).unwrap(), 0);
        }
    }

    #[cfg(feature = "orc-jit")]
    #[test]
    fn session_isolates_generations_and_continues_after_a_failed_transaction() {
        let module =
            |value| format!("define i32 @main(i32 %argc, ptr %argv) {{ ret i32 {value} }}");
        let mut session = OrcSession::new().unwrap();
        assert_eq!(
            session.add_and_run(&module(1), "main", &[]).unwrap(),
            (1, 1)
        );
        assert!(session.add_and_run("invalid llvm", "main", &[]).is_err());
        assert_eq!(
            session.add_and_run(&module(2), "main", &[]).unwrap(),
            (2, 2)
        );
    }

    #[cfg(feature = "orc-jit")]
    #[test]
    fn plugin_bootstrap_resolves_through_the_plugin_allowlist() {
        let ir = r#"
            declare i1 @reml_std_system_runtime_bootstrap_plugin(ptr)
            define i32 @main(i32 %argc, ptr %argv) {
              %ok = call i1 @reml_std_system_runtime_bootstrap_plugin(ptr null)
              %status = zext i1 %ok to i32
              ret i32 %status
            }
        "#;
        assert!(run_ir(ir, "main", &[]).unwrap_err().contains("not allowed"));
        let mut options = options();
        options.capabilities.push("plugin".into());
        let allowed = policy_symbols(&options).unwrap();
        assert_eq!(run_ir_with_symbols(ir, "main", &[], &allowed).unwrap(), 0);
        assert_eq!(
            run_ir_lazy_with_symbols(ir, "main", &[], &allowed).unwrap(),
            0
        );
    }
}
