//! Shared orchestration for Reml execution engines.

use reml_contracts::execution::{
    native_launch_capabilities, validate_execution_feature_requirements, ExecutionCacheStatus,
    ExecutionCompatibility, ExecutionDiagnostic, ExecutionEngineId, ExecutionOutcome,
    ExecutionProfileId, ExecutionRequest, ExecutionStageTiming, ExecutionTerminationKind,
    AUDIO_DEVICE_ENV, C_BORROW_CAPABILITY_ID, C_BORROW_GRANT_ENV, NATIVE_LAUNCH_CAPABILITIES_ENV,
};
use reml_mir::CapabilityStage;
use reml_runtime_core::audit::standard_io::{
    Event as IoAudit, LIMIT_BYTES as IO_AUDIT_LIMIT, PATH_ENV as IO_AUDIT_PATH_ENV,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(unix)]
use std::sync::atomic::{AtomicI32, Ordering};

pub mod architecture;
pub mod cache;
pub mod native_aot;
pub(crate) mod native_links;
pub mod project;
pub mod registry;
pub mod source_input;
pub mod testing;
pub mod toolchain;

mod engines;

/// コマンドとデバッガが使う実行環境の観測値。
pub mod inspection {
    pub use crate::engines::native_fixture_profiles::read_audit;
    pub use crate::engines::toolchain_audit;
}

/// Public compatibility API for the AOT engine.
pub mod compile_run {
    pub use crate::engines::compile_run::*;
}
/// Public compatibility API for the Component Model engine.
pub mod component_wasm {
    pub use crate::engines::component_wasm::*;
}
/// Public compatibility API for the Core Wasm engine.
pub mod core_wasm {
    pub use crate::engines::core_wasm::*;
}
/// Public compatibility API for the LLVM lli engine.
pub mod lli {
    pub use crate::engines::lli::*;
}
/// Public compatibility API for the MIR interpreter engine.
pub mod mir_run {
    pub use crate::engines::mir_run::*;
}
/// Public compatibility API for the LLVM ORC engine.
pub mod orc {
    pub use crate::engines::orc::*;
}
/// Public compatibility API for the WASI component engine.
pub mod wasi_component {
    pub use crate::engines::wasi_component::*;
}

pub const AOT_STAGE_ORDER: &[&str] = &["frontend", "backend", "llvm_object", "link"];
pub const DEFAULT_OUTPUT_CAPTURE_LIMIT_BYTES: usize = 1024 * 1024;

pub(crate) fn frontend_emitted_mir_with_warnings(
    status: std::process::ExitStatus,
    mir_path: &Path,
) -> bool {
    status.code() == Some(reml_contracts::cli::FRONTEND_WARNING_EXIT_CODE) && mir_path.is_file()
}

pub(crate) fn frontend_warning_diagnostics(stdout: &[u8]) -> Vec<ExecutionDiagnostic> {
    let mut diagnostics = sanitized_frontend_diagnostics(
        stdout,
        "execution.frontend.warning",
        "frontend completed with warnings",
    );
    for diagnostic in &mut diagnostics {
        diagnostic
            .details
            .insert("severity".into(), json!("warning"));
    }
    diagnostics
}

pub(crate) fn sanitized_frontend_diagnostics(
    stdout: &[u8],
    fallback_code: &str,
    fallback_message: &str,
) -> Vec<ExecutionDiagnostic> {
    let (diagnostics, truncated) = match serde_json::from_slice::<serde_json::Value>(stdout) {
        Ok(mut output) => match output.get_mut("diagnostics").map(Value::take) {
            Some(Value::Array(diagnostics)) => (diagnostics, false),
            _ => (Vec::new(), false),
        },
        Err(_) => (complete_diagnostics(stdout), true),
    };
    let mut extracted = diagnostics
        .iter()
        .map(|diagnostic| {
            let code = diagnostic
                .get("code")
                .and_then(serde_json::Value::as_str)
                .unwrap_or(fallback_code);
            let message = diagnostic
                .get("message")
                .and_then(serde_json::Value::as_str)
                .unwrap_or(fallback_message);
            let location = diagnostic.get("location");
            let file = location
                .and_then(|value| value.get("file"))
                .and_then(serde_json::Value::as_str);
            let line = location
                .and_then(|value| value.get("line"))
                .and_then(serde_json::Value::as_u64);
            let column = location
                .and_then(|value| value.get("column"))
                .and_then(serde_json::Value::as_u64);
            let message = match (file, line, column) {
                (Some(file), Some(line), Some(column)) => {
                    format!("{file}:{line}:{column}: {message}")
                }
                _ => message.to_owned(),
            };
            let related = diagnostic
                .get("secondary")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|label| {
                    let span = label.get("span")?;
                    Some(json!({
                        "file": span.get("file")?.as_str()?,
                        "line": span.get("start_line")?.as_u64()?,
                        "column": span.get("start_col")?.as_u64()?,
                        "message": label.get("message")?.as_str()?,
                    }))
                })
                .collect::<Vec<_>>();
            let mut details = std::collections::BTreeMap::new();
            if !related.is_empty() {
                details.insert("related".into(), json!(related));
            }
            if let Some(requirement) = diagnostic
                .get("extensions")
                .and_then(|extensions| extensions.get("capability.requirement"))
                .filter(|requirement| requirement.is_object())
            {
                details.insert("capability_requirement".into(), requirement.clone());
            }
            if let Some(extensions) = diagnostic.get("extensions") {
                if code.starts_with("config.compat.") || code == "config.feature.mismatch" {
                    if let Some(config) = extensions.get("config") {
                        details.insert("config".into(), config.clone());
                    }
                }
                if let Some(config) = extensions
                    .get("config")
                    .filter(|value| value["source"] == "manifest")
                {
                    details.insert(
                        "manifest".into(),
                        json!({
                            "path": config["path"],
                            "key_path": config["key_path"],
                        }),
                    );
                }
                if let Some(source) = extensions.get("manifest.source_declaration") {
                    details.insert("source_declaration".into(), source.clone());
                }
                if let Some(dsl) = extensions.get("manifest.dsl") {
                    details.insert("dsl".into(), dsl.clone());
                }
                if let Some(comparison) = extensions.get("manifest.comparison") {
                    details.insert("comparison".into(), comparison.clone());
                }
            }
            let manifest_stage = diagnostic
                .get("stage")
                .and_then(serde_json::Value::as_str)
                .filter(|stage| {
                    matches!(
                        *stage,
                        "manifest_read"
                            | "manifest_decode"
                            | "manifest_validation"
                            | "manifest_dsl"
                            | "manifest_effective"
                    )
                });
            let stage = if code.starts_with("config.compat.") || code == "config.feature.mismatch" {
                "manifest_effective"
            } else {
                manifest_stage.unwrap_or("frontend")
            };
            ExecutionDiagnostic {
                code: code.into(),
                message,
                stage: Some(stage.into()),
                details,
            }
        })
        .collect::<Vec<_>>();
    if extracted.is_empty() {
        vec![ExecutionDiagnostic {
            code: fallback_code.into(),
            message: fallback_message.into(),
            stage: Some("frontend".into()),
            details: Default::default(),
        }]
    } else {
        if truncated {
            extracted.push(ExecutionDiagnostic {
                code: "execution.frontend.diagnostics_truncated".into(),
                message: format!(
                    "only the first {} diagnostics are shown; run `reml check` to see all of them",
                    extracted.len()
                ),
                stage: Some("frontend".into()),
                details: Default::default(),
            });
        }
        extracted
    }
}

/// Reads the diagnostics that precede the cut in frontend output longer than the capture limit.
fn complete_diagnostics(stdout: &[u8]) -> Vec<Value> {
    const KEY: &[u8] = b"\"diagnostics\":";
    let Some(start) = stdout.windows(KEY.len()).position(|bytes| bytes == KEY) else {
        return Vec::new();
    };
    let mut rest = stdout[start + KEY.len()..].trim_ascii_start();
    let mut separator = b'[';
    let mut diagnostics = Vec::new();
    while let Some(items) = rest.strip_prefix(&[separator]) {
        let mut values = serde_json::Deserializer::from_slice(items).into_iter::<Value>();
        let Some(Ok(diagnostic)) = values.next() else {
            break;
        };
        rest = items[values.byte_offset()..].trim_ascii_start();
        diagnostics.push(diagnostic);
        separator = b',';
    }
    diagnostics
}

/// 実行結果にもフロントエンドと同じ設定値・項目別出所を記録する。
pub(crate) fn frontend_config_audit(stdout: &[u8]) -> Option<Value> {
    let output: Value = serde_json::from_slice(stdout).ok()?;
    let config = output.pointer("/summary/stats/run_config/extensions/config")?;
    if config["compatibility_source"] == "default" {
        return None;
    }
    Some(json!({
        "event": "execution.config_compatibility",
        "compatibility": config.get("compatibility")?,
        "sources": config.get("compatibility_sources")?,
        "profile": config["compatibility_profile"],
    }))
}

