//! Regression tests for the server lifecycle and document synchronization.
use super::*;

#[test]
fn stdio_server_returns_initialize_response() {
    let request_payload =
        br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"processId":null}}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, request_payload).expect("request frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    let mut out_reader = Cursor::new(output);
    let frame = read_lsp_frame(&mut out_reader)
        .expect("response frame read should succeed")
        .expect("response frame should exist");
    let response: JsonRpcResponse =
        serde_json::from_slice(&frame).expect("response json should be valid");

    assert_eq!(response.id, JsonRpcId::Number(1));
    assert!(response.error.is_none());
    let result = response.result.expect("initialize must return result");
    let capabilities = result
        .get("capabilities")
        .and_then(Value::as_object)
        .expect("initialize must include capabilities");
    assert!(capabilities.get("semanticTokensProvider").is_some());
    assert_eq!(capabilities.get("inlayHintProvider"), Some(&json!(true)));
    assert_eq!(
        capabilities.get("documentSymbolProvider"),
        Some(&json!(true))
    );
    assert_eq!(
        capabilities.get("workspaceSymbolProvider"),
        Some(&json!(true))
    );
    assert_eq!(capabilities.get("renameProvider"), Some(&json!(true)));
    assert_eq!(
        capabilities.get("implementationProvider"),
        Some(&json!(true))
    );
    assert_eq!(
        capabilities.get("documentFormattingProvider"),
        Some(&json!(true))
    );
    assert_eq!(
        capabilities.get("documentRangeFormattingProvider"),
        Some(&json!(true))
    );
    assert_eq!(capabilities.get("codeActionProvider"), Some(&json!(true)));
    assert_eq!(
        capabilities
            .get("experimental")
            .and_then(|value| value.get("reml"))
            .and_then(|value| value.get("commandDryRunProvider"))
            .and_then(|value| value.get("protocol")),
        Some(&json!(COMMAND_DRY_RUN_PROTOCOL))
    );
    assert_eq!(
        capabilities
            .get("experimental")
            .and_then(|value| value.get("reml"))
            .and_then(|value| value.get("protocol")),
        Some(&json!({
            "diagnosticSchema": "4.0.0",
            "positionEncoding": "utf-16",
            "formatterVersion": "reml.formatter/1",
            "canonicalLanguageProfile": {
                "id": "reml.canonical",
                "version": 7,
                "edition": "profile-7"
            }
        }))
    );
    assert_eq!(
        capabilities
            .get("experimental")
            .and_then(|value| value.get("reml"))
            .and_then(|value| value.get("dslExportDiscoveryProvider"))
            .and_then(|value| value.get("descriptorSchema")),
        Some(&json!("reml.dsl-export/1"))
    );
    assert_eq!(
        capabilities
            .get("experimental")
            .and_then(|value| value.get("reml"))
            .and_then(|value| value.get("embeddedDslProjectionProvider"))
            .and_then(|value| value.get("mapSchema")),
        Some(&json!("reml.embedding-map/1"))
    );
    assert_eq!(
        capabilities
            .get("experimental")
            .and_then(|value| value.get("reml"))
            .and_then(|value| value.get("stdParseAvailabilityProvider"))
            .and_then(|value| value.get("operationCount")),
        Some(&json!(209))
    );
    assert!(capabilities.get("signatureHelpProvider").is_some());
    let commands = capabilities
        .get("executeCommandProvider")
        .and_then(|provider| provider.get("commands"))
        .and_then(Value::as_array)
        .expect("initialize must include executeCommandProvider commands");
    assert!(commands.contains(&json!(COMMAND_FORMAT_DOCUMENT)));
    assert!(commands.contains(&json!(COMMAND_REFRESH_DIAGNOSTICS)));
    assert!(commands.contains(&json!(COMMAND_RUN_TEST)));
    assert!(commands.contains(&json!(COMMAND_DEBUG_TEST)));
    assert!(capabilities.get("codeLensProvider").is_some());
    assert_eq!(
        result
            .get("serverInfo")
            .and_then(Value::as_object)
            .and_then(|obj| obj.get("name"))
            .and_then(Value::as_str),
        Some("reml_frontend")
    );
    assert_eq!(state.session(), LspSessionState::WaitingInitialized);
}

