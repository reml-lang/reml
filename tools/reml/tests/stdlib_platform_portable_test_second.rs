use std::process::Command;

#[test]
fn portable_platform_test_second_checks_posix_target_and_wasm() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");

    let source = repository
        .join("tests/examples/runtime_smoke/authoring-platform-portable-test-second-smoke.reml");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(repository)
        .args(["run", "--engine", "aot", source.to_str().unwrap()])
        .output()
        .expect("run platform test-only second AOT consumer");
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    if cfg!(unix) {
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.code(), Some(0), "{stdout}\n{diagnostic}");
        assert_eq!(stdout.trim(), "portable platform test second=ok");
    } else {
        assert!(!output.status.success());
        assert!(
            diagnostic.contains("backend.lowering.platform_target_unsupported"),
            "{diagnostic}"
        );
    }

    let wasm = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(repository)
        .args([
            "run",
            "--engine",
            "aot",
            "--target",
            "wasm32-wasip2",
            "--entry",
            "reactor",
            source.to_str().unwrap(),
        ])
        .output()
        .expect("reject platform test-only second Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("target.wasm.native_ffi_unsupported")
            || diagnostic.contains("target.wasm.runtime_symbol_unavailable")
            || diagnostic.contains("backend.lowering.platform_target_unsupported")
            || diagnostic.contains("execution.wasm.frontend_failed"),
        "{diagnostic}"
    );
}