/// Builds a logical trait witness audit value from the engine's MIR with source spans excluded.
/// MIR and AOT record the same event so exit values and mappings from slots to proofs can be compared.
pub(crate) fn trait_witness_audit_event(mir: &[u8]) -> Option<serde_json::Value> {
    let module: serde_json::Value = serde_json::from_slice(mir).ok()?;
    let dict_refs = module.get("dict_refs")?.as_array()?;
    let mut slots = dict_refs
        .iter()
        .map(|dict_ref| {
            json!({
                "obligation_slot": dict_ref.get("id"),
                "impl_identity": dict_ref.get("impl_id"),
                "requirements": dict_ref.get("requirements"),
                "ty": dict_ref.get("ty"),
                "witness": dict_ref.get("witness"),
            })
        })
        .collect::<Vec<_>>();
    slots.sort_by_key(|slot| {
        slot.get("obligation_slot")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(u64::MAX)
    });
    let payload = json!({
        "schema": "reml.execution-trait-witness-audit/1",
        "slots": slots,
    });
    let digest = format!("{:x}", Sha256::digest(serde_json::to_vec(&payload).ok()?));
    Some(json!({
        "event": "execution.trait_witness",
        "logical_witness_sha256": digest,
        "payload": payload,
    }))
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct AotCommand {
    pub stage: String,
    pub program: PathBuf,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct AotLanePlan {
    pub request: ExecutionRequest,
    pub stages: Vec<AotCommand>,
    pub executable: PathBuf,
}

fn rejected(
    plan: &AotLanePlan,
    expected: &ExecutionCompatibility,
    code: &str,
    message: impl Into<String>,
) -> ExecutionOutcome {
    ExecutionOutcome {
        compatibility: expected.clone(),
        engine: plan.request.engine,
        profile: plan.request.profile,
        target: plan.request.target.clone(),
        termination: ExecutionTerminationKind::Rejected,
        exit_status: None,
        signal: None,
        stdout: String::new(),
        stderr: String::new(),
        diagnostics: vec![ExecutionDiagnostic {
            code: code.into(),
            message: message.into(),
            stage: None,
            details: Default::default(),
        }],
        audit: Vec::new(),
        timings: Vec::new(),
        artifact_directory: None,
        cache_key: None,
        cache_status: ExecutionCacheStatus::Disabled,
    }
}

fn rejected_with_diagnostic(
    plan: &AotLanePlan,
    expected: &ExecutionCompatibility,
    diagnostic: ExecutionDiagnostic,
) -> ExecutionOutcome {
    let mut outcome = rejected(plan, expected, &diagnostic.code, diagnostic.message.clone());
    outcome.diagnostics = vec![diagnostic];
    outcome
}

fn aot_program_environment(
    request: &ExecutionRequest,
    test_io_fixture: bool,
) -> std::collections::BTreeMap<String, String> {
    let mut environment = request.environment.clone();
    set_native_launch_capabilities(&mut environment, &request.capabilities);
    for (key, value) in [
        (
            "REML_STANDARD_IO_HOST_V1",
            match request.profile {
                ExecutionProfileId::Normal | ExecutionProfileId::Debug => "filesystem",
                _ => "restricted",
            },
        ),
        ("REML_TEST_IO_FIXTURE_V1", ""),
        ("REML_TEST_IO_AUDIT_V1", ""),
    ] {
        if key == "REML_STANDARD_IO_HOST_V1" || !test_io_fixture {
            environment.retain(|name, _| !name.eq_ignore_ascii_case(key));
            environment.insert(key.into(), value.into());
        }
    }
    environment
}

fn set_native_launch_capabilities(
    environment: &mut std::collections::BTreeMap<String, String>,
    capabilities: &[String],
) {
    environment.retain(|name, _| !name.eq_ignore_ascii_case(NATIVE_LAUNCH_CAPABILITIES_ENV));
    environment.insert(
        NATIVE_LAUNCH_CAPABILITIES_ENV.into(),
        native_launch_capabilities(capabilities),
    );
    environment.retain(|name, _| !name.eq_ignore_ascii_case(C_BORROW_GRANT_ENV));
    let grant = if capabilities.iter().any(|id| id == C_BORROW_CAPABILITY_ID) {
        format!(
            "{C_BORROW_CAPABILITY_ID}@{}",
            CapabilityStage::Stable.as_str()
        )
    } else {
        String::new()
    };
    environment.insert(C_BORROW_GRANT_ENV.into(), grant);
    // プログラムの環境を隔離していても、音声の入出力先は起動元の指定に従う。
    // 伝えないと、仮想の機器を選んだつもりで実機を開いてしまう。
    environment.retain(|name, _| !name.eq_ignore_ascii_case(AUDIO_DEVICE_ENV));
    if let Some(device) = std::env::var_os(AUDIO_DEVICE_ENV) {
        environment.insert(
            AUDIO_DEVICE_ENV.into(),
            device.to_string_lossy().into_owned(),
        );
    }
}

fn aot_program_output(
    executable: &Path,
    request: &ExecutionRequest,
    test_io_fixture: bool,
    audit: &mut Vec<Value>,
) -> std::io::Result<CommandOutput> {
    let mut environment = aot_program_environment(request, test_io_fixture);
    let mut sidecar = tempfile::NamedTempFile::new();
    environment.retain(|key, _| !key.eq_ignore_ascii_case(IO_AUDIT_PATH_ENV));
    environment.insert(
        IO_AUDIT_PATH_ENV.into(),
        sidecar
            .as_ref()
            .ok()
            .and_then(|file| file.path().to_str())
            .unwrap_or_default()
            .into(),
    );
    let output = command_output(
        executable,
        &request.args,
        Some((&environment, request.inherit_environment)),
        request.timeout_ms,
        true,
    );
    if let Ok(output) = &output {
        audit.push(output_capture_audit(output));
        let result = match &mut sidecar {
            Ok(file) if file.path().to_str().is_some() => {
                read_standard_io_audit(file.as_file_mut(), audit)
            }
            Ok(_) => Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "標準Io監査の格納先をUTF-8で表現できません",
            )),
            Err(error) => Err(std::io::Error::other(error.to_string())),
        };
        if let Err(error) = result {
            audit.push(json!({"event": "execution.standard_io_audit_unavailable", "message": error.to_string()}));
        }
    }
    output
}

fn read_standard_io_audit(file: &mut std::fs::File, audit: &mut Vec<Value>) -> std::io::Result<()> {
    use std::io::Read;

    let mut bytes = Vec::new();
    file.take((IO_AUDIT_LIMIT + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > IO_AUDIT_LIMIT {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "標準Io監査が保存上限を超えました",
        ));
    }
    for line in bytes
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
    {
        let event: IoAudit = serde_json::from_slice(line)?;
        audit.push(json!(event));
    }
    Ok(())
}