#[test]
fn stdio_server_records_initialized_transition() {
    let initialized_payload = br#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, initialized_payload).expect("initialized frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    assert!(output.is_empty());
    assert_eq!(state.session(), LspSessionState::Initialized);
}

#[test]
fn stdio_server_returns_null_for_shutdown_request() {
    let shutdown_payload =
        br#"{"jsonrpc":"2.0","id":"shutdown-1","method":"shutdown","params":null}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, shutdown_payload).expect("shutdown frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    let mut out_reader = Cursor::new(output);
    let frame = read_lsp_frame(&mut out_reader)
        .expect("response frame read should succeed")
        .expect("response frame should exist");
    let response: JsonRpcResponse =
        serde_json::from_slice(&frame).expect("response json should be valid");
    let response_value: Value =
        serde_json::from_slice(&frame).expect("response value should be valid");

    assert_eq!(response.id, JsonRpcId::String("shutdown-1".to_string()));
    assert_eq!(response_value.get("result"), Some(&Value::Null));
    assert!(response.error.is_none());
    assert_eq!(state.session(), LspSessionState::ShutdownRequested);
}

#[test]
fn stdio_server_stops_on_exit_notification() {
    let exit_payload = br#"{"jsonrpc":"2.0","method":"exit","params":{}}"#;
    let initialize_payload =
        br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"processId":null}}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, exit_payload).expect("exit frame should be writable");
    write_lsp_frame(&mut input, initialize_payload).expect("initialize frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    assert!(output.is_empty());
    assert_eq!(state.session(), LspSessionState::Exited);
}

#[test]
fn stdio_server_returns_method_not_found_for_unknown_request() {
    let payload = br#"{"jsonrpc":"2.0","id":99,"method":"workspace/unknown","params":{}}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, payload).expect("request frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    let mut out_reader = Cursor::new(output);
    let frame = read_lsp_frame(&mut out_reader)
        .expect("response frame read should succeed")
        .expect("response frame should exist");
    let response: JsonRpcResponse =
        serde_json::from_slice(&frame).expect("response json should be valid");

    assert_eq!(response.id, JsonRpcId::Number(99));
    let error = response.error.expect("unknown method must return error");
    assert_eq!(error.code, -32601);
    assert_eq!(error.message, "Method not found");
    assert_eq!(
        error.data.and_then(|value| value.get("method").cloned()),
        Some(Value::String("workspace/unknown".to_string()))
    );
    assert_eq!(state.session(), LspSessionState::WaitingInitialized);
}

#[test]
fn stdio_server_handles_minimal_lifecycle_sequence() {
    let initialize =
        br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"processId":null}}"#;
    let initialized = br#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#;
    let shutdown = br#"{"jsonrpc":"2.0","id":2,"method":"shutdown","params":null}"#;
    let exit = br#"{"jsonrpc":"2.0","method":"exit","params":{}}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, initialize).expect("initialize frame should be writable");
    write_lsp_frame(&mut input, initialized).expect("initialized frame should be writable");
    write_lsp_frame(&mut input, shutdown).expect("shutdown frame should be writable");
    write_lsp_frame(&mut input, exit).expect("exit frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    let mut out_reader = Cursor::new(output);
    let first = read_lsp_frame(&mut out_reader)
        .expect("first response should be readable")
        .expect("first response should exist");
    let second = read_lsp_frame(&mut out_reader)
        .expect("second response should be readable")
        .expect("second response should exist");
    let no_more = read_lsp_frame(&mut out_reader).expect("EOF check should succeed");

    let initialize_response: JsonRpcResponse =
        serde_json::from_slice(&first).expect("initialize response must be valid");
    let shutdown_response: JsonRpcResponse =
        serde_json::from_slice(&second).expect("shutdown response must be valid");

    assert_eq!(initialize_response.id, JsonRpcId::Number(1));
    assert!(initialize_response.result.is_some());
    assert_eq!(shutdown_response.id, JsonRpcId::Number(2));
    assert!(shutdown_response.error.is_none());
    assert!(no_more.is_none());
    assert_eq!(state.session(), LspSessionState::Exited);
}

