//! Checks public parse-driver behavior for parser selection, profile and derive settings, and diagnostic output.
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::tempdir;
fn run(root: &Path, input: &str, source: &str, options: &[&str]) -> Output {
    fs::write(root.join(input), source).unwrap();
    Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .current_dir(root)
        .args(["--parse-driver", "--output", "json"])
        .args(options)
        .arg(input)
        .output()
        .unwrap()
}
#[test]
fn arithmetic_label_profile_and_lsp_derive_keep_their_output_shapes() {
    let root = tempdir().unwrap();
    let output = run(
        root.path(),
        "main.reml",
        "1+2",
        &[
            "--parse-driver-label",
            "日本 式",
            "--parse-driver-packrat",
            "off",
            "--parse-driver-profile-output",
            "profile.json",
        ],
    );
    assert!(output.status.success(), "{:?}", output);
    let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(envelope["diagnostics"], serde_json::json!([]));
    assert_eq!(
        envelope["summary"]["stats"],
        serde_json::json!({"diagnostic_count":0})
    );
    assert!(root.path().join("profile.json").is_file());
    let _: Value =
        serde_json::from_slice(&fs::read(root.path().join("profile.json")).unwrap()).unwrap();
    let output = run(
        root.path(),
        "main.reml",
        "1",
        &["--parse-driver-label", "日本 式"],
    );
    assert_eq!(output.status.code(), Some(1));
    let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(envelope["summary"]["stats"]["diagnostic_count"], 1);
    assert_eq!(
        envelope["diagnostics"][0]["code"],
        "parser.syntax.expected_tokens"
    );
    let output = run(root.path(), "main.reml", "1+2", &["--output", "lsp-derive"]);
    assert!(output.status.success(), "{:?}", output);
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(value.is_object());
}
#[test]
fn filename_dispatch_and_left_recursion_guard_keep_their_precedence() {
    let root = tempdir().unwrap();
    let output = run(root.path(), "core-parse-lexpack-basic.reml", "x=1;", &[]);
    assert!(output.status.success(), "{:?}", output);
    let output = run(
        root.path(),
        "core-parse-lexpack-basic.reml",
        "1+2",
        &[
            "--parse-driver-left-recursion-parser",
            "--parse-driver-left-recursion",
            "off",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(envelope["diagnostics"][0]["code"], "E4001");
    let output = run(
        root.path(),
        "main.reml",
        "1+2",
        &[
            "--parse-driver-left-recursion-parser",
            "--parse-driver-left-recursion",
            "on",
        ],
    );
    assert!(output.status.success(), "{:?}", output);
    let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(envelope["diagnostics"], serde_json::json!([]));
}