pub(crate) fn run_cached_aot(
    request: &ExecutionRequest,
    expected: &ExecutionCompatibility,
    executable: &std::path::Path,
    cache_key: &str,
) -> ExecutionOutcome {
    let plan = AotLanePlan {
        request: request.clone(),
        stages: Vec::new(),
        executable: executable.to_path_buf(),
    };
    if let Err(error) = request.compatibility.validate_against(expected) {
        return rejected(
            &plan,
            expected,
            error.code(),
            "execution compatibility mismatch",
        );
    }
    if request.engine != ExecutionEngineId::Aot {
        return rejected(
            &plan,
            expected,
            "execution.aot.engine_required",
            "AOT cache requires engine=aot",
        );
    }
    if let Err(diagnostic) = validate_execution_policy(request) {
        return rejected_with_diagnostic(&plan, expected, diagnostic);
    }
    let mut audit = vec![json!({
        "event": "execution.started",
        "engine": "aot",
        "profile": profile_name(request.profile),
        "cache": "hit",
        "cache_key": &cache_key[..cache_key.len().min(12)],
    })];
    let started = Instant::now();
    let output = aot_program_output(executable, request, false, &mut audit);
    let timings = vec![ExecutionStageTiming {
        stage: "execute".into(),
        elapsed_ns: u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX),
    }];
    match output {
        Ok(output) if output.timed_out => ExecutionOutcome {
            compatibility: expected.clone(),
            engine: ExecutionEngineId::Aot,
            profile: request.profile,
            target: request.target.clone(),
            termination: ExecutionTerminationKind::TimedOut,
            exit_status: output.status.code(),
            signal: exit_signal(&output.status),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            diagnostics: vec![ExecutionDiagnostic {
                code: "execution.aot.timed_out".into(),
                message: "cached program execution timed out".into(),
                stage: Some("execute".into()),
                details: Default::default(),
            }],
            audit,
            timings,
            artifact_directory: None,
            cache_key: Some(cache_key.into()),
            cache_status: ExecutionCacheStatus::Hit,
        },
        Ok(output) => {
            audit.push(json!({"event": "execution.completed", "engine": "aot", "cache": "hit"}));
            let mut stderr = String::from_utf8_lossy(&output.stderr).into_owned();
            let diagnostics = program_diagnostics(&mut stderr, output.status.code(), "execute");
            ExecutionOutcome {
                compatibility: expected.clone(),
                engine: ExecutionEngineId::Aot,
                profile: request.profile,
                target: request.target.clone(),
                termination: if exit_signal(&output.status).is_some() {
                    ExecutionTerminationKind::Signaled
                } else {
                    ExecutionTerminationKind::Exited
                },
                exit_status: output.status.code(),
                signal: exit_signal(&output.status),
                stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                stderr,
                diagnostics,
                audit,
                timings,
                artifact_directory: None,
                cache_key: Some(cache_key.into()),
                cache_status: ExecutionCacheStatus::Hit,
            }
        }
        Err(error) => ExecutionOutcome {
            compatibility: expected.clone(),
            engine: ExecutionEngineId::Aot,
            profile: request.profile,
            target: request.target.clone(),
            termination: ExecutionTerminationKind::InternalFailure,
            exit_status: None,
            signal: None,
            stdout: String::new(),
            stderr: error.to_string(),
            diagnostics: vec![ExecutionDiagnostic {
                code: "execution.aot.launch_failed".into(),
                message: "cached executable could not be started".into(),
                stage: Some("execute".into()),
                details: Default::default(),
            }],
            audit,
            timings,
            artifact_directory: None,
            cache_key: Some(cache_key.into()),
            cache_status: ExecutionCacheStatus::Hit,
        },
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

pub(crate) fn validate_execution_policy(
    request: &ExecutionRequest,
) -> Result<(), ExecutionDiagnostic> {
    if let Some(target_contract) = &request.target_contract {
        if let Err(code) = target_contract.validate() {
            return Err(ExecutionDiagnostic {
                code: code.into(),
                message: "execution target contract is invalid".into(),
                stage: Some("policy".into()),
                details: std::collections::BTreeMap::from([(
                    "canonical_target".into(),
                    serde_json::Value::String(target_contract.canonical_target.clone()),
                )]),
            });
        }
        if request.target != target_contract.canonical_target {
            return Err(ExecutionDiagnostic {
                code: "execution.target.contract_mismatch".into(),
                message: format!(
                    "request target {} differs from target contract {}",
                    request.target, target_contract.canonical_target
                ),
                stage: Some("policy".into()),
                details: Default::default(),
            });
        }
        if target_contract.architecture
            == reml_contracts::execution::ExecutionTargetArchitecture::Wasm32
        {
            return Err(ExecutionDiagnostic {
                code: "execution.target.pipeline_unavailable".into(),
                message: "Wasm execution requires the target-aware artifact pipeline".into(),
                stage: Some("policy".into()),
                details: Default::default(),
            });
        }
    }
    if !target_matches_host(&request.target) {
        return Err(ExecutionDiagnostic {
            code: "execution.target.not_host".into(),
            message: format!("target {} is not executable on this host", request.target),
            stage: Some("policy".into()),
            details: Default::default(),
        });
    }
    let native_or_ffi = request
        .capabilities
        .iter()
        .any(|value| value == "native" || value == "ffi" || value == "dynamic_library");
    if matches!(
        request.profile,
        ExecutionProfileId::Deterministic | ExecutionProfileId::Const
    ) && native_or_ffi
    {
        return Err(ExecutionDiagnostic {
            code: "execution.capability.denied".into(),
            message: "selected profile denies native, FFI, and dynamic library capabilities".into(),
            stage: Some("policy".into()),
            details: Default::default(),
        });
    }
    if request.profile == ExecutionProfileId::Const
        && request.capabilities.iter().any(|value| value == "jit")
    {
        return Err(ExecutionDiagnostic {
            code: "execution.capability.denied".into(),
            message: "const profile denies JIT capability".into(),
            stage: Some("policy".into()),
            details: Default::default(),
        });
    }
    if let Err(error) =
        validate_execution_feature_requirements(request.engine, &request.required_features)
    {
        return Err(ExecutionDiagnostic {
            code: error.code.into(),
            message: error.message(request.engine),
            stage: Some("feature_preflight".into()),
            details: error.diagnostic_details(request.engine),
        });
    }
    Ok(())
}

fn mir_uses_filesystem_operation(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Object(object) => {
            let is_filesystem_ident = object
                .get("ident")
                .and_then(serde_json::Value::as_object)
                .and_then(|ident| ident.get("name"))
                .and_then(serde_json::Value::as_str)
                .is_some_and(|name| {
                    matches!(
                        name,
                        "std.io.read_text"
                            | "std.io.write_text"
                            | "std.io.write_text_with_options"
                            | "std.io.append_text"
                            | "std.io.with_lines"
                            | "std.io.fs.same_file"
                            | "std.io.fs.inspect_symlink"
                            | "std.io.fs.open_root"
                            | "std.io.fs.open_under"
                            | "std.io.fs.copy_file"
                            | "std.io.fs.move_path"
                            | "std.io.fs.atomic_replace"
                            | "std.io.fs.write_atomic"
                            | "std.io.fs.with_atomic_writer"
                            | "std.io.fs.exists"
                    )
                });
            is_filesystem_ident || object.values().any(mir_uses_filesystem_operation)
        }
        serde_json::Value::Array(values) => values.iter().any(mir_uses_filesystem_operation),
        _ => false,
    }
}

fn validate_aot_mir_capabilities(request: &ExecutionRequest) -> Option<ExecutionDiagnostic> {
    if request
        .capabilities
        .iter()
        .any(|value| value == "filesystem")
    {
        return None;
    }
    let mir = std::fs::read(&request.mir_path).ok()?;
    let module = serde_json::from_slice::<serde_json::Value>(&mir).ok()?;
    mir_uses_filesystem_operation(&module).then(|| ExecutionDiagnostic {
        code: "execution.capability.denied".into(),
        message: "filesystem operations require the filesystem capability".into(),
        stage: Some("capability_preflight".into()),
        details: std::collections::BTreeMap::from([(
            "required_capability".into(),
            serde_json::Value::String("filesystem".into()),
        )]),
    })
}

fn target_matches_host(target: &str) -> bool {
    if target == "native" {
        return true;
    }
    let arch = std::env::consts::ARCH;
    let os_matches = match std::env::consts::OS {
        "macos" => target.contains("macos") || target.contains("apple-darwin"),
        "linux" => target.contains("linux"),
        "windows" => target.contains("windows") || target.contains("pc-windows"),
        os => target.contains(os),
    };
    target.contains(arch) && os_matches
}

pub(crate) struct CommandOutput {
    pub(crate) status: std::process::ExitStatus,
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
    pub(crate) timed_out: bool,
    pub(crate) stdout_total_bytes: u64,
    pub(crate) stderr_total_bytes: u64,
}

fn read_bounded_and_drain(
    mut reader: impl std::io::Read,
    limit: usize,
) -> std::io::Result<(Vec<u8>, u64)> {
    let mut captured = Vec::with_capacity(limit.min(8192));
    let mut total = 0_u64;
    let mut chunk = [0_u8; 8192];
    loop {
        let read = reader.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        total = total.saturating_add(read as u64);
        let remaining = limit.saturating_sub(captured.len());
        captured.extend_from_slice(&chunk[..read.min(remaining)]);
    }
    Ok((captured, total))
}

pub(crate) fn output_capture_audit(output: &CommandOutput) -> serde_json::Value {
    let stream = |captured: usize, total: u64| {
        json!({
            "limit_bytes": DEFAULT_OUTPUT_CAPTURE_LIMIT_BYTES,
            "captured_bytes": captured,
            "discarded_bytes": total.saturating_sub(captured as u64),
            "complete": total == captured as u64,
        })
    };
    json!({
        "event": "execution.output_capture",
        "policy": "truncate_and_report",
        "stdout": stream(output.stdout.len(), output.stdout_total_bytes),
        "stderr": stream(output.stderr.len(), output.stderr_total_bytes),
    })
}

