use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;

#[test]
fn embedded_dsl_practical_samples_execute_via_frontend() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (sample, has_lsp) in [
        ("basic", false),
        ("parallel", false),
        ("error", false),
        ("conductor", false),
        ("lsp", true),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
            .args(["--output", "json"])
            .arg(format!(
                "tests/examples/practical/embedded_dsl/markdown_reml_{sample}.reml"
            ))
            .current_dir(&root)
            .output()
            .expect("reml_frontend should run");
        assert!(output.status.success(), "{sample}: {output:?}");
        let envelope: Value = serde_json::from_slice(&output.stdout).expect("JSON output");
        assert_eq!(envelope["diagnostics"], json!([]), "{sample}");

        let embeddings = envelope["summary"]["dsl_embeddings"]
            .as_array()
            .expect("dsl_embeddings should be an array");
        let [embedding] = embeddings.as_slice() else {
            panic!("{sample} should expose one embedding: {embeddings:?}");
        };
        for (field, expected) in [
            ("dsl_id", json!("reml")),
            ("mode", json!("ParallelSafe")),
            ("parent_id", Value::Null),
            ("root_id", json!("reml")),
            ("path", json!(["reml"])),
            ("depth", json!(0)),
            ("edges", json!([])),
            ("has_lsp", json!(has_lsp)),
        ] {
            assert_eq!(embedding[field], expected, "{sample} {field}");
        }
        assert!(embedding["span"].is_object(), "{sample} span");
    }
}
