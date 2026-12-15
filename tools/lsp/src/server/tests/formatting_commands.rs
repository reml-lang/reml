//! Regression tests for formatting and its commands.
use super::*;

#[test]
fn stdio_server_returns_formatting_text_edit() {
    let did_open = br#"{
            "jsonrpc":"2.0",
            "method":"textDocument/didOpen",
            "params":{
                "textDocument":{
                    "uri":"file:///workspace/format.reml",
                    "languageId":"reml",
                    "version":1,
                    "text":"module workspace.format   \r\n\r\nfn foo() = 1\t"
                }
            }
        }"#;
    let formatting = br#"{
            "jsonrpc":"2.0",
            "id":22,
            "method":"textDocument/formatting",
            "params":{
                "textDocument":{"uri":"file:///workspace/format.reml"},
                "options":{"tabSize":2,"insertSpaces":true}
            }
        }"#;
    let exit = br#"{"jsonrpc":"2.0","method":"exit","params":{}}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, did_open).expect("didOpen frame should be writable");
    write_lsp_frame(&mut input, formatting).expect("formatting frame should be writable");
    write_lsp_frame(&mut input, exit).expect("exit frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    let mut out_reader = Cursor::new(output);
    let _publish = read_lsp_frame(&mut out_reader)
        .expect("publishDiagnostics should be readable")
        .expect("publishDiagnostics should exist");
    let response = read_lsp_frame(&mut out_reader)
        .expect("formatting response should be readable")
        .expect("formatting response should exist");
    let payload: Value =
        serde_json::from_slice(&response).expect("formatting response must be json");
    assert_eq!(payload.get("id"), Some(&json!(22)));
    let edits = payload
        .get("result")
        .and_then(Value::as_array)
        .expect("formatting result must be array");
    assert_eq!(edits.len(), 1);
    assert_eq!(
        edits[0].get("newText"),
        Some(&json!("module workspace.format\n\nfn foo() = 1\n"))
    );
    assert_eq!(
        edits[0].get("newText").and_then(Value::as_str),
        Some(
            crate::source_format::format_document_text(
                "module workspace.format   \r\n\r\nfn foo() = 1\t"
            )
            .as_str()
        )
    );
    assert_eq!(crate::source_format::FORMATTER_VERSION, "reml.formatter/1");
    assert_eq!(
        edits[0].get("range").and_then(|range| range.get("start")),
        Some(&json!({"line":0,"character":0}))
    );
    assert_eq!(state.session(), LspSessionState::Exited);
}

#[test]
fn stdio_server_returns_range_formatting_text_edit() {
    let did_open = br#"{
            "jsonrpc":"2.0",
            "method":"textDocument/didOpen",
            "params":{
                "textDocument":{
                    "uri":"file:///workspace/range_format.reml",
                    "languageId":"reml",
                    "version":1,
                    "text":"module workspace.range_format   \n\nfn foo() = 1\t\n"
                }
            }
        }"#;
    let formatting = br#"{
            "jsonrpc":"2.0",
            "id":26,
            "method":"textDocument/rangeFormatting",
            "params":{
                "textDocument":{"uri":"file:///workspace/range_format.reml"},
                "range":{
                    "start":{"line":2,"character":0},
                    "end":{"line":2,"character":13}
                },
                "options":{"tabSize":2,"insertSpaces":true}
            }
        }"#;
    let exit = br#"{"jsonrpc":"2.0","method":"exit","params":{}}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, did_open).expect("didOpen frame should be writable");
    write_lsp_frame(&mut input, formatting).expect("rangeFormatting frame should be writable");
    write_lsp_frame(&mut input, exit).expect("exit frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    let mut out_reader = Cursor::new(output);
    let _publish = read_lsp_frame(&mut out_reader)
        .expect("publishDiagnostics should be readable")
        .expect("publishDiagnostics should exist");
    let response = read_lsp_frame(&mut out_reader)
        .expect("rangeFormatting response should be readable")
        .expect("rangeFormatting response should exist");
    let payload: Value =
        serde_json::from_slice(&response).expect("rangeFormatting response must be json");
    assert_eq!(payload.get("id"), Some(&json!(26)));
    let edits = payload
        .get("result")
        .and_then(Value::as_array)
        .expect("rangeFormatting result must be array");
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].get("newText"), Some(&json!("fn foo() = 1")));
    assert_eq!(
        edits[0].get("range").and_then(|range| range.get("start")),
        Some(&json!({"line":2,"character":0}))
    );
    assert_eq!(state.session(), LspSessionState::Exited);
}