pub(crate) fn command_output(
    program: &std::path::Path,
    args: &[String],
    environment: Option<(&std::collections::BTreeMap<String, String>, bool)>,
    timeout_ms: Option<u64>,
    forward_signals: bool,
) -> std::io::Result<CommandOutput> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some((environment, inherit)) = environment {
        if !inherit {
            command.env_clear();
        }
        command.envs(environment);
    }
    configure_process_group(&mut command, forward_signals);
    let mut child = command.spawn()?;
    let _signal_guard = SignalForwardGuard::install(&child, forward_signals);
    let stdout = child.stdout.take().expect("stdout was configured as piped");
    let stderr = child.stderr.take().expect("stderr was configured as piped");
    let stdout_reader = thread::spawn(move || {
        read_bounded_and_drain(stdout, DEFAULT_OUTPUT_CAPTURE_LIMIT_BYTES).unwrap_or_default()
    });
    let stderr_reader = thread::spawn(move || {
        read_bounded_and_drain(stderr, DEFAULT_OUTPUT_CAPTURE_LIMIT_BYTES).unwrap_or_default()
    });
    let deadline = timeout_ms.map(|value| Instant::now() + Duration::from_millis(value));
    let (status, timed_out) = loop {
        if let Some(status) = child.try_wait()? {
            break (status, false);
        }
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            terminate_child(&mut child, forward_signals)?;
            break (child.wait()?, true);
        }
        thread::sleep(Duration::from_millis(5));
    };
    let (stdout, stdout_total_bytes) = stdout_reader.join().unwrap_or_default();
    let (stderr, stderr_total_bytes) = stderr_reader.join().unwrap_or_default();
    Ok(CommandOutput {
        status,
        stdout,
        stderr,
        timed_out,
        stdout_total_bytes,
        stderr_total_bytes,
    })
}

#[cfg(unix)]
static ACTIVE_CHILD_PROCESS_GROUP: AtomicI32 = AtomicI32::new(0);

#[cfg(unix)]
unsafe extern "C" {
    fn signal(signal: i32, handler: usize) -> usize;
    fn kill(process: i32, signal: i32) -> i32;
}

#[cfg(unix)]
extern "C" fn forward_signal(signal_number: i32) {
    let group = ACTIVE_CHILD_PROCESS_GROUP.load(Ordering::Relaxed);
    if group > 0 {
        // SAFETY: `kill` is async-signal-safe, and the negative PID targets only the same process group.
        unsafe {
            kill(-group, signal_number);
        }
    }
}

#[cfg(unix)]
struct SignalForwardGuard {
    previous_interrupt: usize,
    previous_terminate: usize,
}

#[cfg(unix)]
impl SignalForwardGuard {
    fn install(child: &std::process::Child, enabled: bool) -> Option<Self> {
        if !enabled {
            return None;
        }
        ACTIVE_CHILD_PROCESS_GROUP.store(child.id() as i32, Ordering::SeqCst);
        // SAFETY: The process-wide handler is installed only during execution and restored afterward. It uses only atomics and `kill`.
        let (previous_interrupt, previous_terminate) = unsafe {
            (
                signal(2, forward_signal as *const () as usize),
                signal(15, forward_signal as *const () as usize),
            )
        };
        Some(Self {
            previous_interrupt,
            previous_terminate,
        })
    }
}

#[cfg(unix)]
impl Drop for SignalForwardGuard {
    fn drop(&mut self) {
        ACTIVE_CHILD_PROCESS_GROUP.store(0, Ordering::SeqCst);
        // SAFETY: Restore the saved handler for the same signal used when it was installed.
        unsafe {
            signal(2, self.previous_interrupt);
            signal(15, self.previous_terminate);
        }
    }
}

#[cfg(not(unix))]
struct SignalForwardGuard;

#[cfg(not(unix))]
impl SignalForwardGuard {
    fn install(_child: &std::process::Child, _enabled: bool) -> Option<Self> {
        None
    }
}

#[cfg(unix)]
fn configure_process_group(command: &mut Command, enabled: bool) {
    use std::os::unix::process::CommandExt;
    if enabled {
        command.process_group(0);
    }
}

#[cfg(not(unix))]
fn configure_process_group(_command: &mut Command, _enabled: bool) {}

#[cfg(unix)]
fn terminate_child(child: &mut std::process::Child, process_group: bool) -> std::io::Result<()> {
    if process_group {
        // SAFETY: The child was spawned as the leader of a dedicated process group.
        let result = unsafe { kill(-(child.id() as i32), 9) };
        if result == 0 {
            return Ok(());
        }
    }
    child.kill()
}

#[cfg(not(unix))]
fn terminate_child(child: &mut std::process::Child, _process_group: bool) -> std::io::Result<()> {
    child.kill()
}

/// Runs the canonical AOT pipeline and normalizes the result into the shared engine outcome.
pub fn run_aot_lane(plan: &AotLanePlan, expected: &ExecutionCompatibility) -> ExecutionOutcome {
    run_aot_lane_mode(plan, expected, true, native_aot::NativeBackend::Llvm, false)
}

/// Runs the canonical AOT pipeline through linking and returns the unexecuted artifact.
pub fn run_aot_build_lane(
    plan: &AotLanePlan,
    expected: &ExecutionCompatibility,
) -> ExecutionOutcome {
    run_aot_lane_mode(
        plan,
        expected,
        false,
        native_aot::NativeBackend::Llvm,
        false,
    )
}

fn cgu_manifest_objects(plan: &AotLanePlan) -> Option<Vec<String>> {
    let manifest_path = plan.executable.with_file_name("cgu").join("manifest.json");
    let bytes = std::fs::read(manifest_path).ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    let objects: Vec<String> = value
        .get("objects")?
        .as_array()?
        .iter()
        .filter_map(|item| item.as_str().map(str::to_owned))
        .collect();
    if objects.is_empty() {
        None
    } else {
        Some(objects)
    }
}

