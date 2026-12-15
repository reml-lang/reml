use reml_lsp::{
    frame::{read_lsp_frame, write_lsp_frame},
    server::run_stdio_server,
};
use serde_json::{json, Value};
use std::{fs, io::Cursor, path::Path, process::Command};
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
pub fn export_dsl() -> Parser<Int> = std.parse.ok(0)

fn main() -> Int = 0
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

#[test]
fn lsp_publishes_the_same_manifest_comparison_and_related_toml_position() {
    let dir = tempdir().unwrap();
    let source = write_source(dir.path());
    let manifest = write_manifest(dir.path(), r#""io.fs""#);
    let original = fs::read_to_string(&source)
        .unwrap()
        .replace("DemoDsl", "駅😀");
    fs::write(&source, &original).unwrap();
    let toml = fs::read_to_string(&manifest)
        .unwrap()
        .replace("DemoDsl", "駅😀")
        .replace("expect_effects = [\"io.fs\"]\n", "");
    fs::write(&manifest, &toml).unwrap();
    let expected = output_json(&run_frontend(&manifest, &source));
    let expected = &expected["diagnostics"][0];
    assert_eq!(expected["code"], "manifest.dsl.effect_mismatch");

    let project_uri = format!("file://{}", dir.path().display());
    let source_uri = format!("{project_uri}/entry.reml");
    let fixed = original.replace(r#"["io.fs", "audit.emit"]"#, r#"["io.fs"]"#);
    let requests = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"rootUri":project_uri,"capabilities":{}}}),
        json!({"jsonrpc":"2.0","method":"initialized","params":{}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{
            "uri":source_uri,"languageId":"reml","version":1,"text":original
        }}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{
            "textDocument":{"uri":source_uri,"version":2},"contentChanges":[{"text":fixed}]
        }}),
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{
            "textDocument":{"uri":source_uri,"version":1},"contentChanges":[{"text":original}]
        }}),
        json!({"jsonrpc":"2.0","method":"exit"}),
    ];
    let mut input = Vec::new();
    for request in requests {
        write_lsp_frame(&mut input, request.to_string().as_bytes()).unwrap();
    }
    let mut output = Vec::new();
    run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
    let mut frames = Cursor::new(output);
    let mut notifications = Vec::new();
    while let Some(frame) = read_lsp_frame(&mut frames).unwrap() {
        let response: Value = serde_json::from_slice(&frame).unwrap();
        if response["method"] == "textDocument/publishDiagnostics" {
            notifications.push(response);
        }
    }
    assert_eq!(notifications.len(), 2);
    assert_eq!(notifications[0]["params"]["version"], 1);
    assert_eq!(notifications[1]["params"]["version"], 2);
    let diagnostics = notifications[0]["params"]["diagnostics"]
        .as_array()
        .unwrap();
    let mismatch = diagnostics
        .iter()
        .find(|item| item["code"] == expected["code"])
        .unwrap();
    assert_eq!(
        mismatch["range"]["start"],
        json!({"line": 2, "character": 0})
    );
    let shared = &mismatch["data"]["diagnostic"];
    assert_eq!(shared["stage"], expected["stage"]);
    assert_eq!(
        shared["extensions"]["manifest.dsl"],
        expected["extensions"]["manifest.dsl"]
    );
    assert_eq!(
        shared["extensions"]["manifest.comparison"],
        expected["extensions"]["manifest.comparison"]
    );
    let (row, line) = toml
        .lines()
        .enumerate()
        .find(|(_, line)| line.starts_with("exports"))
        .unwrap();
    let value = r#"["io.fs"]"#;
    let start = line[..line.find(value).unwrap()].encode_utf16().count();
    assert_eq!(
        mismatch["relatedInformation"][0]["location"],
        json!({
            "uri": format!("{project_uri}/reml.toml"),
            "range": {
                "start": {"line": row, "character": start},
                "end": {"line": row, "character": start + value.len()},
            },
        })
    );
    assert!(diagnostics
        .iter()
        .any(|item| item["code"] == "dsl.execution.environment_unverified"));
    let repaired = notifications[1]["params"]["diagnostics"]
        .as_array()
        .unwrap();
    assert_eq!(repaired.len(), 1);
    assert_eq!(repaired[0]["code"], "dsl.execution.environment_unverified");
    assert_eq!(repaired[0]["severity"], 3);
}
