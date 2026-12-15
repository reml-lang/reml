//! Tests the order of failures during input, lexer, and dual-write setup and at the streaming and parser driver entry points.
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::tempdir;
fn run(root: &Path, options: &[&str], input: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .current_dir(root)
        .args(["--no-runtime-phase", "--output", "json"])
        .args(options)
        .arg(input)
        .output()
        .unwrap()
}
#[test]
fn physical_input_logical_label_tokens_and_stream_switches_stay_separate() {
    for streaming in [false, true] {
        let root = tempdir().unwrap();
        fs::write(
            root.path().join("physical.reml"),
            "fn main() -> Int64 { 42 }",
        )
        .unwrap();
        let output = run(
            root.path(),
            &[
                "--source-label",
                "表示 日本.reml",
                "--emit-tokens",
                "tokens.json",
                "--emit-mir",
                "mir.json",
                "--no-packrat",
                "--no-trace",
                if streaming {
                    "--streaming"
                } else {
                    "--no-streaming"
                },
            ],
            "physical.reml",
        );
        assert!(output.status.success(), "{:?}", output);
        let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            envelope["summary"]["inputs"],
            serde_json::json!(["表示 日本.reml"])
        );
        assert_eq!(
            envelope["summary"]["stats"]["run_config"]["switches"]["packrat"],
            false
        );
        assert_eq!(
            envelope["summary"]["stats"]["run_config"]["extensions"]["stream"]["enabled"],
            streaming
        );
        let tokens: Value =
            serde_json::from_slice(&fs::read(root.path().join("tokens.json")).unwrap()).unwrap();
        assert!(!tokens.as_array().unwrap().is_empty());
        assert!(root.path().join("mir.json").is_file());
    }
}
#[test]
fn input_then_tokens_then_dualwrite_rejections_preserve_prior_outputs() {
    let root = tempdir().unwrap();
    fs::write(
        root.path().join("physical.reml"),
        "fn main() -> Int64 { 42 }",
    )
    .unwrap();
    fs::write(root.path().join("blocked"), "file").unwrap();
    let dual = [
        "--dualwrite-root",
        "blocked",
        "--dualwrite-run-label",
        "run",
        "--dualwrite-case-label",
        "case",
        "--emit-ast",
        "ast.json",
    ];
    let mut options = vec!["--emit-tokens", "tokens.json"];
    options.extend(dual);
    let output = run(root.path(), &options, "missing.reml");
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(!root.path().join("tokens.json").exists());
    assert!(!root.path().join("ast.json").exists());
    let mut options = vec!["--emit-tokens", "blocked/tokens.json"];
    options.extend([
        "--dualwrite-root",
        "dual",
        "--dualwrite-run-label",
        "run",
        "--dualwrite-case-label",
        "case",
    ]);
    let output = run(root.path(), &options, "physical.reml");
    assert_eq!(output.status.code(), Some(1));
    assert!(!root.path().join("dual").exists());
    let mut options = vec!["--emit-tokens", "tokens.json"];
    options.extend(dual);
    let output = run(root.path(), &options, "physical.reml");
    assert_eq!(output.status.code(), Some(1));
    assert!(root.path().join("tokens.json").is_file());
    assert!(!root.path().join("ast.json").exists());
}
#[test]
fn parse_driver_returns_before_token_and_dualwrite_preparation() {
    let root = tempdir().unwrap();
    fs::write(root.path().join("physical.reml"), "1+2").unwrap();
    fs::write(root.path().join("blocked"), "file").unwrap();
    let output = run(
        root.path(),
        &[
            "--parse-driver",
            "--source-label",
            "logical.reml",
            "--emit-tokens",
            "blocked/tokens.json",
            "--dualwrite-root",
            "blocked",
            "--dualwrite-run-label",
            "run",
            "--dualwrite-case-label",
            "case",
        ],
        "physical.reml",
    );
    assert!(output.status.success(), "{:?}", output);
    let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        envelope["summary"]["inputs"],
        serde_json::json!(["logical.reml"])
    );
    assert!(!root.path().join("blocked/tokens.json").exists());
    assert!(!root.path().join("blocked/run").exists());
}
