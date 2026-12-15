use std::process::Command;

#[test]
fn portable_platform_test_first_checks_native_targets_and_wasm() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");

    let cases = [
        (
            "tests/examples/runtime_smoke/std-canonical-platform-mac-foundation-nsstring-smoke.reml",
            cfg!(target_os = "macos"),
            None,
        ),
        (
            "tests/examples/runtime_smoke/std-canonical-platform-posix-process-kill-smoke.reml",
            cfg!(unix),
            None,
        ),
        (
            "tests/examples/runtime_smoke/std-canonical-platform-system-daemon-fail-closed-smoke.reml",
            true,
            None,
        ),
        (
            "tests/examples/runtime_smoke/authoring-runtime-metadata-lifecycle-smoke.reml",
            true,
            None,
        ),
        (
            "tests/examples/runtime_smoke/authoring-platform-portable-test-first-smoke.reml",
            true,
            Some("portable platform test first=ok"),
        ),
    ];
    for (relative, supported, expected_stdout) in cases {
        let source = repository.join(relative);
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(repository)
            .args(["run", "--engine", "aot", source.to_str().unwrap()])
            .output()
            .unwrap_or_else(|error| panic!("run {relative}: {error}"));
        let diagnostic = String::from_utf8_lossy(&output.stderr);
        if !supported {
            assert!(!output.status.success(), "{relative}");
            assert!(
                diagnostic.contains("backend.lowering.platform_target_unsupported"),
                "{relative}: {diagnostic}"
            );
            continue;
        }
        assert_eq!(
            output.status.code(),
            Some(0),
            "{relative}: stdout={} stderr={diagnostic}",
            String::from_utf8_lossy(&output.stdout),
        );
        if let Some(expected) = expected_stdout {
            assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), expected);
        }
    }

    let source = repository
        .join("tests/examples/runtime_smoke/authoring-platform-portable-test-first-smoke.reml");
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
        .expect("reject platform test-first Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("target.wasm.native_ffi_unsupported")
            || diagnostic.contains("target.wasm.runtime_symbol_unavailable")
            || diagnostic.contains("execution.wasm.frontend_failed"),
        "{diagnostic}"
    );
}
