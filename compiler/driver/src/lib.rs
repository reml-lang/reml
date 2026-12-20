//! 実行要求を検査し、実行方式とエントリ・ホストの契約を選択する。
//! プロセスの終了や端末への表示は呼び出し側が担当する。
pub mod preflight;
pub mod target_resolver;
use reml_contracts::cli::CanonicalTarget;
use reml_contracts::execution::{
    ExecutionDiagnostic, ExecutionEngineId, ExecutionEntryModel, ExecutionHostProfile,
    ExecutionSelectionSource, ExecutionTargetArchitecture, ExecutionTargetContract,
    SelectedExecutionValue,
};

pub fn select_engine(
    engine: Option<&str>,
) -> Result<SelectedExecutionValue<ExecutionEngineId>, String> {
    use ExecutionEngineId::{Aot, CraneliftJit, LlvmJit, Mir};
    use ExecutionSelectionSource::{Cli, Default};
    Ok(match engine {
        None => SelectedExecutionValue::new(Aot, Default),
        Some("aot") => SelectedExecutionValue::new(Aot, Cli),
        Some("llvm_jit") => SelectedExecutionValue::new(LlvmJit, Cli),
        Some("cranelift_jit") => SelectedExecutionValue::new(CraneliftJit, Cli),
        Some("mir") => SelectedExecutionValue::new(Mir, Cli),
        Some(value) => return Err(format!("execution.engine.unavailable: {value}")),
    })
}

pub fn select_entry(
    target: CanonicalTarget,
    cli: Option<ExecutionEntryModel>,
    project: Option<ExecutionEntryModel>,
) -> Result<SelectedExecutionValue<ExecutionEntryModel>, ExecutionDiagnostic> {
    use ExecutionEntryModel::{Command, NativeMain, Reactor};
    if target == CanonicalTarget::Native {
        if cli.is_some() {
            return Err(problem(
                "execution.target.combination_unsupported",
                "--entry はWasmターゲットで指定してください",
                &["--target", "--entry"],
            ));
        }
        return Ok(SelectedExecutionValue::new(
            NativeMain,
            ExecutionSelectionSource::Target,
        ));
    }
    let selected = if let Some(entry) = cli {
        SelectedExecutionValue::new(entry, ExecutionSelectionSource::Cli)
    } else if let Some(entry) = project {
        SelectedExecutionValue::new(entry, ExecutionSelectionSource::Project)
    } else if target == CanonicalTarget::Wasm32UnknownUnknown {
        SelectedExecutionValue::new(Reactor, ExecutionSelectionSource::Target)
    } else {
        return Err(problem(
            "execution.entry.required",
            "wasm32-wasip2 には --entry command（WASIコマンド）または --entry reactor（WITライブラリ）を指定してください。reml.toml の [execution].entry からも選べます",
            &["--target", "--entry", "[execution].entry"],
        ));
    };
    if target == CanonicalTarget::Wasm32UnknownUnknown && selected.value == Command {
        let source = if cli.is_some() {
            "--entry command"
        } else {
            "[execution].entry = \"command\""
        };
        return Err(problem(
            "execution.target.combination_unsupported",
            format!(
                "wasm32-unknown-unknown と {source} は組み合わせられません。WASIコマンドには --target wasm32-wasip2、Core moduleには --entry reactor を指定してください"
            ),
            &["--target", if cli.is_some() { "--entry" } else { "[execution].entry" }],
        ));
    }
    Ok(selected)
}

/// 実行要求のうちエンジン・ターゲットの組合せを制約する条件。
#[derive(Debug, Default)]
pub struct ExecutionOptions {
    pub build_only: bool,
    pub host_explicit: bool,
    pub program_environment: bool,
    pub wasi_preopen: bool,
    pub jit_symbols: bool,
}

pub fn check_target(
    target: CanonicalTarget,
    engine: ExecutionEngineId,
    options: &ExecutionOptions,
) -> Result<(), ExecutionDiagnostic> {
    let requested_target = target.as_str();
    let build_only = options.build_only;
    if engine == ExecutionEngineId::Aot && options.jit_symbols {
        return Err(problem(
            "execution.target.combination_unsupported",
            "--allow-jit-symbol is valid only with --engine llvm_jit",
            &["--engine", "--allow-jit-symbol"],
        ));
    }
    if build_only && engine != ExecutionEngineId::Aot {
        return Err(problem(
            "execution.target.combination_unsupported",
            "reml build には --engine aot を指定してください",
            &["--engine"],
        ));
    }
    if requested_target != "native" && engine != ExecutionEngineId::Aot {
        return Err(problem(
            "execution.target.combination_unsupported",
            format!("--target {requested_target} には --engine aot を指定してください"),
            &["--target", "--engine"],
        ));
    }
    if build_only && options.host_explicit {
        return Err(problem(
            "execution.host.run_only",
            "reml build does not accept --host; host selection belongs to reml run",
            &["--host"],
        ));
    }
    if requested_target == "native" && options.host_explicit {
        return Err(problem(
            "execution.target.combination_unsupported",
            "--host wasmtime にはWasmターゲットを指定してください",
            &["--host", "--target"],
        ));
    }
    if build_only && options.program_environment {
        return Err(problem(
            "build.environment.not_allowed",
            "ambient/program environment belongs to reml run",
            &["--env", "--inherit-env"],
        ));
    }
    if requested_target != "wasm32-wasip2" && options.wasi_preopen {
        return Err(problem(
            "execution.target.combination_unsupported",
            "--wasi-preopen is valid only with --target wasm32-wasip2",
            &["--target", "--wasi-preopen"],
        ));
    }
    Ok(())
}

