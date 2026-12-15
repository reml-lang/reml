use serde_json::Value;
use std::collections::BTreeSet;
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

fn run_reml_frontend_json(example_rel: &str) -> (i32, Vec<String>) {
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
    let diagnostics = envelope
        .get("diagnostics")
        .and_then(Value::as_array)
        .expect("diagnostics should be an array");

    let mut codes = BTreeSet::new();
    for diag in diagnostics {
        if let Some(code) = diag.get("code").and_then(Value::as_str) {
            codes.insert(code.to_string());
            continue;
        }
        if let Some(first) = diag
            .get("codes")
            .and_then(Value::as_array)
            .and_then(|values| values.first())
            .and_then(Value::as_str)
        {
            codes.insert(first.to_string());
        }
    }

    (
        output.status.code().unwrap_or(-1),
        codes.into_iter().collect(),
    )
}

#[test]
fn std_text_base_text_executes_via_frontend() {
    let (exit_code, codes) =
        run_reml_frontend_json("tests/examples/practical/std_text/base_text/canonical.reml");
    assert_eq!(exit_code, 0, "base_text practical sample should exit 0");
    assert!(
        codes.is_empty(),
        "base_text practical sample diagnostics: {codes:?}"
    );
}

#[test]
fn std_text_unicode_executes_via_frontend() {
    let (exit_code, codes) =
        run_reml_frontend_json("tests/examples/practical/std_text/unicode/grapheme_nfc_mix.reml");
    assert_eq!(exit_code, 0, "unicode practical sample should exit 0");
    assert!(
        codes.is_empty(),
        "unicode practical sample diagnostics: {codes:?}"
    );
}

#[test]
fn std_text_unicode_edge_fixture_executes_via_frontend() {
    let (exit_code, codes) =
        run_reml_frontend_json("tests/examples/practical/std_text/unicode/grapheme_boundary_edge.reml");
    assert_eq!(exit_code, 0, "unicode edge fixture should exit 0");
    assert!(
        codes.is_empty(),
        "unicode edge fixture diagnostics: {codes:?}"
    );
}

#[test]
fn std_text_pretty_extension_executes_via_frontend() {
    let (exit_code, codes) =
        run_reml_frontend_json("tests/examples/practical/std_text/pretty/layout_width_basic.reml");
    assert_eq!(
        exit_code, 0,
        "pretty extension representative should exit 0"
    );
    assert!(
        codes.is_empty(),
        "pretty extension representative diagnostics: {codes:?}"
    );
}

#[test]
fn std_text_regex_extension_executes_via_frontend() {
    let (exit_code, codes) =
        run_reml_frontend_json("tests/examples/practical/std_text/regex/canonical.reml");
    assert_eq!(exit_code, 0, "regex extension representative should exit 0");
    assert!(
        codes.is_empty(),
        "regex extension representative diagnostics: {codes:?}"
    );
}

#[test]
fn std_text_template_extension_executes_via_frontend() {
    let (exit_code, codes) =
        run_reml_frontend_json("tests/examples/practical/std_text/template/canonical.reml");
    assert_eq!(
        exit_code, 0,
        "template extension representative should exit 0"
    );
    assert!(
        codes.is_empty(),
        "template extension representative diagnostics: {codes:?}"
    );
}