pub(crate) fn run_aot_lane_mode(
    plan: &AotLanePlan,
    expected: &ExecutionCompatibility,
    execute: bool,
    backend: native_aot::NativeBackend,
    test_io_fixture: bool,
) -> ExecutionOutcome {
    if let Err(error) = plan.request.compatibility.validate_against(expected) {
        return rejected(
            plan,
            expected,
            error.code(),
            "execution compatibility mismatch",
        );
    }
    if plan.request.engine != ExecutionEngineId::Aot {
        return rejected(
            plan,
            expected,
            "execution.aot.engine_required",
            "AOT lane requires engine=aot",
        );
    }
    if let Err(diagnostic) = validate_execution_policy(&plan.request) {
        return rejected_with_diagnostic(plan, expected, diagnostic);
    }
    let actual_order: Vec<&str> = plan
        .stages
        .iter()
        .map(|stage| stage.stage.as_str())
        .collect();
    if actual_order != backend.stages() {
        return rejected(
            plan,
            expected,
            "execution.aot.pipeline_invalid",
            &format!("AOT stages must be {}", backend.stages().join(", ")),
        );
    }

    let mut timings = Vec::new();
    let mut frontend_warnings = Vec::new();
    let mut audit = vec![json!({
        "event": "execution.started",
        "engine": "aot",
        "profile": profile_name(plan.request.profile),
    })];
    let mut active_cgu_objects: Option<Vec<String>> = None;
    let mut extern_links = Vec::new();
    for stage in &plan.stages {
        if stage.stage == "llvm_object" && active_cgu_objects.is_some() {
            timings.push(ExecutionStageTiming {
                stage: stage.stage.clone(),
                elapsed_ns: 0,
            });
            audit.push(json!({
                "event": "execution.stage_completed",
                "stage": stage.stage,
                "skipped": "cgu_cache",
            }));
            continue;
        }
        let started = Instant::now();
        let bridge_source = plan.executable.with_file_name("module_c_abi.c");
        let mut link_with_bridge = None;
        if stage.stage == "link" {
            let needs_bridge = bridge_source
                .metadata()
                .is_ok_and(|metadata| metadata.len() != 0);
            if needs_bridge || active_cgu_objects.is_some() {
                let mut args = if let Some(objects) = active_cgu_objects.as_deref() {
                    let object_name = plan.executable.with_file_name(if cfg!(windows) {
                        "module.obj"
                    } else {
                        "module.o"
                    });
                    let object_str = object_name.to_string_lossy();
                    let mut expanded = Vec::with_capacity(stage.args.len() + objects.len());
                    for arg in &stage.args {
                        if arg == object_str.as_ref() {
                            expanded.extend(objects.iter().cloned());
                        } else {
                            expanded.push(arg.clone());
                        }
                    }
                    expanded
                } else {
                    stage.args.clone()
                };
                if needs_bridge {
                    args.insert(0, bridge_source.to_string_lossy().into_owned());
                    if cfg!(windows) {
                        let object = bridge_source.with_extension("obj");
                        args.insert(1, format!("/Fo:{}", object.display()));
                    }
                }
                link_with_bridge = Some(args);
            }
        }
        let mut args = link_with_bridge.as_deref().unwrap_or(&stage.args);
        let args_with_links: Vec<String>;
        let mut output = None;
        if stage.stage == "link" {
            // Try without the default frameworks first; fall back to the full link when
            // the program really needs them (undefined symbols).
            // `@link` names are added after that, so the ones the source asks for stay.
            let minimal = reml_llvm_backend::runtime_link::macos_minimal_link_args(args);
            if !extern_links.is_empty() {
                args_with_links = args.iter().chain(&extern_links).cloned().collect();
                args = &args_with_links;
            }
            if let Some(mut minimal) = minimal {
                minimal.extend(extern_links.iter().cloned());
                let attempt =
                    command_output(&stage.program, &minimal, None, stage.timeout_ms, false);
                if attempt.as_ref().is_ok_and(|result| result.status.success()) {
                    output = Some(attempt);
                }
            }
        }
        let output = output
            .unwrap_or_else(|| command_output(&stage.program, args, None, stage.timeout_ms, false));
        let elapsed_ns = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
        timings.push(ExecutionStageTiming {
            stage: stage.stage.clone(),
            elapsed_ns,
        });
        if let Ok(output) = &output {
            let mut capture = output_capture_audit(output);
            capture["stage"] = json!(stage.stage);
            audit.push(capture);
            if stage.stage == "frontend" {
                audit.extend(frontend_config_audit(&output.stdout));
            }
        }
        match output {
            Ok(output) if output.timed_out => {
                return ExecutionOutcome {
                    compatibility: expected.clone(),
                    engine: ExecutionEngineId::Aot,
                    profile: plan.request.profile,
                    target: plan.request.target.clone(),
                    termination: ExecutionTerminationKind::TimedOut,
                    exit_status: output.status.code(),
                    signal: exit_signal(&output.status),
                    stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                    stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
                    diagnostics: vec![ExecutionDiagnostic {
                        code: "execution.aot.timed_out".into(),
                        message: format!("{} stage timed out", stage.stage),
                        stage: Some(stage.stage.clone()),
                        details: Default::default(),
                    }],
                    audit,
                    timings,
                    artifact_directory: None,
                    cache_key: None,
                    cache_status: ExecutionCacheStatus::Disabled,
                };
            }
            Ok(output)
                if output.status.success()
                    || (stage.stage == "frontend"
                        && frontend_emitted_mir_with_warnings(
                            output.status,
                            Path::new(&plan.request.mir_path),
                        )) =>
            {
                audit.push(json!({
                    "event": "execution.stage_completed",
                    "stage": stage.stage,
                }));
                if stage.stage == "backend" {
                    active_cgu_objects = cgu_manifest_objects(plan);
                }
                if stage.stage == "frontend" {
                    if !output.status.success() {
                        frontend_warnings = frontend_warning_diagnostics(&output.stdout);
                    }
                    let diagnostic = reml_driver::preflight::unsupported_mir_engine_diagnostic(
                        Path::new(&plan.request.mir_path),
                        "aot",
                    )
                    .or_else(|| {
                        // 検査対象の read_text / write_text は、このテストではメモリ上で実行される。
                        if test_io_fixture {
                            None
                        } else {
                            validate_aot_mir_capabilities(&plan.request)
                        }
                    })
                    .or_else(|| {
                        let mir = Path::new(&plan.request.mir_path);
                        match native_links::link_arguments(mir, &plan.request.target) {
                            Ok(links) => {
                                extern_links = links;
                                None
                            }
                            Err(diagnostic) => Some(diagnostic),
                        }
                    });
                    if let Some(diagnostic) = diagnostic {
                        return ExecutionOutcome {
                            compatibility: expected.clone(),
                            engine: ExecutionEngineId::Aot,
                            profile: plan.request.profile,
                            target: plan.request.target.clone(),
                            termination: ExecutionTerminationKind::Rejected,
                            exit_status: Some(1),
                            signal: None,
                            stdout: String::new(),
                            stderr: String::new(),
                            diagnostics: vec![diagnostic],
                            audit,
                            timings,
                            artifact_directory: None,
                            cache_key: None,
                            cache_status: ExecutionCacheStatus::Disabled,
                        };
                    }
                }
            }
            Ok(output) => {
                let frontend_failure = stage.stage == "frontend";
                let stderr = String::from_utf8_lossy(&output.stderr);
                if matches!(stage.stage.as_str(), "backend" | "llvm_object") {
                    let mir_path = Path::new(&plan.request.mir_path);
                    let (diagnostics, stderr) =
                        asm_instruction_diagnostics(&stderr, mir_path, &stage.stage);
                    if !diagnostics.is_empty() {
                        return ExecutionOutcome {
                            compatibility: expected.clone(),
                            engine: ExecutionEngineId::Aot,
                            profile: plan.request.profile,
                            target: plan.request.target.clone(),
                            termination: ExecutionTerminationKind::Rejected,
                            exit_status: output.status.code(),
                            signal: exit_signal(&output.status),
                            stdout: String::new(),
                            stderr,
                            diagnostics,
                            audit,
                            timings,
                            artifact_directory: None,
                            cache_key: None,
                            cache_status: ExecutionCacheStatus::Disabled,
                        };
                    }
                }
                let stdlib_rejection = (stage.stage == "backend")
                    .then(|| stdlib_backend_rejection(&stderr))
                    .flatten();
                let unsupported = stdlib_rejection.is_some()
                    || (backend != native_aot::NativeBackend::Llvm
                        && stage.stage == "backend"
                        && output.status.code() == Some(native_aot::UNSUPPORTED_CODEGEN_EXIT));
                return ExecutionOutcome {
                    compatibility: expected.clone(),
                    engine: ExecutionEngineId::Aot,
                    profile: plan.request.profile,
                    target: plan.request.target.clone(),
                    termination: if frontend_failure || unsupported {
                        ExecutionTerminationKind::Rejected
                    } else {
                        ExecutionTerminationKind::InternalFailure
                    },
                    exit_status: output.status.code(),
                    signal: exit_signal(&output.status),
                    stdout: if frontend_failure {
                        String::new()
                    } else {
                        String::from_utf8_lossy(&output.stdout).into_owned()
                    },
                    stderr: stderr.to_string(),
                    diagnostics: if frontend_failure {
                        sanitized_frontend_diagnostics(
                            &output.stdout,
                            stage_failure_code(&stage.stage),
                            "frontend stage failed",
                        )
                    } else {
                        vec![ExecutionDiagnostic {
                            code: if let Some((code, _)) = stdlib_rejection {
                                code
                            } else if unsupported {
                                "execution.aot.backend_unsupported"
                            } else {
                                stage_failure_code(&stage.stage)
                            }
                            .into(),
                            message: if let Some((_, message)) = stdlib_rejection {
                                message.to_owned()
                            } else if unsupported {
                                stderr.trim().to_owned()
                            } else {
                                format!("{} stage failed", stage.stage)
                            },
                            stage: Some(stage.stage.clone()),
                            details: Default::default(),
                        }]
                    },
                    audit,
                    timings,
                    artifact_directory: None,
                    cache_key: None,
                    cache_status: ExecutionCacheStatus::Disabled,
                };
            }
            Err(error) => {
                return ExecutionOutcome {
                    compatibility: expected.clone(),
                    engine: ExecutionEngineId::Aot,
                    profile: plan.request.profile,
                    target: plan.request.target.clone(),
                    termination: ExecutionTerminationKind::InternalFailure,
                    exit_status: None,
                    signal: None,
                    stdout: String::new(),
                    stderr: error.to_string(),
                    diagnostics: vec![ExecutionDiagnostic {
                        code: stage_failure_code(&stage.stage).into(),
                        message: format!("{} tool could not be started", stage.stage),
                        stage: Some(stage.stage.clone()),
                        details: Default::default(),
                    }],
                    audit,
                    timings,
                    artifact_directory: None,
                    cache_key: None,
                    cache_status: ExecutionCacheStatus::Disabled,
                };
            }
        }
    }

    if let Some(event) = engines::native_fixture_profiles::selection_audit(
        Path::new(&plan.request.mir_path),
        &plan.request.target,
    ) {
        audit.push(event);
    }
    if !execute {
        audit.push(json!({"event": "build.completed", "engine": "aot"}));
        return ExecutionOutcome {
            compatibility: expected.clone(),
            engine: ExecutionEngineId::Aot,
            profile: plan.request.profile,
            target: plan.request.target.clone(),
            termination: ExecutionTerminationKind::Exited,
            exit_status: Some(0),
            signal: None,
            stdout: String::new(),
            stderr: String::new(),
            diagnostics: frontend_warnings,
            audit,
            timings,
            artifact_directory: None,
            cache_key: None,
            cache_status: ExecutionCacheStatus::Disabled,
        };
    }

    let started = Instant::now();
    let output = aot_program_output(&plan.executable, &plan.request, test_io_fixture, &mut audit);
    timings.push(ExecutionStageTiming {
        stage: "execute".into(),
        elapsed_ns: u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX),
    });
    let mut outcome = match output {
        Ok(output) if output.timed_out => ExecutionOutcome {
            compatibility: expected.clone(),
            engine: ExecutionEngineId::Aot,
            profile: plan.request.profile,
            target: plan.request.target.clone(),
            termination: ExecutionTerminationKind::TimedOut,
            exit_status: output.status.code(),
            signal: exit_signal(&output.status),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            diagnostics: vec![ExecutionDiagnostic {
                code: "execution.aot.timed_out".into(),
                message: "program execution timed out".into(),
                stage: Some("execute".into()),
                details: Default::default(),
            }],
            audit,
            timings,
            artifact_directory: None,
            cache_key: None,
            cache_status: ExecutionCacheStatus::Disabled,
        },
        Ok(output) => {
            audit.push(json!({"event": "execution.completed", "engine": "aot"}));
            let mut stderr = String::from_utf8_lossy(&output.stderr).into_owned();
            let diagnostics = program_diagnostics(&mut stderr, output.status.code(), "execute");
            ExecutionOutcome {
                compatibility: expected.clone(),
                engine: ExecutionEngineId::Aot,
                profile: plan.request.profile,
                target: plan.request.target.clone(),
                termination: if exit_signal(&output.status).is_some() {
                    ExecutionTerminationKind::Signaled
                } else {
                    ExecutionTerminationKind::Exited
                },
                exit_status: output.status.code(),
                signal: exit_signal(&output.status),
                stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                stderr,
                diagnostics,
                audit,
                timings,
                artifact_directory: None,
                cache_key: None,
                cache_status: ExecutionCacheStatus::Disabled,
            }
        }
        Err(error) => ExecutionOutcome {
            compatibility: expected.clone(),
            engine: ExecutionEngineId::Aot,
            profile: plan.request.profile,
            target: plan.request.target.clone(),
            termination: ExecutionTerminationKind::InternalFailure,
            exit_status: None,
            signal: None,
            stdout: String::new(),
            stderr: error.to_string(),
            diagnostics: vec![ExecutionDiagnostic {
                code: "execution.aot.executable_unavailable".into(),
                message: "linked executable could not be started".into(),
                stage: Some("execute".into()),
                details: Default::default(),
            }],
            audit,
            timings,
            artifact_directory: None,
            cache_key: None,
            cache_status: ExecutionCacheStatus::Disabled,
        },
    };
    outcome.diagnostics.splice(..0, frontend_warnings);
    outcome
}

