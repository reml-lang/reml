//! Tests parser snapshots and the order of fatal and nonfatal I/O failures through the public CLI.
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::tempdir;
fn run(root: &Path, options: &[&str]) -> Output {
    fs::write(root.join("main.reml"), "fn main() -> Int64 { 42 }").unwrap();
    Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .current_dir(root)
        .args([
            "--no-runtime-phase",
            "--output",
            "json",
            "--trace",
            "--emit-ast",
            "ast.json",
            "--emit-mir",
            "mir.json",
        ])
        .args(options)
        .arg("main.reml")
        .output()
        .unwrap()
}
#[test]
fn parser_snapshots_match_summary_and_trace_rows_keep_their_order() {
    let root = tempdir().unwrap();
    let output = run(
        root.path(),
        &[
            "--emit-parse-debug",
            "parse.json",
            "--trace-output",
            "nested/trace.md",
        ],
    );
    assert!(output.status.success(), "{:?}", output);
    let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
    let debug: Value =
        serde_json::from_slice(&fs::read(root.path().join("parse.json")).unwrap()).unwrap();
    assert_eq!(debug["input"], "main.reml");
    assert_eq!(
        debug["parser_run_config"],
        envelope["summary"]["stats"]["run_config"]
    );
    assert_eq!(debug["diagnostics"], envelope["diagnostics"]);
    assert_eq!(
        debug["parse_result"],
        envelope["summary"]["stats"]["parse_result"]
    );
    assert_eq!(
        debug["stream_meta"],
        envelope["summary"]["stats"]["stream_meta"]
    );
    let trace = fs::read_to_string(root.path().join("nested/trace.md")).unwrap();
    assert!(trace.starts_with("# Parser Trace Events\n\n| # | kind | trace_id | span | label |\n|---|------|----------|------|-------|\n"));
    let events = debug["parse_result"]["trace_events"].as_array().unwrap();
    assert!(!events.is_empty());
    let rows: Vec<_> = trace.lines().skip(4).collect();
    assert_eq!(rows.len(), events.len());
    for (i, row) in rows.iter().enumerate() {
        assert!(row.starts_with(&format!("| {} | ", i + 1)));
    }
}
#[test]
fn trace_failure_is_nonfatal_but_parse_debug_failure_prevents_artifacts() {
    let root = tempdir().unwrap();
    fs::write(root.path().join("blocked"), "file").unwrap();
    let output = run(root.path(), &["--trace-output", "blocked/trace.md"]);
    assert!(output.status.success());
    assert!(root.path().join("ast.json").is_file());
    assert!(root.path().join("mir.json").is_file());
    assert!(String::from_utf8(output.stderr)
        .unwrap()
        .contains("[TRACE] トレースイベントの出力に失敗しました:"));
    let root = tempdir().unwrap();
    let output = run(
        root.path(),
        &[
            "--emit-parse-debug",
            "absent/parse.json",
            "--trace-output",
            "trace.md",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(!root.path().join("absent").exists());
    assert!(root.path().join("trace.md").is_file());
    assert!(!root.path().join("ast.json").exists());
    assert!(!root.path().join("mir.json").exists());
}

#[test]
fn dualwrite_failure_keeps_prior_public_artifacts_and_prevents_completed_output() {
    for (blocked, prior) in [
        ("typeck/config.json", None),
        ("typeck/mir.rust.json", Some("typeck/typed-ast.rust.json")),
        (
            "parse/ast.rust.json",
            Some("typeck/impl-registry.rust.json"),
        ),
    ] {
        let root = tempdir().unwrap();
        let dual = root.path().join("dual/run/case");
        fs::create_dir_all(dual.join(blocked)).unwrap();
        let output = run(
            root.path(),
            &[
                "--emit-audit",
                "--dualwrite-root",
                "dual",
                "--dualwrite-run-label",
                "run",
                "--dualwrite-case-label",
                "case",
            ],
        );
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        assert!(root.path().join("ast.json").is_file());
        assert!(root.path().join("mir.json").is_file());
        assert!(dual.join(blocked).is_dir());
        if let Some(prior) = prior {
            assert!(dual.join(prior).is_file());
        }
        let events: Vec<Value> = String::from_utf8(output.stderr)
            .unwrap()
            .lines()
            .filter(|line| line.starts_with('{'))
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(events.len(), 2);
        assert_eq!(
            events[0]["envelope"]["metadata"]["event.kind"],
            "pipeline_started"
        );
        assert_eq!(
            events[1]["envelope"]["metadata"]["event.kind"],
            "pipeline_failed"
        );
    }
}
