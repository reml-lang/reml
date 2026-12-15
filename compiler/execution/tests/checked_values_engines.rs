use reml_contracts::execution::{ExecutionProfileId, ExecutionTerminationKind};
use reml_execution::compile_run::{compile_and_run, CompileRunOptions, CompileRunToolchain};
use reml_execution::core_wasm::{compile_and_run_core_wasm, CoreWasmToolchain};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

fn options(target: &str) -> CompileRunOptions {
    let sources = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/conformance/documents/spec/1-2-types-Inference/checked_span/src");
    CompileRunOptions {
        source: sources.join("main.reml"),
        source_modules: vec![sources.join("span.reml")],
        manifest: None,
        frontend_arguments: Vec::new(),
        source_label: Some("checked-span".into()),
        source_workspace: None,
        compiler_version: "0.0.0".into(),
        profile: ExecutionProfileId::Debug,
        target: target.into(),
        optimization: "0".into(),
        native_aot: reml_execution::native_aot::NativeAotOptions::default(),
        program_args: Vec::new(),
        environment: BTreeMap::new(),
        capabilities: Vec::new(),
        required_features: Vec::new(),
        inherit_environment: false,
        timeout_ms: Some(30_000),
        stage_timeout_ms: Some(30_000),
        keep_artifacts: None,
        cache_directory: None,
        dependencies: Vec::new(),
        trait_lock: None,
        trait_artifacts: Vec::new(),
        temporary_trait_root: None,
        trait_code_artifacts: Vec::new(),
        stdlib_revision: "current".into(),
        plugin_identities: Vec::new(),
        cpu_features: Vec::new(),
        sanitizer: None,
        experimental_effects: false,
        production_lints: false,
        test_harness: None,
        wasm_memory_bytes: None,
    }
}

fn command_available(path: &Path) -> bool {
    Command::new(path)
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

#[test]
fn checked_span_rejects_invalid_updates_on_native_aot() {
    let Ok(toolchain) = CompileRunToolchain::discover() else {
        eprintln!("native AOT toolchain is unavailable; skipping engine replay");
        return;
    };
    let outcome = compile_and_run(&options("native"), &toolchain);
    assert_eq!(
        outcome.termination,
        ExecutionTerminationKind::Exited,
        "{outcome:?}"
    );
    assert_eq!(outcome.exit_status, Some(42), "{outcome:?}");
}

#[test]
fn checked_span_rejects_invalid_updates_on_core_wasm() {
    let toolchain = CoreWasmToolchain::discover();
    if !toolchain.frontend.is_file()
        || !toolchain.backend.is_file()
        || !toolchain.portable_runtime_source.is_file()
        || [&toolchain.llc, &toolchain.wasm_ld, &toolchain.clang]
            .iter()
            .any(|path| !command_available(path))
    {
        eprintln!("Core Wasm toolchain is unavailable; skipping engine replay");
        return;
    }
    let outcome = compile_and_run_core_wasm(&options("wasm32-unknown-unknown"), &toolchain);
    assert_eq!(
        outcome.termination,
        ExecutionTerminationKind::Exited,
        "{outcome:?}"
    );
    assert_eq!(outcome.exit_status, Some(42), "{outcome:?}");
}
