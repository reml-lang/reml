use std::fs;
use std::process::Command;

use reml_analysis_model::semantic_query::{SemanticQueryArtifact, SEMANTIC_QUERY_SCHEMA};

#[test]
fn semantic_query_cli_emits_read_only_one_function_artifact() {
    let temp = tempfile::tempdir().expect("tempdir");
    let source_path = temp.path().join("query.reml");
    fs::write(
        &source_path,
        "module Fixture.SemanticQuery\npub fn identity(value: Int64) -> Int64 = value\n",
    )
    .expect("fixture source");

    let output = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .args(["semantic-query", "--function", "identity"])
        .arg(&source_path)
        .output()
        .expect("semantic-query CLI");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let artifact: SemanticQueryArtifact =
        serde_json::from_slice(&output.stdout).expect("semantic query JSON");
    artifact.validate().expect("valid semantic query");
    assert_eq!(artifact.schema, SEMANTIC_QUERY_SCHEMA);
    assert_eq!(
        artifact.definition.def_id,
        "workspace::Fixture.SemanticQuery::identity"
    );
    assert_eq!(artifact.signature.parameters[0].ty, "Int64");
    assert_eq!(artifact.signature.return_type, "Int64");
}

#[test]
fn semantic_query_cli_rejects_unsealed_module_identity() {
    let temp = tempfile::tempdir().expect("tempdir");
    let source_path = temp.path().join("query.reml");
    fs::write(&source_path, "fn identity(value: Int64) -> Int64 = value\n")
        .expect("fixture source");

    let output = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .args(["semantic-query", "--function", "identity"])
        .arg(&source_path)
        .output()
        .expect("semantic-query CLI");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("semantic query requires an explicit module header"),
        "stderr: {stderr}"
    );
}

#[test]
fn semantic_query_cli_requires_lock_for_package_artifacts() {
    let temp = tempfile::tempdir().expect("tempdir");
    let source_path = temp.path().join("query.reml");
    fs::write(&source_path, "module Fixture.Query\nfn answer() = 42\n").expect("fixture source");

    let output = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .args([
            "semantic-query",
            "--function",
            "answer",
            "--trait-artifact",
            "missing.json",
        ])
        .arg(&source_path)
        .output()
        .expect("semantic-query CLI");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr)
        .contains("--trait-artifact には --trait-lock が必要です"));
}
