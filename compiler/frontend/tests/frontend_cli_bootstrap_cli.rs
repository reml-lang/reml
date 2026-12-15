//! Pins public behavior for command rejection and the order of pipeline auditing, output, and exit.
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::tempdir;
fn run(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .current_dir(root)
        .args(args)
        .env("REML_CLI_SUBSYSTEM_PROTOCOL", "reml.cli-subsystem/1")
        .output()
        .unwrap()
}
fn events(output: &Output) -> Vec<Value> {
    String::from_utf8_lossy(&output.stderr)
        .lines()
        .filter(|line| line.starts_with('{'))
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}
#[test]
fn successful_and_diagnostic_failure_runs_complete_pipeline_before_public_exit() {
    let root = tempdir().unwrap();
    for (source, exit) in [
        ("fn main() -> Int64 { 42 }", 0),
        ("fn main() -> Int64 { missing_name }", 1),
    ] {
        fs::write(root.path().join("main.reml"), source).unwrap();
        let output = run(
            root.path(),
            &[
                "--no-runtime-phase",
                "--emit-audit",
                "--output",
                "json",
                "main.reml",
            ],
        );
        assert_eq!(output.status.code(), Some(exit));
        let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
        let events = events(&output);
        assert_eq!(
            events.len(),
            2,
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            events[0]["envelope"]["metadata"]["event.kind"],
            "pipeline_started"
        );
        assert_eq!(
            events[1]["envelope"]["metadata"]["event.kind"],
            "pipeline_completed"
        );
        assert_eq!(
            events[1]["envelope"]["metadata"]["pipeline.diagnostics"],
            envelope["diagnostics"].as_array().unwrap().len()
        );
    }
}
#[test]
fn input_failure_keeps_started_failed_events_and_empty_stdout() {
    let root = tempdir().unwrap();
    let output = run(
        root.path(),
        &[
            "--no-runtime-phase",
            "--emit-audit",
            "--output",
            "json",
            "missing.reml",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let events = events(&output);
    assert_eq!(events.len(), 2);
    assert_eq!(
        events[0]["envelope"]["metadata"]["event.kind"],
        "pipeline_started"
    );
    assert_eq!(
        events[1]["envelope"]["metadata"]["event.kind"],
        "pipeline_failed"
    );
    assert_eq!(
        events[1]["envelope"]["metadata"]["error.code"],
        "cli.pipeline.failure"
    );
}
#[test]
fn secondary_command_rejections_keep_distinct_prefixes_exit_and_no_pipeline_events() {
    let root = tempdir().unwrap();
    for (args, exit, prefix) in [
        (vec!["--format-document", "--unknown"], 2, "[FORMAT]"),
        (vec!["plugin", "unknown"], 1, "[PLUGIN]"),
        (vec!["--capability", "unknown"], 1, "[CAPABILITY]"),
    ] {
        let output = run(root.path(), &args);
        assert_eq!(output.status.code(), Some(exit));
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8_lossy(&output.stderr).starts_with(prefix));
        assert!(events(&output).is_empty());
    }
}
