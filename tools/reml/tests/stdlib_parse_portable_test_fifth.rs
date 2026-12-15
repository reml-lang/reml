use std::process::Command;

#[test]
fn portable_parse_test_fifth_reaches_darwin_aot_and_wasm_fails_closed() {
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
    let parser_source = repository
        .join("tests/examples/runtime_smoke/authoring-parse-portable-test-fifth-smoke.reml");
    let cst_source = repository
        .join("tests/examples/runtime_smoke/authoring-parse-portable-test-fifth-cst-smoke.reml");

    for (source, expected) in [
        (&parser_source, "portable parse test fifth=ok"),
        (&cst_source, "portable parse test fifth cst=ok"),
    ] {
        let aot = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", "aot", source.to_str().unwrap()])
            .output()
            .expect("run portable parse test-fifth AOT");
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
            parser_source.to_str().unwrap(),
        ])
        .output()
        .expect("reject portable parse test-fifth Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("target.wasm.native_ffi_unsupported")
            || diagnostic.contains("target.wasm.runtime_symbol_unavailable")
            || diagnostic.contains("execution.wasm.frontend_failed"),
        "{diagnostic}"
    );
}
