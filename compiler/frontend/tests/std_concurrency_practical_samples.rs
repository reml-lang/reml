use serde_json::Value;
use std::collections::BTreeSet;
use std::env;
use std::path::PathBuf;
use std::process::Command;

fn repo_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(|dir| dir.parent())
        .expect("repo root should exist")
        .to_path_buf()
}

fn run_reml_frontend_json(example_rel: &str) -> (i32, Vec<String>) {
    let root = repo_root();
    let output = Command::new("cargo")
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
fn std_concurrency_task_basic_sleep_executes_via_frontend() {
    let (exit_code, codes) =
        run_reml_frontend_json("tests/examples/practical/std_concurrency/task/basic_sleep.reml");
    assert_eq!(exit_code, 0, "std_concurrency basic_sleep should exit 0");
    assert!(
        codes.is_empty(),
        "std_concurrency basic_sleep diagnostics: {codes:?}"
    );
}

#[test]
fn std_concurrency_task_timeout_basic_executes_via_frontend() {
    let (exit_code, codes) =
        run_reml_frontend_json("tests/examples/practical/std_concurrency/task/timeout_basic.reml");
    assert_eq!(exit_code, 0, "std_concurrency timeout_basic should exit 0");
    assert!(
        codes.is_empty(),
        "std_concurrency timeout_basic diagnostics: {codes:?}"
    );
}

#[test]
fn std_concurrency_stream_basic_ok_executes_via_frontend() {
    let (exit_code, codes) =
        run_reml_frontend_json("tests/examples/practical/std_concurrency/stream/basic_ok.reml");
    assert_eq!(
        exit_code, 0,
        "std_concurrency stream basic_ok should exit 0"
    );
    assert!(
        codes.is_empty(),
        "std_concurrency stream basic_ok diagnostics: {codes:?}"
    );
}

#[test]
fn std_concurrency_actor_basic_ok_executes_via_frontend() {
    let (exit_code, codes) =
        run_reml_frontend_json("tests/examples/practical/std_concurrency/actor/basic_ok.reml");
    assert_eq!(exit_code, 0, "std_concurrency actor basic_ok should exit 0");
    assert!(
        codes.is_empty(),
        "std_concurrency actor basic_ok diagnostics: {codes:?}"
    );
}
