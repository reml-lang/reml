//! Internal ORC feasibility path that uses LLVM `lli`.

use crate::{command_output, exit_signal, validate_execution_policy};
use reml_contracts::execution::{
    ExecutionCacheStatus, ExecutionCompatibility, ExecutionDiagnostic, ExecutionEngineId,
    ExecutionFeatureRequirement, ExecutionOutcome, ExecutionProfileId, ExecutionRequest,
    ExecutionStageTiming, ExecutionTerminationKind,
};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

pub const SUPPORTED_LLVM_MAJOR: u32 = 19;
pub const MINIMUM_LLVM_MINOR: u32 = 1;

#[derive(Clone, Debug)]
pub struct LliToolchain {
    pub frontend: PathBuf,
    pub backend: PathBuf,
    pub lli: PathBuf,
    pub linker: PathBuf,
    pub runtime_native: PathBuf,
    pub runtime_rust: PathBuf,
}

#[derive(Clone, Debug)]
pub struct LliOptions {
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
    pub timeout_ms: Option<u64>,
    pub stage_timeout_ms: Option<u64>,
    pub experimental_effects: bool,
    pub production_lints: bool,
}

fn request(options: &LliOptions, mir_path: String) -> ExecutionRequest {
    ExecutionRequest {
        compatibility: ExecutionCompatibility::current(&options.compiler_version),
        engine: ExecutionEngineId::LlvmJit,
        profile: options.profile,
        target: options.target.clone(),
        target_contract: None,
        mir_path,
        args: options.program_args.clone(),
        environment: options.environment.clone(),
        capabilities: options.capabilities.clone(),
        required_features: options.required_features.clone(),
        inherit_environment: options.inherit_environment,
        timeout_ms: options.timeout_ms,
    }
}