fn stage_failure_code(stage: &str) -> &'static str {
    match stage {
        "frontend" => "execution.aot.frontend_failed",
        "backend" => "execution.aot.backend_failed",
        "llvm_object" | "assemble" => "execution.aot.object_failed",
        "qbe" => "execution.aot.backend_failed",
        "link" => "execution.aot.link_failed",
        _ => "execution.aot.stage_failed",
    }
}

/// Reports the assembler's errors about `asm` at their source lines, and returns the other text.
fn asm_instruction_diagnostics(
    stderr: &str,
    mir_path: &Path,
    stage: &str,
) -> (Vec<ExecutionDiagnostic>, String) {
    let debug = || {
        let mir = std::fs::read(mir_path).ok()?;
        let mut module = serde_json::from_slice::<Value>(&mir).ok()?;
        serde_json::from_value::<reml_mir::MirDebugInfo>(module["debug"].take()).ok()
    };
    // The assembler's errors are the only ones that need the source positions.
    let Some(debug) = stderr.contains("error: ").then(debug).flatten() else {
        return (Vec::new(), stderr.to_string());
    };
    let (errors, rest) = reml_llvm_backend::asm_diagnostics::read_errors(stderr, &debug);
    if errors.is_empty() {
        return (Vec::new(), rest);
    }
    // The backend's summary of the failed step says nothing more than the errors.
    let rest = rest
        .lines()
        .filter(|line| !line.is_empty() && !line.contains("stage=cgu_llc"))
        .map(|line| format!("{line}\n"))
        .collect();
    let diagnostics = errors
        .into_iter()
        .map(|error| {
            let instruction = error
                .instruction
                .map(|instruction| format!("（展開後の命令: `{instruction}`）"))
                .unwrap_or_default();
            ExecutionDiagnostic {
                code: "native.asm.instruction".into(),
                message: format!(
                    "{}:{}:{}: 命令を組み立てられません: {}{instruction}",
                    error.file, error.line, error.column, error.message
                ),
                stage: Some(stage.into()),
                details: Default::default(),
            }
        })
        .collect();
    (diagnostics, rest)
}

pub(crate) fn stdlib_backend_rejection(stderr: &str) -> Option<(&'static str, &str)> {
    stderr.lines().find_map(|line| {
        let (category, diagnostic) = line.trim().strip_prefix("- ")?.split_once('.')?;
        let (code, message) = diagnostic.split_once(": ")?;
        match (category, code) {
            ("Backend", "backend.lowering.unsupported_std_text_api") => {
                Some(("backend.lowering.unsupported_std_text_api", message))
            }
            ("Backend" | "Target", "official.text.unsupported_target") => {
                Some(("official.text.unsupported_target", message))
            }
            ("Backend" | "Target", "official.parse.unsupported_target") => {
                Some(("official.parse.unsupported_target", message))
            }
            ("Backend", "official.time.unsupported_target") => {
                Some(("official.time.unsupported_target", message))
            }
            _ => None,
        }
    })
}

fn program_diagnostics(
    stderr: &mut String,
    exit_status: Option<i32>,
    stage: &str,
) -> Vec<ExecutionDiagnostic> {
    if let Some(diagnostic) = module_reentry_diagnostic(stderr, exit_status, stage) {
        return vec![diagnostic];
    }
    let Some((diagnostic, frame_start)) = program_panic_diagnostic(stderr, stage) else {
        return Vec::new();
    };
    if let Some(frame_start) = frame_start {
        stderr.truncate(frame_start);
    }
    vec![diagnostic]
}

pub(crate) fn module_reentry_diagnostic(
    stderr: &str,
    exit_status: Option<i32>,
    stage: &str,
) -> Option<ExecutionDiagnostic> {
    use reml_mir::MODULE_INITIALIZATION_CYCLE;
    if exit_status != Some(1) {
        return None;
    }
    let message = stderr
        .lines()
        .last()?
        .strip_prefix(MODULE_INITIALIZATION_CYCLE)?
        .strip_prefix(": ")?;
    Some(ExecutionDiagnostic {
        code: MODULE_INITIALIZATION_CYCLE.into(),
        message: message.into(),
        stage: Some(stage.into()),
        details: Default::default(),
    })
}

pub(crate) fn program_panic_diagnostic(
    stderr: &str,
    stage: &str,
) -> Option<(ExecutionDiagnostic, Option<usize>)> {
    if !stderr.contains("PANIC: Runtime Error") {
        return None;
    }
    let mut diagnostic = ExecutionDiagnostic {
        code: "execution.program.panic".into(),
        message: "Reml runtime reported a program panic".into(),
        stage: Some(stage.into()),
        details: Default::default(),
    };
    let report = stderr.strip_suffix('\n').unwrap_or(stderr);
    let start = report.rfind('\n').map_or(0, |index| index + 1);
    let parsed = report[start..]
        .strip_prefix("REML_PANIC_DIAGNOSTIC_V1 ")
        .and_then(|json| {
            serde_json::from_str::<std::collections::BTreeMap<String, serde_json::Value>>(json).ok()
        })
        .and_then(|mut fields| {
            let message = fields.remove("message")?.as_str()?.to_owned();
            Some((message, fields))
        });
    let frame_start = parsed.map(|(message, mut details)| {
        if let Some(code) = details
            .remove("code")
            .as_ref()
            .and_then(serde_json::Value::as_str)
        {
            if matches!(
                code,
                "execution.capability.denied" | "execution.capability.stage_insufficient"
            ) {
                diagnostic.code = code.into();
            }
        }
        diagnostic.message = message;
        diagnostic.details = details;
        start
    });
    Some((diagnostic, frame_start))
}

#[cfg(unix)]
pub(crate) fn exit_signal(status: &std::process::ExitStatus) -> Option<i32> {
    use std::os::unix::process::ExitStatusExt;
    status.signal()
}

