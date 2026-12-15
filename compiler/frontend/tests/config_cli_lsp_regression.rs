//! CLI and LSP regression fixture for the canonical `std.system.config` sample.
//!
//! Checks that the canonical sample still works through the frontend CLI and
//! the LSP didOpen path, independently of the practical samples and runtime fixtures.

use reml_lsp::frame::{read_lsp_frame, write_lsp_frame};
use reml_lsp::server::run_stdio_server;
use serde_json::{json, Value};
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::process::Command;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("workspace root must resolve")
}

fn run_frontend(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .args(args)
        .output()
        .expect("reml_frontend の起動に失敗しました")
}

#[test]
fn cli_std_system_config_sample_succeeds() {
    let input =
        workspace_root().join("tests/examples/spec-gap-closure/core/config/config-s01-api-smoke.reml");
    let input = input
        .to_str()
        .expect("sample path should be valid UTF-8")
        .to_string();
    let output = run_frontend(&[input.as_str()]);
    assert!(
        output.status.success(),
        "std.system.config サンプルが CLI 経路で失敗しました: status={:?}, stderr={}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn lsp_did_open_std_system_config_sample_has_no_diagnostics() {
    let source_path =
        workspace_root().join("tests/examples/spec-gap-closure/core/config/config-s01-api-smoke.reml");
    let source = fs::read_to_string(&source_path).expect("sample source should exist");
    let did_open = json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": {
            "textDocument": {
                "uri": "file:///workspace/core-config-s01.reml",
                "languageId": "reml",
                "version": 1,
                "text": source,
            }
        }
    });
    let exit = json!({
        "jsonrpc": "2.0",
        "method": "exit",
        "params": {}
    });

    let mut input = Vec::new();
    write_lsp_frame(
        &mut input,
        serde_json::to_vec(&did_open)
            .expect("didOpen payload should serialize")
            .as_slice(),
    )
    .expect("didOpen frame should be writable");
    write_lsp_frame(
        &mut input,
        serde_json::to_vec(&exit)
            .expect("exit payload should serialize")
            .as_slice(),
    )
    .expect("exit frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    let mut out_reader = Cursor::new(output);
    let notification = read_lsp_frame(&mut out_reader)
        .expect("notification should be readable")
        .expect("publishDiagnostics should exist");
    let payload: Value =
        serde_json::from_slice(&notification).expect("notification should be valid json");
    let diagnostics = payload
        .get("params")
        .and_then(|v| v.get("diagnostics"))
        .and_then(Value::as_array)
        .expect("publishDiagnostics must include diagnostics array");
    assert!(
        diagnostics.is_empty(),
        "std.system.config サンプルの didOpen で診断が空であること: {diagnostics:?}"
    );
}
