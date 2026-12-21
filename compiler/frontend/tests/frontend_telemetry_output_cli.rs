//! Pins default and explicit telemetry paths, output order, stopping after I/O failures, and rejection of invalid arguments.
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::tempdir;
fn run(root: &Path, options: &[&str]) -> Output {
    fs::write(
        root.join("main.reml"),
        "fn first() -> Int64 { 1 }\nfn second() -> Int64 { first() }",
    )
    .unwrap();
    Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .current_dir(root)
        .args([
            "--no-runtime-phase",
            "--output",
            "json",
            "--emit-effects-metrics",
            "metrics.json",
        ])
        .args(options)
        .arg("main.reml")
        .output()
        .unwrap()
}
fn read(root: &Path, path: &str) -> Value {
    serde_json::from_slice(&fs::read(root.join(path)).unwrap()).unwrap()
}
#[test]
fn requests_keep_default_unicode_path_dot_metadata_and_log_order() {
    let root = tempdir().unwrap();
    let output = run(
        root.path(),
        &[
            "--emit-telemetry",
            "constraint_graph",
            "--emit-telemetry",
            " constraint_graph = 日本😀.json ",
        ],
    );
    assert!(output.status.success());
    // Windows では出力先ディレクトリとファイル名が `\` で結合される。
    assert_eq!(String::from_utf8(output.stderr).unwrap().replace('\\', "/"), "[TELEMETRY] constraint_graph を tmp/telemetry/main-constraint_graph.json へ書き出しました\n[TELEMETRY] constraint_graph を 日本😀.json へ書き出しました\n");
    for (path, dot) in [
        (
            "tmp/telemetry/main-constraint_graph.json",
            "tmp/telemetry/main-constraint_graph.dot",
        ),
        ("日本😀.json", "日本😀.dot"),
    ] {
        let value = read(root.path(), path);
        assert_eq!(value["schema_version"], "3.0.0-alpha");
        assert_eq!(value["input"], "main.reml");
        assert_eq!(
            value["graph"]["export_dot"]
                .as_str()
                .unwrap()
                .replace('\\', "/"),
            dot
        );
        assert_eq!(value["functions"].as_array().unwrap().len(), 2);
        assert_eq!(value["functions"][0]["name"], "first");
        assert_eq!(value["functions"][1]["name"], "second");
        assert!(!root.path().join(dot).exists());
    }
}
#[test]
fn io_failure_keeps_prior_outputs_and_stops_before_later_request() {
    let root = tempdir().unwrap();
    fs::write(root.path().join("blocked"), "file").unwrap();
    let output = run(
        root.path(),
        &[
            "--emit-telemetry",
            "constraint_graph=first.json",
            "--emit-telemetry",
            "constraint_graph=blocked/second.json",
            "--emit-telemetry",
            "constraint_graph=never.json",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.starts_with("[TELEMETRY] constraint_graph を first.json へ書き出しました\nError:")
    );
    assert!(!stderr.contains("never.json"));
    assert!(root.path().join("metrics.json").exists());
    assert!(root.path().join("first.json").exists());
    assert!(!root.path().join("never.json").exists());
}
#[test]
fn malformed_kind_is_rejected_and_empty_path_uses_default() {
    for value in ["", " =ignored", "unknown"] {
        let root = tempdir().unwrap();
        let output = run(root.path(), &["--emit-telemetry", value]);
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8(output.stderr)
            .unwrap()
            .contains("--emit-telemetry"));
        assert!(!root.path().join("metrics.json").exists());
    }
    let root = tempdir().unwrap();
    assert!(
        run(root.path(), &["--emit-telemetry", "constraint_graph= "])
            .status
            .success()
    );
    assert!(root
        .path()
        .join("tmp/telemetry/main-constraint_graph.json")
        .exists());
}
