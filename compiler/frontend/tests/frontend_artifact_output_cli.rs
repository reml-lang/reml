//! Pins the order of artifact I/O failures and the outputs left at telemetry and dual-write boundaries.
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::tempdir;
const OUTPUTS: [(&str, &str); 7] = [
    ("--emit-ast", "ast.json"),
    ("--emit-typed-ast", "typed.json"),
    ("--emit-mir", "mir.json"),
    ("--emit-constraints", "constraints.json"),
    ("--emit-typeck-debug", "debug.json"),
    ("--emit-effects-metrics", "metrics.json"),
    ("--emit-impl-registry", "impl.json"),
];
fn run(root: &Path, blocked: Option<usize>, options: &[&str]) -> Output {
    fs::write(root.join("main.reml"), "fn main() -> Int64 { 42 }").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_reml_frontend"));
    command
        .current_dir(root)
        .args(["--no-runtime-phase", "--output", "json"]);
    for (i, (flag, path)) in OUTPUTS.iter().enumerate() {
        command.arg(flag).arg(if blocked == Some(i) {
            format!("blocked/{path}")
        } else {
            (*path).to_string()
        });
    }
    command.args(options).arg("main.reml").output().unwrap()
}
#[test]
fn every_public_output_failure_preserves_only_prior_outputs() {
    for blocked in 0..OUTPUTS.len() {
        let root = tempdir().unwrap();
        fs::write(root.path().join("blocked"), "file").unwrap();
        let output = run(root.path(), Some(blocked), &[]);
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8(output.stderr)
            .unwrap()
            .starts_with("Error:"));
        for (i, (_, path)) in OUTPUTS.iter().enumerate() {
            assert_eq!(
                root.path().join(path).is_file(),
                i < blocked,
                "blocked={blocked} path={path}"
            );
        }
    }
}
#[test]
fn telemetry_failure_follows_public_outputs_and_prevents_dualwrite() {
    let root = tempdir().unwrap();
    fs::write(root.path().join("blocked"), "file").unwrap();
    let output = run(
        root.path(),
        None,
        &[
            "--emit-telemetry",
            "constraint_graph=first.json",
            "--emit-telemetry",
            "constraint_graph=blocked/fail.json",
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
    assert!(String::from_utf8(output.stderr)
        .unwrap()
        .starts_with("[TELEMETRY] constraint_graph を first.json へ書き出しました\nError:"));
    for (_, path) in OUTPUTS {
        assert!(root.path().join(path).is_file());
    }
    assert!(root.path().join("first.json").is_file());
    assert!(root.path().join("dual/run/case").is_dir());
    assert!(!root.path().join("dual/run/case/typeck").exists());
}
#[test]
fn dualwrite_constraint_failure_preserves_config_metrics_typed_mir_only() {
    let root = tempdir().unwrap();
    let base = root.path().join("dual/run/case");
    fs::create_dir_all(base.join("typeck/constraints.rust.json")).unwrap();
    let output = run(
        root.path(),
        None,
        &[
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
    for (_, path) in OUTPUTS {
        assert!(root.path().join(path).is_file());
    }
    for path in [
        "typeck/config.json",
        "typeck/metrics.json",
        "typeck/typed-ast.rust.json",
        "typeck/mir.rust.json",
    ] {
        assert!(base.join(path).is_file());
    }
    for path in [
        "typeck/typeck-debug.rust.json",
        "typeck/impl-registry.rust.json",
        "parse/ast.rust.json",
        "parse/packrat_cache.json",
        "parse/parser_run_config.rust.json",
    ] {
        assert!(!base.join(path).exists());
    }
}
