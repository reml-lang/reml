use serde_json::Value;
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

fn run_reml_frontend_json(example_rel: &str) -> (i32, Value) {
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
    (output.status.code().unwrap_or(-1), envelope)
}

#[test]
fn embedded_dsl_practical_samples_execute_via_frontend() {
    for (sample, expected_parent_id) in [
        (
            "tests/examples/practical/embedded_dsl/markdown_reml_basic.reml",
            None,
        ),
        (
            "tests/examples/practical/embedded_dsl/markdown_reml_parallel.reml",
            None,
        ),
        (
            "tests/examples/practical/embedded_dsl/markdown_reml_error.reml",
            None,
        ),
        (
            "tests/examples/practical/embedded_dsl/markdown_reml_conductor.reml",
            None,
        ),
        (
            "tests/examples/practical/embedded_dsl/markdown_reml_lsp.reml",
            None,
        ),
    ] {
        let (exit_code, envelope) = run_reml_frontend_json(sample);
        assert_eq!(exit_code, 0, "{sample} should exit 0");
        let diagnostics = envelope
            .get("diagnostics")
            .and_then(Value::as_array)
            .expect("diagnostics should be an array");
        assert!(
            diagnostics.is_empty(),
            "{sample} diagnostics should be empty: {diagnostics:?}"
        );
        let embeddings = envelope
            .get("summary")
            .and_then(|summary| summary.get("dsl_embeddings"))
            .and_then(Value::as_array)
            .expect("dsl_embeddings should be an array");
        assert_eq!(
            embeddings.len(),
            1,
            "{sample} should expose one dsl embedding"
        );
        let embedding = &embeddings[0];
        assert_eq!(
            embedding.get("dsl_id").and_then(Value::as_str),
            Some("reml"),
            "{sample} should record the embedded dsl id"
        );
        assert_eq!(
            embedding.get("mode").and_then(Value::as_str),
            Some("ParallelSafe"),
            "{sample} should record the embedded mode"
        );
        assert_eq!(
            embedding.get("parent_id").and_then(Value::as_str),
            expected_parent_id,
            "{sample} should record the expected parent DSL id"
        );
        let expected_root_id = expected_parent_id.unwrap_or("reml");
        assert_eq!(
            embedding.get("root_id").and_then(Value::as_str),
            Some(expected_root_id),
            "{sample} should record the expected root DSL id"
        );
        let path = embedding
            .get("path")
            .and_then(Value::as_array)
            .expect("path should be an array")
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>();
        let expected_path = match expected_parent_id {
            Some(parent_id) => vec![parent_id, "reml"],
            None => vec!["reml"],
        };
        assert_eq!(
            path, expected_path,
            "{sample} should record the expected graph path"
        );
        assert_eq!(
            embedding.get("depth").and_then(Value::as_u64),
            Some((expected_path.len() - 1) as u64),
            "{sample} should record the expected graph depth"
        );
        let edges = embedding
            .get("edges")
            .and_then(Value::as_array)
            .expect("edges should be an array");
        let expected_edge_count = expected_path.len().saturating_sub(1);
        assert_eq!(
            edges.len(),
            expected_edge_count,
            "{sample} should record the expected edge count"
        );
        let expected_has_lsp = sample.ends_with("markdown_reml_lsp.reml");
        assert_eq!(
            embedding.get("has_lsp").and_then(Value::as_bool),
            Some(expected_has_lsp),
            "{sample} should record whether the embedding has an LSP route"
        );
        assert!(
            embedding.get("span").is_some(),
            "{sample} should record an embedding span"
        );
    }
}
