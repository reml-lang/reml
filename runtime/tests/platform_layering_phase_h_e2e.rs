#![cfg(target_os = "macos")]

use std::collections::BTreeSet;
use std::env;
use std::path::PathBuf;
use std::process::Command;

use reml_runtime::platform::{mac::cocoa, posix::process, windows::win32, PlatformErrorKind};
use serde_json::Value;

fn repo_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .expect("repo root should exist")
        .to_path_buf()
}

fn run_reml_frontend_json(example_rel: &str) -> (i32, Vec<String>) {
    let root = repo_root();
    // Keep the frontend's metrics runtime from overwriting the parent test's default artifacts.
    let frontend_target = env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("runtime/target"))
        .join("frontend-consumer");
    let mut cmd = Command::new("cargo");
    let linker_flag = "-C link-arg=-fuse-ld=lld";
    let rustflags = env::var("RUSTFLAGS")
        .ok()
        .map(|flags| {
            if flags.contains(linker_flag) {
                flags
            } else {
                format!("{flags} {linker_flag}")
            }
        })
        .unwrap_or_else(|| linker_flag.to_string());
    let output = cmd
        .arg("run")
        .arg("--quiet")
        .arg("--manifest-path")
        .arg(root.join("compiler/frontend/Cargo.toml"))
        .arg("--bin")
        .arg("reml_frontend")
        .arg("--")
        .arg("--output")
        .arg("json")
        .arg(root.join(example_rel))
        .env("CARGO_TARGET_DIR", frontend_target)
        .env("RUSTFLAGS", rustflags)
        .current_dir(&root)
        .output()
        .expect("reml_frontend should run");

    let stdout = String::from_utf8(output.stdout).expect("stdout should be utf-8");
    let envelope: Value = serde_json::from_str(&stdout).expect("stdout should be json");
    let diagnostics = envelope
        .get("diagnostics")
        .and_then(Value::as_array)
        .expect("diagnostics should be an array");

    let mut codes = BTreeSet::new();
    for diag in diagnostics {
        if let Some(code) = diag.get("code").and_then(Value::as_str) {
            codes.insert(code.to_string());
            continue;
        }
        if let Some(first) = diag
            .get("codes")
            .and_then(Value::as_array)
            .and_then(|values| values.first())
            .and_then(Value::as_str)
        {
            codes.insert(first.to_string());
        }
    }

    (
        output.status.code().unwrap_or(-1),
        codes.into_iter().collect(),
    )
}

#[test]
fn platform_layering_examples_compile_and_execute_on_macos() {
    let (exit_code, codes) =
        run_reml_frontend_json("tests/examples/practical/platform_posix/process_spawn_success.reml");
    assert_eq!(exit_code, 0);
    assert!(codes.is_empty());

    let (exit_code, codes) = run_reml_frontend_json(
        "tests/examples/practical/platform_macos/foundation_nsstring_success.reml",
    );
    assert_eq!(exit_code, 0);
    assert!(codes.is_empty());

    let (exit_code, codes) = run_reml_frontend_json(
        "tests/examples/practical/platform_windows/kernel32_open_unsupported.reml",
    );
    assert_eq!(exit_code, 0);
    assert!(codes.is_empty());

    let mut child = process::spawn("/usr/bin/true", &[]).expect("posix spawn should succeed");
    let code = child.wait().expect("posix wait should succeed");
    assert_eq!(code, 0);

    let value = "A🙂";
    let len = cocoa::nsstring_utf16_len(value).expect("cocoa nsstring should succeed");
    assert_eq!(len, value.encode_utf16().count());

    let err = win32::Kernel32File::open_read("missing-file")
        .expect_err("windows api should be unsupported on macOS");
    assert_eq!(err.kind, PlatformErrorKind::Unsupported);
}