fn failed_with_termination(
    options: &LliOptions,
    code: &str,
    message: impl Into<String>,
    stage: Option<&str>,
    timings: Vec<ExecutionStageTiming>,
    stderr: String,
    termination: ExecutionTerminationKind,
) -> ExecutionOutcome {
    ExecutionOutcome {
        compatibility: ExecutionCompatibility::current(&options.compiler_version),
        engine: ExecutionEngineId::LlvmJit,
        profile: options.profile,
        target: options.target.clone(),
        termination,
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

fn failed(
    options: &LliOptions,
    code: &str,
    message: impl Into<String>,
    stage: Option<&str>,
    timings: Vec<ExecutionStageTiming>,
    stderr: String,
) -> ExecutionOutcome {
    failed_with_termination(
        options,
        code,
        message,
        stage,
        timings,
        stderr,
        ExecutionTerminationKind::InternalFailure,
    )
}

fn llvm_version(text: &str) -> Option<(u32, u32, u32)> {
    text.split_whitespace().find_map(|token| {
        let mut pieces = token.split('.');
        let major = pieces.next()?.parse().ok()?;
        let minor = pieces.next()?.parse().ok()?;
        let patch = pieces
            .next()
            .unwrap_or("0")
            .trim_matches(|value: char| !value.is_ascii_digit())
            .parse()
            .ok()?;
        Some((major, minor, patch))
    })
}

fn classify_lli_failure(stderr: &str, signal: Option<i32>) -> Option<ExecutionDiagnostic> {
    if stderr.contains("Symbols not found")
        || stderr.contains("Failed to materialize symbols")
        || stderr.contains("Duplicate definition of symbol")
    {
        Some(ExecutionDiagnostic {
            code: "execution.jit.symbol_unresolved".into(),
            message: "lli could not resolve the runtime symbol set".into(),
            stage: Some("jit_execute".into()),
            details: Default::default(),
        })
    } else if signal.is_some()
        && (stderr.contains("Stack dump") || stderr.contains("submit a bug report"))
    {
        Some(ExecutionDiagnostic {
            code: "execution.jit.compiler_crashed".into(),
            message: "lli/ORC process crashed".into(),
            stage: Some("jit_execute".into()),
            details: Default::default(),
        })
    } else {
        None
    }
}

pub fn run_lli(options: &LliOptions, toolchain: &LliToolchain) -> ExecutionOutcome {
    let mut timings = Vec::new();
    if !options.source.is_file() {
        return failed_with_termination(
            options,
            "execution.jit.source_unavailable",
            "source is not a file",
            None,
            timings,
            String::new(),
            ExecutionTerminationKind::Rejected,
        );
    }
    let workspace = match tempfile::Builder::new().prefix("reml-lli-").tempdir() {
        Ok(value) => value,
        Err(error) => {
            return failed(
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
    let execution_request = request(options, mir.to_string_lossy().into_owned());
    if !execution_request
        .capabilities
        .iter()
        .any(|value| value == "jit")
    {
        return failed(
            options,
            "execution.capability.denied",
            "llvm_jit requires the explicit jit capability",
            None,
            timings,
            String::new(),
        );
    }
    if let Err(diagnostic) = validate_execution_policy(&execution_request) {
        let mut outcome = failed(
            options,
            &diagnostic.code,
            diagnostic.message.clone(),
            diagnostic.stage.as_deref(),
            timings,
            String::new(),
        );
        outcome.diagnostics = vec![diagnostic];
        return outcome;
    }

    let started = Instant::now();
    let version_output = command_output(
        &toolchain.lli,
        &["--version".into()],
        None,
        options.stage_timeout_ms,
        false,
    );
    timings.push(ExecutionStageTiming {
        stage: "llvm_version".into(),
        elapsed_ns: u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX),
    });
    let version_output = match version_output {
        Ok(value) if value.status.success() => value,
        Ok(value) => {
            return failed(
                options,
                "execution.jit.lli_unavailable",
                "lli --version failed",
                Some("llvm_version"),
                timings,
                String::from_utf8_lossy(&value.stderr).into_owned(),
            )
        }
        Err(error) => {
            return failed(
                options,
                "execution.jit.lli_unavailable",
                error.to_string(),
                Some("llvm_version"),
                timings,
                String::new(),
            )
        }
    };
    let version_text = String::from_utf8_lossy(&version_output.stdout);
    let version = llvm_version(&version_text);
    if !matches!(version, Some((SUPPORTED_LLVM_MAJOR, minor, _)) if minor >= MINIMUM_LLVM_MINOR) {
        return failed(
            options,
            "execution.jit.llvm_version_mismatch",
            format!(
                "required LLVM {SUPPORTED_LLVM_MAJOR}.{MINIMUM_LLVM_MINOR}+; got {version_text}"
            ),
            Some("llvm_version"),
            timings,
            String::new(),
        );
    }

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
            Ok(value) => {
                let mut outcome = failed(
                    options,
                    if stage == "frontend" {
                        "execution.jit.frontend_failed"
                    } else {
                        "execution.jit.backend_failed"
                    },
                    format!("{stage} failed before lli"),
                    Some(stage),
                    timings,
                    String::from_utf8_lossy(&value.stderr).into_owned(),
                );
                if stage == "frontend" {
                    outcome.termination = ExecutionTerminationKind::Rejected;
                    outcome.diagnostics = crate::sanitized_frontend_diagnostics(
                        &value.stdout,
                        "execution.jit.frontend_failed",
                        "frontend failed before lli",
                    );
                }
                return outcome;
            }
            Err(error) => {
                return failed(
                    options,
                    if stage == "frontend" {
                        "execution.jit.frontend_failed"
                    } else {
                        "execution.jit.backend_failed"
                    },
                    error.to_string(),
                    Some(stage),
                    timings,
                    String::new(),
                )
            }
        }
        if stage == "frontend" {
            if let Some(diagnostic) =
                reml_driver::preflight::unsupported_mir_engine_diagnostic(&mir, "lli")
                    .or_else(|| crate::native_links::unsupported_engine(&mir, "lli"))
            {
                let mut outcome = failed_with_termination(
                    options,
                    &diagnostic.code,
                    diagnostic.message.clone(),
                    diagnostic.stage.as_deref(),
                    timings,
                    String::new(),
                    ExecutionTerminationKind::Rejected,
                );
                outcome.diagnostics = vec![diagnostic];
                return outcome;
            }
        }
    }

    let mut args = vec!["--jit-kind=orc".into()];
    if cfg!(target_os = "macos") {
        // Mach-Oのweak定義とRust providerの選択を、ORCへ渡す前にリンカで解決する。
        let runtime = workspace.path().join("libreml-lli-runtime.dylib");
        let link = reml_llvm_backend::runtime_link::generate_macos_lli_runtime_link(
            &toolchain.runtime_native,
            &toolchain.runtime_rust,
            &runtime,
        );
        let link_args = link
            .args()
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        let started = Instant::now();
        let output = command_output(
            &toolchain.linker,
            &link_args,
            None,
            options.stage_timeout_ms,
            false,
        );
        timings.push(ExecutionStageTiming {
            stage: "jit_runtime_link".into(),
            elapsed_ns: u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX),
        });
        let message = match output {
            Ok(output) if output.status.success() && !output.timed_out => None,
            Ok(output) => Some(String::from_utf8_lossy(&output.stderr).into_owned()),
            Err(error) => Some(error.to_string()),
        };
        if let Some(message) = message {
            return failed(
                options,
                "execution.jit.symbol_unresolved",
                "lliが読み込むランタイムをリンクできませんでした",
                Some("jit_runtime_link"),
                timings,
                message,
            );
        }
        args.push(format!("--dlopen={}", runtime.display()));
    } else {
        args.extend([
            format!("--extra-archive={}", toolchain.runtime_native.display()),
            format!("--extra-archive={}", toolchain.runtime_rust.display()),
        ]);
    }
    args.push(llvm.to_string_lossy().into_owned());
    args.extend(options.program_args.iter().cloned());
    let started = Instant::now();
    let mut environment = options.environment.clone();
    crate::set_native_launch_capabilities(&mut environment, &options.capabilities);
    let output = command_output(
        &toolchain.lli,
        &args,
        Some((&environment, options.inherit_environment)),
        options.timeout_ms,
        true,
    );
    timings.push(ExecutionStageTiming {
        stage: "jit_execute".into(),
        elapsed_ns: u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX),
    });
    let (major, minor, patch) = version.expect("LLVM version validated at preflight");
    let llvm_release = format!("{major}.{minor}.{patch}");
    let mut audit = vec![json!({
        "event": "execution.started",
        "engine": "llvm_jit",
        "implementation": "external_lli",
        "llvm_version": llvm_release,
    })];
    audit.push(super::toolchain_audit(BTreeMap::from([(
        "lli".into(),
        llvm_release,
    )])));
    if let Ok(value) = &output {
        audit.push(crate::output_capture_audit(value));
    }
    let mut outcome = match output {
        Ok(value) if value.timed_out => failed_with_termination(
            options,
            "execution.jit.timed_out",
            "lli execution timed out",
            Some("jit_execute"),
            timings,
            String::from_utf8_lossy(&value.stderr).into_owned(),
            ExecutionTerminationKind::TimedOut,
        ),
        Ok(value) => {
            let mut stderr = String::from_utf8_lossy(&value.stderr).into_owned();
            let signal = exit_signal(&value.status);
            let (termination, diagnostics) =
                if let Some(diagnostic) = classify_lli_failure(&stderr, signal) {
                    (ExecutionTerminationKind::InternalFailure, vec![diagnostic])
                } else if signal.is_some() {
                    (ExecutionTerminationKind::Signaled, Vec::new())
                } else {
                    (
                        ExecutionTerminationKind::Exited,
                        crate::program_diagnostics(&mut stderr, value.status.code(), "jit_execute"),
                    )
                };
            audit.push(json!({"event": "execution.completed", "engine": "llvm_jit"}));
            ExecutionOutcome {
                compatibility: ExecutionCompatibility::current(&options.compiler_version),
                engine: ExecutionEngineId::LlvmJit,
                profile: options.profile,
                target: options.target.clone(),
                termination,
                exit_status: value.status.code(),
                signal,
                stdout: String::from_utf8_lossy(&value.stdout).into_owned(),
                stderr,
                diagnostics,
                audit,
                timings,
                artifact_directory: None,
                cache_key: None,
                cache_status: ExecutionCacheStatus::Disabled,
            }
        }
        Err(error) => failed(
            options,
            "execution.jit.lli_unavailable",
            error.to_string(),
            Some("jit_execute"),
            timings,
            String::new(),
        ),
    };
    outcome.diagnostics.splice(..0, frontend_warnings);
    outcome.audit.extend(config_audit);
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_llvm_versions() {
        assert_eq!(
            llvm_version("Homebrew LLVM version 19.1.7"),
            Some((19, 1, 7))
        );
        assert_eq!(llvm_version("LLVM version 18.0.0"), Some((18, 0, 0)));
        assert_eq!(llvm_version("unknown"), None);
    }

    #[test]
    fn classifies_unresolved_symbols_and_compiler_crashes() {
        assert_eq!(
            classify_lli_failure("Symbols not found: [ missing ]", None)
                .unwrap()
                .code,
            "execution.jit.symbol_unresolved"
        );
        assert_eq!(
            classify_lli_failure("PLEASE submit a bug report\nStack dump:", Some(6))
                .unwrap()
                .code,
            "execution.jit.compiler_crashed"
        );
        assert!(classify_lli_failure("program stderr", Some(15)).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_the_wrong_llvm_major_before_running_the_frontend() {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;

        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("main.reml");
        let lli = root.path().join("lli-18");
        fs::write(&source, "fn main() -> int { 0 }").unwrap();
        fs::write(&lli, "#!/bin/sh\necho 'LLVM version 18.0.0'\n").unwrap();
        let mut permissions = fs::metadata(&lli).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&lli, permissions).unwrap();
        let options = LliOptions {
            source,
            source_modules: Vec::new(),
            manifest: None,
            frontend_arguments: Vec::new(),
            source_label: None,
            compiler_version: "0.0.0".into(),
            profile: ExecutionProfileId::Normal,
            target: format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS),
            program_args: Vec::new(),
            environment: BTreeMap::new(),
            inherit_environment: false,
            capabilities: vec!["jit".into()],
            required_features: Vec::new(),
            timeout_ms: Some(100),
            stage_timeout_ms: Some(5_000),
            experimental_effects: false,
            production_lints: false,
        };
        let outcome = run_lli(
            &options,
            &LliToolchain {
                frontend: root.path().join("must-not-run"),
                backend: root.path().join("must-not-run"),
                lli,
                linker: root.path().join("must-not-run"),
                runtime_native: root.path().join("native.a"),
                runtime_rust: root.path().join("rust.a"),
            },
        );
        assert_eq!(
            outcome.diagnostics[0].code,
            "execution.jit.llvm_version_mismatch"
        );
        assert_eq!(outcome.timings.len(), 1);
    }
}