#[test]
fn stdio_server_executes_format_document_command() {
    let did_open = br#"{
            "jsonrpc":"2.0",
            "method":"textDocument/didOpen",
            "params":{
                "textDocument":{
                    "uri":"file:///workspace/command.reml",
                    "languageId":"reml",
                    "version":1,
                    "text":"module workspace.command   \n\nfn foo() = 1\t"
                }
            }
        }"#;
    let execute_command = br#"{
            "jsonrpc":"2.0",
            "id":25,
            "method":"workspace/executeCommand",
            "params":{
                "command":"reml.formatDocument",
                "arguments":[{"textDocument":{"uri":"file:///workspace/command.reml"}}]
            }
        }"#;
    let exit = br#"{"jsonrpc":"2.0","method":"exit","params":{}}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, did_open).expect("didOpen frame should be writable");
    write_lsp_frame(&mut input, execute_command).expect("executeCommand frame should be writable");
    write_lsp_frame(&mut input, exit).expect("exit frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    let mut out_reader = Cursor::new(output);
    let _publish = read_lsp_frame(&mut out_reader)
        .expect("publishDiagnostics should be readable")
        .expect("publishDiagnostics should exist");
    let response = read_lsp_frame(&mut out_reader)
        .expect("executeCommand response should be readable")
        .expect("executeCommand response should exist");
    let payload: Value =
        serde_json::from_slice(&response).expect("executeCommand response must be json");
    assert_eq!(payload.get("id"), Some(&json!(25)));
    let edits = payload
        .get("result")
        .and_then(|edit| edit.get("changes"))
        .and_then(|changes| changes.get("file:///workspace/command.reml"))
        .and_then(Value::as_array)
        .expect("executeCommand result must include text edits");
    assert_eq!(edits.len(), 1);
    assert_eq!(
        edits[0].get("newText"),
        Some(&json!("module workspace.command\n\nfn foo() = 1\n"))
    );
    assert_eq!(state.session(), LspSessionState::Exited);
}

