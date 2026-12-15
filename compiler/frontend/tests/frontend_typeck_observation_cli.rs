//! Pins metrics and implementation registry publication, dual-write support, and output for type and residual effect errors.
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::tempdir;
fn run(root: &Path, source: &str, options: &[&str]) -> Output {
    fs::write(root.join("main.reml"), source).unwrap();
    Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .current_dir(root)
        .args([
            "--no-runtime-phase",
            "--output",
            "json",
            "--emit-effects-metrics",
            "metrics.json",
            "--emit-impl-registry",
            "impl.json",
            "--dualwrite-root",
            "dual",
            "--dualwrite-run-label",
            "run",
            "--dualwrite-case-label",
            "case",
        ])
        .args(options)
        .arg("main.reml")
        .output()
        .unwrap()
}
fn read(root: &Path, name: &str) -> Value {
    serde_json::from_slice(&fs::read(root.join(name)).unwrap()).unwrap()
}
#[test]
fn metrics_and_registry_mirror_dualwrite_and_keep_labels_without_mir_output() {
    let root = tempdir().unwrap();
    let output = run(
        root.path(),
        "fn first() -> Int64 { 1 }\nfn second() -> Int64 { first() }",
        &[],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!root.path().join("mir.json").exists());
    assert_eq!(
        fs::read(root.path().join("metrics.json")).unwrap(),
        fs::read(root.path().join("dual/run/case/typeck/metrics.json")).unwrap()
    );
    let plain = read(root.path(), "impl.json");
    let mut dual = read(root.path(), "dual/run/case/typeck/impl-registry.rust.json");
    assert_eq!(dual["run_label"], "run");
    assert_eq!(dual["case_label"], "case");
    dual["run_label"] = Value::Null;
    dual["case_label"] = Value::Null;
    assert_eq!(plain, dual);
    let metrics = read(root.path(), "metrics.json");
    assert_eq!(metrics["typed_functions"].as_array().unwrap().len(), 2);
    assert_eq!(metrics["typed_functions"][0]["name"], "first");
    assert_eq!(metrics["typed_functions"][1]["name"], "second");
}
#[test]
fn type_error_still_publishes_observation_and_dualwrite_payloads() {
    let root = tempdir().unwrap();
    let output = run(root.path(), "fn main() -> Int64 { missing_name }", &[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stderr.is_empty());
    let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(!envelope["diagnostics"].as_array().unwrap().is_empty());
    assert_eq!(
        read(root.path(), "metrics.json"),
        read(root.path(), "dual/run/case/typeck/metrics.json")
    );
    assert!(
        read(root.path(), "metrics.json")["metrics"]["unresolved_identifiers"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert!(root.path().join("impl.json").exists());
    assert!(root
        .path()
        .join("dual/run/case/typeck/impl-registry.rust.json")
        .exists());
}
#[test]
fn residual_capability_rejection_has_equal_extension_and_audit_payloads() {
    let root = tempdir().unwrap();
    let output = run(root.path(), "fn source() -> Int !{audit} = 1\nfn make() -> ExecutionGraph<Unit, Int> = std.concurrency.plan.flow(source)\nfn execute(options: PlanRunOptions) -> Result<Int, ExecutionGraphError> = std.concurrency.plan.run(make(), (), options)", &["--effect-stage", "beta"]);
    assert_eq!(output.status.code(), Some(1));
    let metrics = read(root.path(), "metrics.json");
    let residual = &metrics["extensions"]["effects"]["residual"];
    assert!(residual["count"].as_u64().unwrap() > 0);
    assert_eq!(residual, &metrics["audit_metadata"]["effects.residual"]);
    assert_eq!(
        metrics,
        read(root.path(), "dual/run/case/typeck/metrics.json")
    );
}
