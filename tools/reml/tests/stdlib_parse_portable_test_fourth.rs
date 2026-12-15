use std::process::Command;

#[test]
fn portable_parse_test_fourth_reaches_darwin_aot_and_wasm_fails_closed() {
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
    let chain_source = repository
        .join("tests/examples/runtime_smoke/authoring-parse-portable-test-fourth-smoke.reml");
    let character_source = repository.join(
        "tests/examples/runtime_smoke/authoring-parse-portable-test-fourth-character-smoke.reml",
    );
    let binary_source = repository.join(
        "tests/examples/runtime_smoke/authoring-parse-portable-test-fourth-binary-smoke.reml",
    );

    for (source, expected) in [
        (&chain_source, "portable parse test fourth=ok"),
        (&character_source, "portable parse test fourth character=ok"),
        (&binary_source, "portable parse test fourth binary=ok"),
    ] {
        let aot = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", "aot", source.to_str().unwrap()])
            .output()
            .expect("run portable parse test-fourth AOT");
        assert_eq!(
            aot.status.code(),
            Some(0),
            "source={} stdout={} stderr={}",
            source.display(),
            String::from_utf8_lossy(&aot.stdout),
            String::from_utf8_lossy(&aot.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&aot.stdout).trim(), expected);
    }

    let wasm = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--target",
            "wasm32-wasip2",
            "--entry",
            "reactor",
            chain_source.to_str().unwrap(),
        ])
        .output()
        .expect("reject portable parse test-fourth Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("target.wasm.native_ffi_unsupported")
            || diagnostic.contains("target.wasm.runtime_symbol_unavailable")
            || diagnostic.contains("execution.wasm.frontend_failed"),
        "{diagnostic}"
    );
}
