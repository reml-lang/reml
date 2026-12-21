//! Verifies capability enrichment, debug source mapping, and provenance in both MIR outputs from the CLI.
use serde_json::Value;
use std::{fs, path::Path, process::Command};
use tempfile::tempdir;

fn compile(root: &Path, options: &[&str]) -> (Value, Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .current_dir(root)
        .args([
            "--no-runtime-phase",
            "--output",
            "json",
            "--runtime-capabilities",
            "net.connect@stable,fs.read@stable",
            "--effect-stage-capability",
            "stable",
            "--emit-mir",
            "mir.json",
            "--emit-typeck-debug",
            "typeck.json",
        ])
        .args(options)
        .arg("main.reml")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let mir: Value = serde_json::from_slice(&fs::read(root.join("mir.json")).unwrap()).unwrap();
    let debug: Value =
        serde_json::from_slice(&fs::read(root.join("typeck.json")).unwrap()).unwrap();
    for key in ["run_config", "diagnostics_metadata", "debug"] {
        assert_eq!(mir[key], debug["mir"][key], "両MIRの{key}");
    }
    let provenance: Value = serde_json::from_str(
        mir["diagnostics_metadata"]["cfg.provenance"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        mir["diagnostics_metadata"]["cfg.environment_sha256"],
        provenance["environment_sha256"]
    );
    assert_eq!(provenance["environment_sha256"].as_str().unwrap().len(), 64);
    for function in mir["functions"].as_array().unwrap() {
        let seal = reml_mir::mir_function_allocation_body_sha256(function).unwrap();
        assert_eq!(
            function["allocation_body_sha256"].as_str(),
            Some(seal.as_str())
        );
        let mirrored = debug["mir"]["functions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["name"] == function["name"])
            .unwrap();
        assert_eq!(
            function["capability_requirements"],
            mirrored["capability_requirements"]
        );
        for requirement in function["capability_requirements"]
            .as_array()
            .into_iter()
            .flatten()
        {
            assert_eq!(requirement["compile_grant_stage"], "stable");
            assert_eq!(
                requirement["runtime_effective_grants"],
                serde_json::json!(["fs.read", "net.connect"])
            );
        }
    }
    (mir, provenance)
}

fn source_for<'a>(mir: &'a Value, name: &str) -> &'a str {
    let function = mir["debug"]["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == name)
        .unwrap();
    let source = mir["debug"]["sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == function["source"]["fileId"])
        .unwrap();
    source["path"].as_str().unwrap()
}

#[test]
fn single_source_uses_logical_label_and_carries_pruning_provenance() {
    let root = tempdir().unwrap();
    fs::write(root.path().join("main.reml"), "module main\n@cfg(feature: \"disabled\")\nfn removed() = missing_name\n@requires_capability(id: \"net.connect\", stage: \"stable\")\nfn main() -> Int64 { 42 }").unwrap();
    let (mir, provenance) = compile(root.path(), &["--source-label", "表示😀.reml"]);
    assert_eq!(source_for(&mir, "main"), "表示😀.reml");
    assert!(mir["functions"]
        .as_array()
        .unwrap()
        .iter()
        .all(|f| f["name"] != "removed"));
    assert!(provenance["decisions"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["adopted"] == false && d["reason"] == "predicate_false_removed"));
    assert_eq!(
        mir["functions"][0]["capability_requirements"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn multiple_sources_keep_physical_entry_and_each_function_attribution_in_input_order() {
    let root = tempdir().unwrap();
    fs::write(
        root.path().join("main.reml"),
        "module main\nuse package.helper as helper\nfn main() -> Int64 { helper.answer() }",
    )
    .unwrap();
    fs::write(root.path().join("helper.reml"), "module helper\n@requires_capability(id: \"net.connect\", stage: \"stable\")\npub fn answer() -> Int64 { 42 }").unwrap();
    fs::write(
        root.path().join("other.reml"),
        "module other\npub fn value() -> Int64 { 7 }",
    )
    .unwrap();
    for names in [["helper.reml", "other.reml"], ["other.reml", "helper.reml"]] {
        let (mir, _) = compile(
            root.path(),
            &[
                "--source-label",
                "表示😀.reml",
                "--source-module",
                names[0],
                "--source-module",
                names[1],
            ],
        );
        assert!(std::path::Path::new(source_for(&mir, "main")).ends_with("main.reml"));
        assert!(
            std::path::Path::new(source_for(&mir, "root.helper.answer")).ends_with("helper.reml")
        );
        assert!(std::path::Path::new(source_for(&mir, "root.other.value")).ends_with("other.reml"));
        let sources = mir["debug"]["sources"].as_array().unwrap();
        assert!(sources[1]["path"].as_str().unwrap().ends_with(names[0]));
        assert!(sources[2]["path"].as_str().unwrap().ends_with(names[1]));
    }
}
