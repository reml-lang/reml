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
fn std_tools_test_snapshot_basic_executes_via_frontend() {
    let (exit_code, codes) =
        run_reml_frontend_json("tests/examples/practical/std_tools_test/snapshot/basic_ok.reml");
    assert_eq!(
        exit_code, 0,
        "std.tools.test practical representative should exit 0"
    );
    assert!(
        codes.is_empty(),
        "std.tools.test practical representative diagnostics: {codes:?}"
    );
}

#[test]
fn std_tools_test_table_basic_executes_via_frontend() {
    let (exit_code, codes) =
        run_reml_frontend_json("tests/examples/practical/std_tools_test/table/basic_ok.reml");
    assert_eq!(
        exit_code, 0,
        "std.tools.test table representative should exit 0"
    );
    assert!(
        codes.is_empty(),
        "std.tools.test table representative diagnostics: {codes:?}"
    );
}

#[test]
fn std_tools_test_fuzz_basic_executes_via_frontend() {
    let (exit_code, codes) =
        run_reml_frontend_json("tests/examples/practical/std_tools_test/fuzz/basic_ok.reml");
    assert_eq!(
        exit_code, 0,
        "std.tools.test fuzz representative should exit 0"
    );
    assert!(
        codes.is_empty(),
        "std.tools.test fuzz representative diagnostics: {codes:?}"
    );
}

#[test]
fn std_tools_test_dsl_error_expectation_executes_via_frontend() {
    let (exit_code, codes) = run_reml_frontend_json(
        "tests/examples/practical/std_tools_test/dsl/error_expectation_basic.reml",
    );
    assert_eq!(
        exit_code, 0,
        "std.tools.test dsl representative should exit 0"
    );
    assert!(
        codes.is_empty(),
        "std.tools.test dsl representative diagnostics: {codes:?}"
    );
}

#[test]
fn std_tools_test_dsl_ast_matcher_executes_via_frontend() {
    let (exit_code, codes) =
        run_reml_frontend_json("tests/examples/practical/std_tools_test/dsl/ast_matcher_basic.reml");
    assert_eq!(
        exit_code, 0,
        "std.tools.test dsl ast representative should exit 0"
    );
    assert!(
        codes.is_empty(),
        "std.tools.test dsl ast representative diagnostics: {codes:?}"
    );
}

#[test]
fn std_tools_test_dsl_golden_case_executes_via_frontend() {
    let (exit_code, codes) =
        run_reml_frontend_json("tests/examples/practical/std_tools_test/dsl/golden_case_basic.reml");
    assert_eq!(
        exit_code, 0,
        "std.tools.test dsl golden representative should exit 0"
    );
    assert!(
        codes.is_empty(),
        "std.tools.test dsl golden representative diagnostics: {codes:?}"
    );
}