#[test]
fn stdio_server_connects_test_codelens_to_exact_launch_identity() {
    let uri = "file:///workspace/lens.reml";
    let test_id = "workspace::workspace/lens.reml::works";
    let did_open = json!({
        "jsonrpc":"2.0",
        "method":"textDocument/didOpen",
        "params":{"textDocument":{
            "uri": uri,
            "languageId":"reml",
            "version":1,
            "text":"test works { expect true }"
        }}
    });
    let code_lens = json!({
        "jsonrpc":"2.0",
        "id":34,
        "method":"textDocument/codeLens",
        "params":{"textDocument":{"uri":uri}}
    });
    let execute = json!({
        "jsonrpc":"2.0",
        "id":35,
        "method":"workspace/executeCommand",
        "params":{
            "command": COMMAND_DEBUG_TEST,
            "arguments":[{"uri":uri,"testId":test_id}]
        }
    });
    let exit = json!({"jsonrpc":"2.0","method":"exit","params":{}});
    let mut input = Vec::new();
    write_lsp_frame(&mut input, did_open.to_string().as_bytes()).expect("didOpen");
    write_lsp_frame(&mut input, code_lens.to_string().as_bytes()).expect("codeLens");
    write_lsp_frame(&mut input, execute.to_string().as_bytes()).expect("executeCommand");
    write_lsp_frame(&mut input, exit.to_string().as_bytes()).expect("exit");

    let mut output = Vec::new();
    run_stdio_server(&mut Cursor::new(input), &mut output).expect("LSP run");
    let mut reader = Cursor::new(output);
    let _publish = read_lsp_frame(&mut reader).expect("publish read");
    let lenses: Value = serde_json::from_slice(
        &read_lsp_frame(&mut reader)
            .expect("codeLens read")
            .expect("codeLens response"),
    )
    .expect("codeLens JSON");
    let lenses = lenses["result"].as_array().expect("CodeLens array");
    assert_eq!(lenses.len(), 2);
    assert_eq!(lenses[0]["command"]["command"], json!(COMMAND_RUN_TEST));
    assert_eq!(
        lenses[0]["command"]["arguments"][0]["testId"],
        json!(test_id)
    );
    assert_eq!(lenses[1]["command"]["command"], json!(COMMAND_DEBUG_TEST));

    let launch: Value = serde_json::from_slice(
        &read_lsp_frame(&mut reader)
            .expect("launch read")
            .expect("launch response"),
    )
    .expect("launch JSON");
    assert_eq!(launch["result"]["schema"], json!("reml.test-launch/1"));
    assert_eq!(launch["result"]["mode"], json!("debug"));
    assert_eq!(launch["result"]["testId"], json!(test_id));
    assert_eq!(launch["result"]["arguments"][2], json!(test_id));
    assert_eq!(launch["result"]["arguments"][6], json!("debug"));
}

#[test]
fn stdio_server_returns_command_dry_run_preview() {
    let did_open = br#"{
            "jsonrpc":"2.0",
            "method":"textDocument/didOpen",
            "params":{
                "textDocument":{
                    "uri":"file:///workspace/dry_run.reml",
                    "languageId":"reml",
                    "version":1,
                    "text":"module workspace.dry_run   \n\nfn foo() = 1\t"
                }
            }
        }"#;
    let dry_run = br#"{
            "jsonrpc":"2.0",
            "id":26,
            "method":"reml/commandDryRun",
            "params":{
                "command":"reml.formatDocument",
                "arguments":[{"textDocument":{"uri":"file:///workspace/dry_run.reml"}}]
            }
        }"#;
    let exit = br#"{"jsonrpc":"2.0","method":"exit","params":{}}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, did_open).expect("didOpen frame should be writable");
    write_lsp_frame(&mut input, dry_run).expect("dryRun frame should be writable");
    write_lsp_frame(&mut input, exit).expect("exit frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    let mut out_reader = Cursor::new(output);
    let _publish = read_lsp_frame(&mut out_reader)
        .expect("publishDiagnostics should be readable")
        .expect("publishDiagnostics should exist");
    let response = read_lsp_frame(&mut out_reader)
        .expect("dryRun response should be readable")
        .expect("dryRun response should exist");
    let payload: Value = serde_json::from_slice(&response).expect("dryRun response must be json");
    assert_eq!(payload.get("id"), Some(&json!(26)));
    let result = payload.get("result").expect("dryRun result must exist");
    assert_eq!(
        result.get("protocol"),
        Some(&json!("reml.ide.codeActionCommandDryRun.v1"))
    );
    assert_eq!(result.get("command"), Some(&json!("reml.formatDocument")));
    assert_eq!(
        result.get("sideEffectClass"),
        Some(&json!("workspace-edit"))
    );
    assert_eq!(result.get("rollbackable"), Some(&json!(true)));
    let preview_edits = result
        .get("previewEdits")
        .and_then(Value::as_array)
        .expect("dryRun previewEdits must be array");
    assert_eq!(preview_edits.len(), 1);
    assert_eq!(state.session(), LspSessionState::Exited);
}