pub fn problem(code: &str, message: impl Into<String>, options: &[&str]) -> ExecutionDiagnostic {
    ExecutionDiagnostic {
        code: code.into(),
        message: message.into(),
        stage: Some("preflight".into()),
        details: std::collections::BTreeMap::from([("options".into(), serde_json::json!(options))]),
    }
}

pub fn target_contract(
    requested_target: &str,
    entry_model: ExecutionEntryModel,
    build_only: bool,
) -> Result<(String, ExecutionTargetContract), &'static str> {
    let target = if requested_target == "native" {
        format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS)
    } else {
        requested_target.to_owned()
    };
    let target_contract =
        execution_target_contract(&target, requested_target, entry_model, build_only)?;
    Ok((target, target_contract))
}

fn execution_target_contract(
    canonical_target: &str,
    requested_target: &str,
    entry_model: ExecutionEntryModel,
    build_only: bool,
) -> Result<ExecutionTargetContract, &'static str> {
    let host = if build_only {
        ExecutionHostProfile::None
    } else if requested_target == "native" {
        ExecutionHostProfile::Native
    } else {
        ExecutionHostProfile::Wasmtime
    };
    let contract = match requested_target {
        "native" => ExecutionTargetContract::native(
            canonical_target,
            match std::env::consts::ARCH {
                "x86_64" => ExecutionTargetArchitecture::X86_64,
                "aarch64" => ExecutionTargetArchitecture::Aarch64,
                _ => return Err("execution.target.architecture_unsupported"),
            },
            host,
        ),
        "wasm32-unknown-unknown" => ExecutionTargetContract::wasm32_core(host),
        "wasm32-wasip2" => ExecutionTargetContract::wasm32_wasip2(entry_model, host),
        _ => return Err("execution.target.combination_unsupported"),
    };
    contract.validate()?;
    Ok(contract)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_source_and_unknown_name_are_preserved() {
        let default = select_engine(None).unwrap();
        assert_eq!(default.value, ExecutionEngineId::Aot);
        assert_eq!(default.source, ExecutionSelectionSource::Default);
        let cli = select_engine(Some("mir")).unwrap();
        assert_eq!(cli.value, ExecutionEngineId::Mir);
        assert_eq!(cli.source, ExecutionSelectionSource::Cli);
        assert_eq!(
            select_engine(Some("missing")).unwrap_err(),
            "execution.engine.unavailable: missing"
        );
    }

    #[test]
    fn native_and_wasm_reject_incompatible_hosts_or_engines() {
        let options = ExecutionOptions {
            host_explicit: true,
            ..Default::default()
        };
        let failure =
            check_target(CanonicalTarget::Native, ExecutionEngineId::Aot, &options).unwrap_err();
        assert_eq!(failure.code, "execution.target.combination_unsupported");
        assert_eq!(failure.stage.as_deref(), Some("preflight"));
        let wasm = CanonicalTarget::Wasm32Wasip2;
        assert!(check_target(wasm, ExecutionEngineId::Aot, &options).is_ok());
        assert!(check_target(wasm, ExecutionEngineId::Mir, &options).is_err());
        let build = ExecutionOptions {
            build_only: true,
            ..options
        };
        assert_eq!(
            check_target(wasm, ExecutionEngineId::Aot, &build)
                .unwrap_err()
                .code,
            "execution.host.run_only"
        );
    }

    #[test]
    fn wasi_requires_an_entry_and_build_skips_host_selection() {
        let wasm = CanonicalTarget::Wasm32Wasip2;
        assert_eq!(
            select_entry(wasm, None, None).unwrap_err().code,
            "execution.entry.required"
        );
        let selected = select_entry(wasm, None, Some(ExecutionEntryModel::Command)).unwrap();
        assert_eq!(selected.source, ExecutionSelectionSource::Project);
        let (_, build) = target_contract(wasm.as_str(), selected.value, true).unwrap();
        let (_, run) = target_contract(wasm.as_str(), selected.value, false).unwrap();
        assert_eq!(build.host_profile, ExecutionHostProfile::None);
        assert_eq!(run.host_profile, ExecutionHostProfile::Wasmtime);
    }
}
