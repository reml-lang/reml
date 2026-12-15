//! Pins manifest export match and rejection order and entry path handling for the current syntax.
use serde_json::Value;
use std::{fs, path::Path, process::Command};
use tempfile::tempdir;

const VALID: &str = "@dsl_export(name: \"Demo\", category: \"config\", version: \"0.1\")\npub fn export_dsl() -> Parser<Int> { std.parse.ok(0) }\nfn main() -> Int { 0 }";
fn manifest(entry: &str, name: &str, version: &str) -> String {
    format!("[project]\nname=\"exports\"\nversion=\"1.0.0\"\nkind=\"application\"\n[dsl.demo]\nentry=\"{entry}\"\nkind=\"config\"\nexports=[{{name=\"{name}\",signature={{name=\"{name}\",category=\"config\",version=\"{version}\",allows_effects=[],requires_capabilities=[]}}}}]\n")
}
fn run(root: &Path, source: &str, config: &str, options: &[&str]) -> (i32, Value) {
    fs::write(root.join("main.reml"), source).unwrap();
    fs::write(root.join("reml.toml"), config).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .current_dir(root)
        .args([
            "--no-runtime-phase",
            "--output",
            "json",
            "--manifest",
            "reml.toml",
            "--emit-mir",
            "mir.json",
        ])
        .args(options)
        .arg("main.reml")
        .output()
        .unwrap();
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    (
        output.status.code().unwrap(),
        serde_json::from_slice(&output.stdout).unwrap(),
    )
}
fn codes(envelope: &Value) -> Vec<&str> {
    envelope["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap())
        .collect()
}

#[test]
fn matching_public_export_keeps_descriptor_and_mir_publication() {
    let root = tempdir().unwrap();
    let (code, envelope) = run(
        root.path(),
        VALID,
        &manifest("./main.reml", "Demo", "0.1"),
        &[],
    );
    assert_eq!(code, 0);
    assert!(codes(&envelope).is_empty());
    let mir: Value =
        serde_json::from_slice(&fs::read(root.path().join("mir.json")).unwrap()).unwrap();
    assert_eq!(mir["dsl_exports"][0]["name"], "Demo");
    assert_eq!(mir["dsl_exports"][0]["schema_version"], "reml.dsl-export/1");
    assert_eq!(mir["dsl_exports"][0]["type"], "() -> Parser<Int>");
}

#[test]
fn omitted_category_and_effect_expectations_allow_source_metadata() {
    let root = tempdir().unwrap();
    let source = VALID.replace(
        "version: \"0.1\"",
        "version: \"0.1\", allows_effects: [\"io.fs\"]",
    );
    let config = "[project]\nname=\"exports\"\nversion=\"1.0.0\"\n[dsl.demo]\nentry=\"main.reml\"\nexports=[\"Demo\"]\n";
    let (code, envelope) = run(root.path(), &source, config, &[]);
    assert_eq!(code, 0, "{:?}", codes(&envelope));
    let descriptor = &envelope["summary"]["stats"]["dsl_exports"][0];
    assert_eq!(descriptor["category"], "config");
    assert_eq!(descriptor["version"], "0.1");
    assert_eq!(descriptor["allows_effects"], serde_json::json!(["io.fs"]));

    let (code, envelope) = run(
        root.path(),
        &source,
        &format!("{config}expect_effects=[\"io.fs\"]\n"),
        &[],
    );
    assert_eq!(code, 0, "{:?}", codes(&envelope));
    fs::remove_file(root.path().join("mir.json")).unwrap();
    let (code, envelope) = run(
        root.path(),
        &source,
        &format!("{config}expect_effects=[]\n"),
        &[],
    );
    assert_eq!(code, 1);
    assert_eq!(codes(&envelope), ["manifest.dsl.effect_mismatch"]);
    let rendered = envelope["diagnostics"][0].to_string();
    assert!(rendered.contains("io.fs") && rendered.contains("manifest: []"));

    let (code, envelope) = run(
        root.path(),
        &source,
        &format!("{config}kind=\"language\"\n"),
        &[],
    );
    assert_eq!(code, 1);
    assert_eq!(codes(&envelope), ["config.dsl.export.category_mismatch"]);

    let without_category = source.replace("category: \"config\", ", "");
    let (code, envelope) = run(
        root.path(),
        &without_category,
        &format!("{config}kind=\"config\"\n"),
        &[],
    );
    assert_eq!(code, 1);
    assert_eq!(codes(&envelope), ["config.dsl.export.category_mismatch"]);
    assert_eq!(
        envelope["diagnostics"][0]["extensions"]["manifest.comparison"],
        serde_json::json!({"field": "category", "expected": "config", "actual": null}),
    );
}

#[test]
fn visibility_attribute_descriptor_and_missing_export_fail_in_manifest_order() {
    let root = tempdir().unwrap();
    let config = manifest("main.reml", "demo", "0.1").replace(
        "requires_capabilities=[]}}]",
        "requires_capabilities=[]}},\"Missing\"]",
    );
    let (code, envelope) = run(
        root.path(),
        "fn demo() -> Int64 { 0 }\nfn main() -> Int64 { demo() }",
        &config,
        &[],
    );
    assert_eq!(code, 1);
    assert!(!root.path().join("mir.json").exists());
    assert_eq!(
        codes(&envelope),
        [
            "config.dsl.export_not_public",
            "config.dsl.export_missing_attribute",
            "config.dsl.export.category_mismatch",
            "manifest.dsl.version_mismatch",
            "config.dsl.export_missing"
        ]
    );
}

#[test]
fn category_checks_precede_shared_descriptor_version_drift() {
    let root = tempdir().unwrap();
    let (code, envelope) = run(
        root.path(),
        &VALID.replace("category: \"config\"", "category: \"language\""),
        &manifest("main.reml", "Demo", "0.2"),
        &[],
    );
    assert_eq!(code, 1);
    assert!(!root.path().join("mir.json").exists());
    assert_eq!(
        codes(&envelope),
        [
            "config.dsl.export.category_mismatch",
            "config.dsl.export.category_mismatch",
            "manifest.dsl.version_mismatch"
        ]
    );
}

#[test]
fn unmatched_entry_is_skipped_and_parse_only_still_checks_matching_exports() {
    let root = tempdir().unwrap();
    fs::write(root.path().join("other.reml"), "fn other() -> Int64 { 7 }").unwrap();
    let (code, envelope) = run(
        root.path(),
        VALID,
        &manifest("other.reml", "Missing", "0.1"),
        &[],
    );
    assert_eq!(code, 0);
    assert!(codes(&envelope).is_empty());
    fs::remove_file(root.path().join("mir.json")).unwrap();
    let (code, envelope) = run(
        root.path(),
        "fn main() -> Int64 { missing_name }",
        &manifest("main.reml", "Missing", "0.1"),
        &["--emit-diagnostics"],
    );
    assert_eq!(code, 1);
    assert!(!root.path().join("mir.json").exists());
    assert_eq!(codes(&envelope), ["config.dsl.export_missing"]);
}

#[test]
fn signature_lists_canonicalize_and_missing_fields_use_entry_fallback() {
    let root = tempdir().unwrap();
    let source = VALID.replace(
        "version: \"0.1\"",
        "version: \"0.1\", allows_effects: [\"io.fs\", \"audit.emit\", \"io.fs\"], requires_capabilities: [\"fs\", \"audit\", \"fs\"]",
    );
    let explicit = manifest("main.reml", "Demo", "0.1").replace("allows_effects=[],requires_capabilities=[]", "allows_effects=[\"io.fs\",\"audit.emit\",\"io.fs\"],requires_capabilities=[\"fs\",\"audit\",\"fs\"]");
    let (code, envelope) = run(root.path(), &source, &explicit, &[]);
    assert_eq!(code, 0);
    assert!(codes(&envelope).is_empty());
    let mir: Value =
        serde_json::from_slice(&fs::read(root.path().join("mir.json")).unwrap()).unwrap();
    assert_eq!(
        mir["dsl_exports"][0]["allows_effects"],
        serde_json::json!(["audit.emit", "io.fs"])
    );
    assert_eq!(
        mir["dsl_exports"][0]["requires_capabilities"],
        serde_json::json!(["audit", "fs"])
    );
    fs::remove_file(root.path().join("mir.json")).unwrap();
    let fallback = manifest("main.reml", "Demo", "0.1").replace(",allows_effects=[],requires_capabilities=[]", "") + "expect_effects=[\"io.fs\",\"audit.emit\"]\nexpect_effects_stage=\"stable\"\ncapabilities=[\"fs\",\"audit\"]\n";
    let (code, envelope) = run(root.path(), &source, &fallback, &[]);
    assert_eq!(code, 1);
    assert!(!root.path().join("mir.json").exists());
    assert_eq!(codes(&envelope), ["manifest.dsl.stage_mismatch"]);
}

#[test]
fn mir_publishes_only_the_selected_export_from_the_source_candidates() {
    let root = tempdir().unwrap();
    let source = "@dsl_export(name: \"Shared\", category: \"config\", version: \"0.1\")\npub const shared: Parser<Int> = std.parse.ok(1)\n@dsl_export(name: \"Alpha\", category: \"config\", version: \"0.1\")\npub const alpha: Parser<Int> = std.parse.ok(3)\n@dsl_export(name: \"Shared\", category: \"config\", version: \"0.2\")\npub fn exported() -> Parser<Int> { std.parse.ok(2) }\nfn main() -> Int { 0 }";
    let (code, envelope) = run(
        root.path(),
        source,
        &manifest("main.reml", "Shared", "0.2"),
        &[],
    );
    assert_eq!(code, 0, "{:?}", codes(&envelope));
    assert!(codes(&envelope).is_empty());
    let mir: Value =
        serde_json::from_slice(&fs::read(root.path().join("mir.json")).unwrap()).unwrap();
    let exports = &mir["dsl_exports"];
    let candidates = &envelope["summary"]["stats"]["dsl_exports"];
    assert_eq!(candidates.as_array().unwrap().len(), 2);
    assert_eq!(candidates[0]["name"], "Alpha");
    assert_eq!(candidates[0]["declaration_kind"], "value");
    assert_eq!(exports.as_array().unwrap().len(), 1);
    assert_eq!(candidates[1]["name"], "Shared");
    assert!(candidates[1].get("type").is_none());
    assert_eq!(exports[0]["name"], "Shared");
    assert_eq!(exports[0]["declaration_kind"], "function");
    assert_eq!(exports[0]["version"], "0.2");
    assert_eq!(exports[0]["type"], "() -> Parser<Int>");
}

#[test]
fn mir_selects_exports_by_manifest_entry_file_and_name() {
    let root = tempdir().unwrap();
    let primary = format!("module app\n{VALID}");
    let additional = VALID
        .replace("0.1", "0.2")
        .replace(
            "-> Parser<Int> { std.parse.ok(0) }",
            r#"= std.parse.ok("text")"#,
        )
        .replace("fn main() -> Int { 0 }", "");
    fs::write(
        root.path().join("dsl.reml"),
        format!("module dsl\n{additional}"),
    )
    .unwrap();

    let (code, envelope) = run(
        root.path(),
        &primary,
        &manifest("./dsl.reml", "Demo", "0.2"),
        &["--source-module", "dsl.reml"],
    );
    assert_eq!(code, 0, "{:?}", codes(&envelope));
    let mir: Value =
        serde_json::from_slice(&fs::read(root.path().join("mir.json")).unwrap()).unwrap();
    let exports = mir["dsl_exports"].as_array().unwrap();
    assert_eq!(exports.len(), 1);
    assert_eq!(exports[0]["name"], "Demo");
    assert_eq!(exports[0]["version"], "0.2");
    assert_eq!(exports[0]["type"], "() -> Parser<Str>");
}

#[test]
fn published_value_and_execution_graph_keep_checked_types() {
    let root = tempdir().unwrap();
    let source = r#"
use std.concurrency.plan as Plan
@dsl_export(name: "Value")
pub const parser: Parser<Int> = std.parse.ok(0)
fn value() -> Int = 42
@dsl_export(name: "Graph")
pub fn graph() = Plan.flow(value)
fn main() -> Int { 0 }
"#;
    let config = "[project]\nname=\"exports\"\nversion=\"1.0.0\"\n[dsl.demo]\nentry=\"main.reml\"\nexports=[\"Graph\",\"Value\"]\n";
    let (code, envelope) = run(root.path(), source, config, &[]);
    assert_eq!(code, 0, "{:?}", codes(&envelope));
    let mir: Value =
        serde_json::from_slice(&fs::read(root.path().join("mir.json")).unwrap()).unwrap();
    let exports = mir["dsl_exports"].as_array().unwrap();
    assert_eq!(exports.len(), 2);
    assert_eq!(exports[0]["name"], "Graph");
    assert_eq!(exports[0]["declaration_kind"], "execution_graph");
    assert_eq!(exports[0]["type"], "() -> ExecutionGraph<Unit, Int>");
    assert_eq!(exports[1]["name"], "Value");
    assert_eq!(exports[1]["declaration_kind"], "value");
    assert_eq!(exports[1]["type"], "Parser<Int>");
}