#[cfg(not(unix))]
pub(crate) fn exit_signal(_status: &std::process::ExitStatus) -> Option<i32> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn audio_device_follows_the_launcher_instead_of_the_program_environment() {
        let mut environment =
            BTreeMap::from([(AUDIO_DEVICE_ENV.to_ascii_lowercase(), "program".into())]);
        set_native_launch_capabilities(&mut environment, &[]);
        assert!(!environment.contains_key(&AUDIO_DEVICE_ENV.to_ascii_lowercase()));
        assert_eq!(
            environment.get(AUDIO_DEVICE_ENV).cloned(),
            std::env::var(AUDIO_DEVICE_ENV).ok()
        );
    }

    #[test]
    fn native_c_borrow_grant_uses_only_the_requested_capabilities() {
        let mut environment =
            BTreeMap::from([(C_BORROW_GRANT_ENV.to_ascii_lowercase(), "ffi@stable".into())]);
        set_native_launch_capabilities(&mut environment, &[]);
        assert_eq!(environment[C_BORROW_GRANT_ENV], "");
        assert!(!environment.contains_key(&C_BORROW_GRANT_ENV.to_ascii_lowercase()));

        set_native_launch_capabilities(&mut environment, &["ffi".into()]);
        assert_eq!(environment[C_BORROW_GRANT_ENV], "ffi@stable");
    }

    #[test]
    fn frontend_diagnostics_keep_display_positions_without_source_text_or_temporary_paths() {
        let stdout = br#"{
            "diagnostics": [{
                "code": "parser.syntax.expected_tokens",
                "message": "syntax error",
                "location": {"file": "<command-line>", "line": 2, "column": 3},
                "primary": {"highlight": {"line_text": "PRIVATE_SOURCE"}},
                "secondary": [{"span": {"file": "<command-line>", "start_line": 1,
                    "start_col": 1, "highlight": {"line_text": "PRIVATE_SOURCE"}},
                    "message": "related location"}],
                "audit": {"args": ["/tmp/reml-inline-secret/command-line.reml"]}
            }]
        }"#;
        let diagnostics =
            sanitized_frontend_diagnostics(stdout, "execution.frontend_failed", "frontend failed");
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].code, "parser.syntax.expected_tokens");
        assert_eq!(diagnostics[0].message, "<command-line>:2:3: syntax error");
        assert_eq!(
            diagnostics[0].details["related"],
            json!([{
                "file": "<command-line>", "line": 1, "column": 1, "message": "related location"
            }])
        );
        let encoded = serde_json::to_string(&diagnostics).unwrap();
        assert!(!encoded.contains("PRIVATE_SOURCE"));
        assert!(!encoded.contains("reml-inline-secret"));
    }

    #[test]
    fn truncated_frontend_output_keeps_the_complete_diagnostics() {
        let output = serde_json::to_vec(&json!({
            "command": "Check",
            "diagnostics": [
                {"code": "first", "message": "a, [b]"},
                {"code": "second", "message": "c"},
                {"code": "third", "message": "d"},
            ],
            "summary": {},
        }))
        .unwrap();
        let cut = |marker: &str| {
            let position = std::str::from_utf8(&output).unwrap().find(marker).unwrap();
            sanitized_frontend_diagnostics(&output[..position], "fallback", "failed")
                .into_iter()
                .map(|diagnostic| diagnostic.code)
                .collect::<Vec<_>>()
        };
        let truncated = "execution.frontend.diagnostics_truncated";
        assert_eq!(cut("\"third"), ["first", "second", truncated]);
        assert_eq!(cut("\"summary"), ["first", "second", "third", truncated]);
        assert_eq!(cut("\"first"), ["fallback"]);
        assert_eq!(cut("\"diagnostics"), ["fallback"]);
    }

    #[test]
    fn output_capture_drains_past_the_limit_and_reports_completeness() {
        let input = vec![b'x'; DEFAULT_OUTPUT_CAPTURE_LIMIT_BYTES + 37];
        let (captured, total) =
            read_bounded_and_drain(std::io::Cursor::new(input), 1024).expect("bounded capture");
        assert_eq!(captured.len(), 1024);
        assert_eq!(total, (DEFAULT_OUTPUT_CAPTURE_LIMIT_BYTES + 37) as u64);

        let output = CommandOutput {
            status: command_shell().metadata().err().map_or_else(
                || {
                    std::process::Command::new(command_shell())
                        .status()
                        .unwrap()
                },
                |_| {
                    std::process::Command::new("/usr/bin/true")
                        .status()
                        .unwrap()
                },
            ),
            stdout: captured,
            stderr: Vec::new(),
            timed_out: false,
            stdout_total_bytes: total,
            stderr_total_bytes: 0,
        };
        let audit = output_capture_audit(&output);
        assert_eq!(audit["stdout"]["complete"], false);
        assert_eq!(
            audit["stdout"]["discarded_bytes"],
            (DEFAULT_OUTPUT_CAPTURE_LIMIT_BYTES + 37 - 1024) as u64
        );
        assert_eq!(audit["stderr"]["complete"], true);
    }

    fn command_shell() -> PathBuf {
        std::env::var_os("ComSpec")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32\cmd.exe"))
    }

    fn plan(compatibility: ExecutionCompatibility) -> AotLanePlan {
        AotLanePlan {
            request: ExecutionRequest {
                compatibility,
                engine: ExecutionEngineId::Aot,
                profile: ExecutionProfileId::Deterministic,
                target: format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS),
                target_contract: None,
                mir_path: "fixture.json".into(),
                args: if cfg!(windows) {
                    vec!["/C".into(), "echo".into(), "baseline".into()]
                } else {
                    vec!["baseline".into()]
                },
                environment: BTreeMap::new(),
                capabilities: Vec::new(),
                required_features: Vec::new(),
                inherit_environment: true,
                timeout_ms: Some(1_000),
            },
            stages: AOT_STAGE_ORDER
                .iter()
                .map(|stage| AotCommand {
                    stage: (*stage).into(),
                    program: if cfg!(windows) {
                        command_shell()
                    } else {
                        "/usr/bin/true".into()
                    },
                    args: if cfg!(windows) {
                        vec!["/C".into(), "exit".into(), "0".into()]
                    } else {
                        Vec::new()
                    },
                    timeout_ms: Some(1_000),
                })
                .collect(),
            executable: if cfg!(windows) {
                command_shell()
            } else {
                "/usr/bin/printf".into()
            },
        }
    }

    #[test]
    fn aot_records_stdout_and_all_stage_timings_in_the_shared_outcome() {
        let expected = ExecutionCompatibility::current("0.0.0");
        let outcome = run_aot_lane(&plan(expected.clone()), &expected);
        assert_eq!(outcome.termination, ExecutionTerminationKind::Exited);
        assert_eq!(outcome.exit_status, Some(0));
        assert_eq!(outcome.stdout.trim_end_matches(['\r', '\n']), "baseline");
        assert_eq!(outcome.timings.len(), 5);
        assert!(!outcome.audit.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn aot_continues_after_frontend_warnings_only_if_mir_was_published() {
        let directory = tempfile::tempdir().unwrap();
        let expected = ExecutionCompatibility::current("0.0.0");
        for publish in [false, true] {
            let mut input = plan(expected.clone());
            let path = directory.path().join(format!("{publish}.mir.json"));
            input.request.mir_path = path.to_string_lossy().into_owned();
            input.stages[0].program = "/bin/sh".into();
            input.stages[0].args = vec![
                "-c".into(),
                concat!(
                    r#"if [ "$2" = true ]; then printf '%s' '{"functions":[]}' > "$1"; fi; "#,
                    r#"printf '%s' '{"diagnostics":[{"code":"unicode.bidi_control","message":"warning"}]}'; exit 2"#,
                )
                .into(),
                "reml-frontend".into(),
                input.request.mir_path.clone(),
                publish.to_string(),
            ];
            let outcome = run_aot_lane(&input, &expected);
            assert_eq!(outcome.diagnostics[0].code, "unicode.bidi_control");
            if publish {
                assert_eq!(outcome.termination, ExecutionTerminationKind::Exited);
                assert_eq!(outcome.exit_status, Some(0));
                assert_eq!(outcome.diagnostics[0].details["severity"], "warning");
                assert_eq!(outcome.timings.len(), 5);
            } else {
                assert_eq!(outcome.termination, ExecutionTerminationKind::Rejected);
                assert_eq!(outcome.timings.len(), 1);
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn link_retries_with_the_full_framework_set_when_the_minimal_link_fails() {
        let directory = tempfile::tempdir().unwrap();
        let log = directory.path().join("link.log");
        let expected = ExecutionCompatibility::current("0.0.0");
        let mut input = plan(expected.clone());
        let link = input
            .stages
            .iter_mut()
            .find(|stage| stage.stage == "link")
            .unwrap();
        link.program = "/bin/sh".into();
        // Succeeds only when AppKit is still on the command line, like a program that needs it.
        link.args = vec![
            "-c".into(),
            r#"log="$1"; shift; echo run >> "$log"; for a in "$@"; do [ "$a" = AppKit ] && exit 0; done; exit 1"#.into(),
            "link".into(),
            log.to_string_lossy().into_owned(),
            "-framework".into(),
            "CoreFoundation".into(),
            "-framework".into(),
            "AppKit".into(),
        ];
        let outcome = run_aot_lane(&input, &expected);
        assert_eq!(outcome.termination, ExecutionTerminationKind::Exited);
        assert_eq!(std::fs::read_to_string(log).unwrap().lines().count(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn aot_skips_llc_and_links_cgu_manifest_objects() {
        let directory = tempfile::tempdir().unwrap();
        let workspace = directory.path();
        let log = workspace.join("link_args.log");
        let expected = ExecutionCompatibility::current("0.0.0");
        let mut input = plan(expected.clone());
        input.executable = workspace.join("program");
        std::os::unix::fs::symlink("/usr/bin/true", &input.executable).unwrap();
        let module_obj = workspace.join("module.o");
        let cgu_dir = workspace.join("cgu");
        let cgu_a = workspace.join("cgu_a.o");
        let cgu_b = workspace.join("cgu_b.o");
        let backend = input
            .stages
            .iter_mut()
            .find(|stage| stage.stage == "backend")
            .unwrap();
        backend.program = "/bin/sh".into();
        backend.args = vec![
            "-c".into(),
            r#"mkdir -p "$1" && printf '{"units":["a.ll","b.ll"],"objects":["%s","%s"]}\n' "$2" "$3" > "$1/manifest.json""#.into(),
            "backend".into(),
            cgu_dir.to_string_lossy().into_owned(),
            cgu_a.to_string_lossy().into_owned(),
            cgu_b.to_string_lossy().into_owned(),
        ];
        // `llvm_object` must be skipped when CGU manifest objects are present.
        let llc = input
            .stages
            .iter_mut()
            .find(|stage| stage.stage == "llvm_object")
            .unwrap();
        llc.program = "/path/that/must/not/be/launched".into();
        let link = input
            .stages
            .iter_mut()
            .find(|stage| stage.stage == "link")
            .unwrap();
        link.program = "/bin/sh".into();
        link.args = vec![
            "-c".into(),
            r#"log="$1"; shift; printf '%s\n' "$@" > "$log""#.into(),
            "link".into(),
            log.to_string_lossy().into_owned(),
            module_obj.to_string_lossy().into_owned(),
        ];
        let outcome = run_aot_lane(&input, &expected);
        assert_eq!(outcome.termination, ExecutionTerminationKind::Exited);
        assert!(outcome.audit.iter().any(|entry| {
            entry.get("stage").and_then(Value::as_str) == Some("llvm_object")
                && entry.get("skipped").and_then(Value::as_str) == Some("cgu_cache")
        }));
        let recorded = std::fs::read_to_string(log).unwrap();
        let lines: Vec<&str> = recorded.lines().collect();
        assert_eq!(
            lines,
            vec![
                cgu_a.to_string_lossy().as_ref(),
                cgu_b.to_string_lossy().as_ref(),
            ]
        );
    }

    #[test]
    fn version_mismatch_prevents_every_stage_from_running() {
        let expected = ExecutionCompatibility::current("0.0.0");
        let mut incompatible = expected.clone();
        incompatible.runtime_abi_version += 1;
        let outcome = run_aot_lane(&plan(incompatible), &expected);
        assert_eq!(outcome.termination, ExecutionTerminationKind::Rejected);
        assert_eq!(
            outcome.diagnostics[0].code,
            "execution.runtime.abi_mismatch"
        );
        assert!(outcome.timings.is_empty());
    }

    #[test]
    fn stage_reordering_is_rejected() {
        let expected = ExecutionCompatibility::current("0.0.0");
        let mut invalid = plan(expected.clone());
        invalid.stages.swap(0, 1);
        let outcome = run_aot_lane(&invalid, &expected);
        assert_eq!(outcome.termination, ExecutionTerminationKind::Rejected);
        assert_eq!(
            outcome.diagnostics[0].code,
            "execution.aot.pipeline_invalid"
        );
    }

    #[test]
    fn frontend_failure_prevents_later_stages_from_starting() {
        let expected = ExecutionCompatibility::current("0.0.0");
        let mut value = plan(expected.clone());
        if cfg!(windows) {
            value.stages[0].args = vec!["/C".into(), "exit".into(), "1".into()];
        } else {
            value.stages[0].program = "/usr/bin/false".into();
        }
        value.stages[1].program = "/path/that/must/not/be/launched".into();
        let outcome = run_aot_lane(&value, &expected);
        assert_eq!(outcome.termination, ExecutionTerminationKind::Rejected);
        assert_eq!(outcome.diagnostics[0].code, "execution.aot.frontend_failed");
        assert_eq!(outcome.timings.len(), 1);
    }

    #[test]
    fn nonzero_program_exit_is_distinct_from_compiler_failure() {
        let expected = ExecutionCompatibility::current("0.0.0");
        let mut value = plan(expected.clone());
        if cfg!(windows) {
            value.executable = command_shell();
            value.request.args = vec!["/C".into(), "exit".into(), "1".into()];
        } else {
            value.executable = "/usr/bin/false".into();
            value.request.args.clear();
        }
        let outcome = run_aot_lane(&value, &expected);
        assert_eq!(outcome.termination, ExecutionTerminationKind::Exited);
        assert_eq!(outcome.exit_status, Some(1));
        assert!(outcome.diagnostics.is_empty());
    }

    #[test]
    fn program_timeout_has_its_own_termination_kind() {
        let expected = ExecutionCompatibility::current("0.0.0");
        let mut value = plan(expected.clone());
        if cfg!(windows) {
            value.executable =
                PathBuf::from(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe");
            value.request.args = vec![
                "-NoProfile".into(),
                "-Command".into(),
                "Start-Sleep -Seconds 2".into(),
            ];
        } else {
            value.executable = "/bin/sh".into();
            value.request.args = vec!["-c".into(), "sleep 2".into()];
        }
        value.request.timeout_ms = Some(20);
        let outcome = run_aot_lane(&value, &expected);
        assert_eq!(outcome.termination, ExecutionTerminationKind::TimedOut);
        assert_eq!(outcome.diagnostics[0].code, "execution.aot.timed_out");
    }

    #[cfg(unix)]
    #[test]
    fn signal_termination_is_distinct_from_an_exit_code() {
        let expected = ExecutionCompatibility::current("0.0.0");
        let mut value = plan(expected.clone());
        value.executable = "/bin/sh".into();
        value.request.args = vec!["-c".into(), "kill -TERM $$".into()];
        let outcome = run_aot_lane(&value, &expected);
        assert_eq!(outcome.termination, ExecutionTerminationKind::Signaled);
        assert_eq!(outcome.signal, Some(15));
        assert_eq!(outcome.exit_status, None);
    }

    #[test]
    fn program_environment_defaults_to_explicit_values_only() {
        let expected = ExecutionCompatibility::current("0.0.0");
        let mut value = plan(expected.clone());
        if cfg!(windows) {
            value.executable = command_shell();
            value.request.args = vec!["/C".into(), "set".into()];
        } else {
            value.executable = "/usr/bin/env".into();
            value.request.args.clear();
        }
        value.request.inherit_environment = false;
        value
            .request
            .environment
            .insert("REML_TEST_KEY".into(), "ok".into());
        let outcome = run_aot_lane(&value, &expected);
        assert_eq!(outcome.termination, ExecutionTerminationKind::Exited);
        assert!(outcome.stdout.contains("REML_TEST_KEY=ok"));
        if cfg!(windows) {
            assert!(!outcome.stdout.contains("USERPROFILE="));
        } else {
            assert!(!outcome.stdout.contains("HOME="));
        }
    }

    #[test]
    fn cross_target_and_deterministic_native_runs_are_rejected_before_execution() {
        let expected = ExecutionCompatibility::current("0.0.0");
        let mut cross = plan(expected.clone());
        cross.request.target = "wasm32-unknown-unknown".into();
        let outcome = run_aot_lane(&cross, &expected);
        assert_eq!(outcome.diagnostics[0].code, "execution.target.not_host");
        assert!(outcome.timings.is_empty());

        let mut native = plan(expected.clone());
        native.request.capabilities.push("native".into());
        let outcome = run_aot_lane(&native, &expected);
        assert_eq!(outcome.diagnostics[0].code, "execution.capability.denied");
        assert!(outcome.timings.is_empty());
    }

    #[test]
    fn typed_wasm_targets_do_not_fall_back_to_native_execution() {
        use reml_contracts::execution::{ExecutionHostProfile, ExecutionTargetContract};

        let expected = ExecutionCompatibility::current("0.0.0");
        let mut value = plan(expected.clone());
        value.request.target = "wasm32-unknown-unknown".into();
        value.request.target_contract = Some(ExecutionTargetContract::wasm32_core(
            ExecutionHostProfile::Wasmtime,
        ));
        let outcome = run_aot_lane(&value, &expected);
        assert_eq!(
            outcome.diagnostics[0].code,
            "execution.target.pipeline_unavailable"
        );
        assert!(outcome.timings.is_empty());
    }
}
