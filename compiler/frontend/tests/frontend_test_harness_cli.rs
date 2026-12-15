//! Pins CLI test profile selection, main replacement, rejection behavior, and artifact publication order.
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::tempdir;
const SOURCE: &str = "fn helper() -> Int64 { 1 }\nfn main() -> Int64 { 99 }\ntest first { expect helper() == 1 }\ntest second { require helper() == 1 }";
fn run(root: &Path, source: &str, identifier: &str, emit_mir: bool, options: &[&str]) -> Output {
    fs::write(root.join("main.reml"), source).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_reml_frontend"));
    command.current_dir(root).args([
        "--no-runtime-phase",
        "--output",
        "json",
        "--emit-ast",
        "ast.json",
        "--emit-typed-ast",
        "typed.json",
        "--emit-typeck-debug",
        "debug.json",
        "--test-harness",
        identifier,
    ]);
    if emit_mir {
        command.args(["--emit-mir", "mir.json"]);
    }
    command.args(options).arg("main.reml").output().unwrap()
}
fn read(root: &Path, name: &str) -> Value {
    serde_json::from_slice(&fs::read(root.join(name)).unwrap()).unwrap()
}
#[test]
fn selected_test_replaces_main_and_keeps_other_typed_tests() {
    for (source, identifier) in [
        (SOURCE.to_string(), "first"),
        (format!("module Cart.Price\n{SOURCE}"), "second"),
    ] {
        let root = tempdir().unwrap();
        let output = run(root.path(), &source, identifier, true, &[]);
        assert!(
            output.status.success(),
            "stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stderr.is_empty());
        let mir = read(root.path(), "mir.json");
        let tests = mir["test_descriptors"].as_array().unwrap();
        assert_eq!(tests.len(), 1);
        assert_eq!(tests[0]["identifier"], identifier);
        assert_eq!(tests[0]["harness_symbol"], "main");
        assert_eq!(tests[0]["source"]["logical_path"], "main.reml");
        let functions = mir["functions"].as_array().unwrap();
        assert_eq!(functions.iter().filter(|f| f["name"] == "main").count(), 1);
        assert!(functions.iter().any(|f| f["name"] == "helper"));
        let main = functions.iter().find(|f| f["name"] == "main").unwrap();
        assert_eq!(main["return_type"], "i64");
        assert!(main.get("is_public").is_none());
        assert_eq!(main["params"], serde_json::json!([]));
        for function in functions {
            let digest =
                reml_mir::mir_function_allocation_body_sha256(function).unwrap();
            assert_eq!(
                function["allocation_body_sha256"].as_str(),
                Some(digest.as_str())
            );
        }
        assert_eq!(
            read(root.path(), "typed.json")["module"]["tests"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        // The debug MIR preserves the production snapshot captured before test harness changes.
        assert!(read(root.path(), "debug.json")["mir"]["test_descriptors"].is_null());
    }
}
#[test]
fn missing_harness_preserves_prior_ast_outputs_and_blocks_mir() {
    let root = tempdir().unwrap();
    let output = run(root.path(), SOURCE, "missing", true, &[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "Error: Custom { kind: InvalidInput, error: \"test.harness.missing\" }\n"
    );
    assert!(root.path().join("ast.json").exists());
    assert!(root.path().join("typed.json").exists());
    assert!(!root.path().join("mir.json").exists());
    assert!(!root.path().join("debug.json").exists());
}
#[test]
fn absent_mir_and_parse_only_skip_harness_selection() {
    for (emit_mir, options) in [(false, vec![]), (true, vec!["--emit-diagnostics"])] {
        let root = tempdir().unwrap();
        let output = run(root.path(), SOURCE, "missing", emit_mir, &options);
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
        let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(envelope["diagnostics"].as_array().unwrap().is_empty());
        assert!(!root.path().join("mir.json").exists());
    }
}