#[test]
fn stdio_server_tracks_document_store_for_text_document_notifications() {
    let did_open = br#"{
            "jsonrpc":"2.0",
            "method":"textDocument/didOpen",
            "params":{
                "textDocument":{
                    "uri":"file:///workspace/main.reml",
                    "languageId":"reml",
                    "version":1,
                    "text":"let answer = 41;\n"
                }
            }
        }"#;
    let did_change = br#"{
            "jsonrpc":"2.0",
            "method":"textDocument/didChange",
            "params":{
                "textDocument":{"uri":"file:///workspace/main.reml","version":2},
                "contentChanges":[
                    {
                        "range":{"start":{"line":0,"character":13},"end":{"line":0,"character":15}},
                        "text":"42"
                    }
                ]
            }
        }"#;
    let did_save = br#"{
            "jsonrpc":"2.0",
            "method":"textDocument/didSave",
            "params":{
                "textDocument":{"uri":"file:///workspace/main.reml"}
            }
        }"#;
    let exit = br#"{"jsonrpc":"2.0","method":"exit","params":{}}"#;

    let mut input = Vec::new();
    write_lsp_frame(&mut input, did_open).expect("didOpen frame should be writable");
    write_lsp_frame(&mut input, did_change).expect("didChange frame should be writable");
    write_lsp_frame(&mut input, did_save).expect("didSave frame should be writable");
    write_lsp_frame(&mut input, exit).expect("exit frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    let mut out_reader = Cursor::new(output);
    let first = read_lsp_frame(&mut out_reader)
        .expect("first notification should be readable")
        .expect("first notification should exist");
    let second = read_lsp_frame(&mut out_reader)
        .expect("second notification should be readable")
        .expect("second notification should exist");
    let third = read_lsp_frame(&mut out_reader)
        .expect("third notification should be readable")
        .expect("third notification should exist");
    let no_more = read_lsp_frame(&mut out_reader).expect("EOF check should succeed");
    let first_value: Value =
        serde_json::from_slice(&first).expect("first notification should be valid json");
    let second_value: Value =
        serde_json::from_slice(&second).expect("second notification should be valid json");
    let third_value: Value =
        serde_json::from_slice(&third).expect("third notification should be valid json");

    assert_eq!(
        first_value.get("method").and_then(Value::as_str),
        Some("textDocument/publishDiagnostics")
    );
    assert_eq!(
        second_value.get("method").and_then(Value::as_str),
        Some("textDocument/publishDiagnostics")
    );
    assert_eq!(
        third_value.get("method").and_then(Value::as_str),
        Some("textDocument/publishDiagnostics")
    );
    assert!(no_more.is_none());
    let doc = state
        .documents()
        .get("file:///workspace/main.reml")
        .expect("document should be tracked");
    assert_eq!(doc.version, 2);
    assert_eq!(doc.text, "let answer = 42;\n");
    assert_eq!(doc.last_saved_version, Some(2));
    assert_eq!(state.session(), LspSessionState::Exited);
}

#[test]
fn stdio_server_recovers_after_invalid_json() {
    let mut input = Vec::new();
    write_lsp_frame(&mut input, b"{invalid json").expect("invalid json frame should be writable");
    write_lsp_frame(
        &mut input,
        br#"{"jsonrpc":"2.0","id":17,"method":"shutdown"}"#,
    )
    .expect("shutdown frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output)
        .expect("invalid JSON must not terminate the server loop");

    let mut output_reader = Cursor::new(output);
    let parse_error = read_lsp_frame(&mut output_reader)
        .expect("parse-error frame read")
        .expect("parse-error frame");
    let shutdown = read_lsp_frame(&mut output_reader)
        .expect("shutdown frame read")
        .expect("shutdown frame");
    let parse_error: Value = serde_json::from_slice(&parse_error).expect("parse-error JSON");
    let shutdown: Value = serde_json::from_slice(&shutdown).expect("shutdown JSON");

    assert_eq!(parse_error.pointer("/error/code"), Some(&json!(-32700)));
    assert_eq!(parse_error.get("id"), Some(&Value::Null));
    assert_eq!(shutdown.get("id"), Some(&json!(17)));
    assert_eq!(state.session(), LspSessionState::ShutdownRequested);
}
