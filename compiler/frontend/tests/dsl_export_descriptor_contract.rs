use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};
use tempfile::tempdir;

fn run_frontend(manifest: &Path, source: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .args([
            "--manifest",
            manifest.to_str().expect("manifest utf8"),
            source.to_str().expect("source utf8"),
        ])
        .output()
        .expect("reml_frontend")
}

fn run_frontend_emit_mir(manifest: &Path, source: &Path, mir: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .args([
            "--manifest",
            manifest.to_str().expect("manifest utf8"),
            "--emit-mir",
            mir.to_str().expect("mir utf8"),
            source.to_str().expect("source utf8"),
        ])
        .output()
        .expect("reml_frontend")
}

fn write_source(dir: &Path) -> std::path::PathBuf {
    let source = dir.join("entry.reml");
    fs::write(
        &source,
        r#"module Descriptor.Contract

@dsl_export(
  name: "DemoDsl",
  category: "config",
  version: "0.1",
  allows_effects: ["io.fs", "audit.emit"],
  requires_capabilities: ["fs", "audit"],
  stage_bounds: {
    minimum: Stage.Beta,
    current: Stage.Beta,
    maximum: Stage.Stable,
  }
)
pub fn export_dsl() -> Parser<int> = std.parse.ok(0)

fn main() -> int = 0
"#,
    )
    .expect("source");
    source
}

fn write_manifest(dir: &Path, effects: &str) -> std::path::PathBuf {
    let manifest = dir.join("reml.toml");
    fs::write(
        &manifest,
        format!(
            r#"[project]
name = "descriptor-contract"
version = "0.1.0"
kind = "application"

[dsl.demo]
entry = "entry.reml"
kind = "config"
exports = [{{ name = "DemoDsl", signature = {{ name = "DemoDsl", category = "config", version = "0.1", allows_effects = [{effects}], requires_capabilities = ["audit", "fs"], stage_bounds = {{ minimum = "beta", current = "beta", maximum = "stable" }} }} }}]
expect_effects = [{effects}]
expect_effects_stage = "beta"
capabilities = ["audit", "fs"]
"#
        ),
    )
    .expect("manifest");
    manifest
}

fn output_json(output: &std::process::Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "stdout json: {error}; stderr={}",
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

#[test]
fn source_and_manifest_share_versioned_descriptor() {
    let dir = tempdir().expect("tempdir");
    let source = write_source(dir.path());
    let manifest = write_manifest(dir.path(), r#""audit.emit", "io.fs""#);
    let output = run_frontend(&manifest, &source);
    let json = output_json(&output);
    assert!(
        output.status.success(),
        "descriptor contract: {:?}",
        json["diagnostics"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|diagnostic| diagnostic["message"].as_str())
            .collect::<Vec<_>>()
    );
    let descriptor = &json["summary"]["stats"]["dsl_exports"][0];
    assert_eq!(descriptor["schema_version"], "reml.dsl-export/1");
    assert_eq!(descriptor["name"], "DemoDsl");
    assert_eq!(descriptor["public"], true);
    assert_eq!(descriptor["version"], "0.1");
    assert_eq!(descriptor["allows_effects"][0], "audit.emit");
    assert_eq!(descriptor["requires_capabilities"][0], "audit");
    assert_eq!(descriptor["stage_bounds"]["minimum"], "beta");
    assert_eq!(descriptor["stage_bounds"]["maximum"], "stable");

    let mir_path = dir.path().join("entry.mir.json");
    let mir_output = run_frontend_emit_mir(&manifest, &source, &mir_path);
    assert!(mir_output.status.success(), "emit MIR must succeed");
    let mir: Value = serde_json::from_slice(&fs::read(mir_path).expect("MIR")).expect("MIR JSON");
    assert_eq!(mir["dsl_exports"][0]["schema_version"], "reml.dsl-export/1");
}

#[test]
fn effect_drift_is_a_structured_manifest_diagnostic() {
    let dir = tempdir().expect("tempdir");
    let source = write_source(dir.path());
    let manifest = write_manifest(dir.path(), r#""io.fs""#);
    let output = run_frontend(&manifest, &source);
    assert_eq!(output.status.code(), Some(1));
    let json = output_json(&output);
    let diagnostics = json["diagnostics"].as_array().expect("diagnostics");
    assert_eq!(diagnostics.len(), 1);
    let diagnostic = &diagnostics[0];
    assert_eq!(diagnostic["code"], "manifest.dsl.effect_mismatch");
    assert_eq!(diagnostic["stage"], "manifest_dsl");
    assert_eq!(
        diagnostic["extensions"]["config"]["key_path"],
        serde_json::json!(["dsl", "demo", "expect_effects"]),
    );
    let declaration = &diagnostic["extensions"]["manifest.source_declaration"];
    assert_eq!(
        diagnostic["extensions"]["manifest.dsl"],
        json!({"name":"demo","export":"DemoDsl"})
    );
    assert_eq!(
        diagnostic["extensions"]["manifest.comparison"],
        json!({
            "field": "allows_effects", "expected": ["io.fs"], "actual": ["audit.emit", "io.fs"]
        })
    );
    assert_eq!(diagnostic["audit"]["stage"], diagnostic["stage"]);
    assert_eq!(diagnostic["audit"]["code"], diagnostic["code"]);
    assert_eq!(
        diagnostic["audit"]["manifest.comparison"],
        diagnostic["extensions"]["manifest.comparison"]
    );
    assert_eq!(declaration["path"].as_str(), source.to_str());
    let bytes = fs::read_to_string(&source).expect("source text");
    let start = declaration["span"]["start"].as_u64().expect("source span") as usize;
    let end = declaration["span"]["end"].as_u64().expect("source span") as usize;
    assert!(bytes[start..end].starts_with("@dsl_export"));
}
