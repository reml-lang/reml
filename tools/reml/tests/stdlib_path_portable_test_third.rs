use std::process::Command;

#[cfg(unix)]
#[test]
fn portable_path_test_third_reaches_darwin_aot_and_wasm_fails_closed() {
    use std::os::unix::fs::symlink;

    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let frontend = repository
        .join("compiler/frontend/target/debug")
        .join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX));
    assert!(
        frontend.is_file(),
        "missing frontend: {}",
        frontend.display()
    );

    let working = tempfile::tempdir().expect("パス試験の作業領域");
    let fixture = working.path().join(
        "reports/build-artifacts/stdlib-rebuild-pipeline/\
         p50-path-portable-std-test-only-003/runtime-fixture",
    );
    std::fs::create_dir_all(&fixture).expect("create path runtime fixture");
    std::fs::write(fixture.join("plain.txt"), b"path fixture\n").expect("write plain fixture");
    symlink("plain.txt", fixture.join("safe-link")).expect("create safe symlink");
    symlink("../outside.txt", fixture.join("unsafe-link")).expect("create unsafe symlink");

    let source = repository
        .join("tests/examples/runtime_smoke/authoring-path-portable-test-third-smoke.reml");
    let aot = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(working.path())
        .args([
            "run",
            "--engine",
            "aot",
            "--profile",
            "normal",
            "--capability",
            "filesystem",
        ])
        .arg(&source)
        .output()
        .expect("run portable path test-third AOT");
    assert_eq!(
        aot.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&aot.stdout),
        String::from_utf8_lossy(&aot.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&aot.stdout).trim(),
        "portable path test third=ok"
    );

    let wasm = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(working.path())
        .args([
            "run",
            "--engine",
            "aot",
            "--target",
            "wasm32-wasip2",
            "--entry",
            "reactor",
            "--capability",
            "filesystem",
        ])
        .arg(&source)
        .output()
        .expect("reject portable path test-third Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("target.wasm.native_ffi_unsupported")
            || diagnostic.contains("target.wasm.runtime_symbol_unavailable")
            || diagnostic.contains("execution.wasm.frontend_failed"),
        "{diagnostic}"
    );
}
