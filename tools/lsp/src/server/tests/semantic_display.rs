//! Regression tests for semantic tokens and other semantic displays.
use super::*;

#[test]
fn semantic_tokens_distinguish_static_and_value_members() {
    let data = build_semantic_token_data(
        "fn use_both(value: Owner) = { Owner::same(value); value.same() }",
    );
    let token_types = data
        .chunks_exact(5)
        .map(|token| token[3])
        .collect::<Vec<_>>();
    assert!(token_types.contains(&5), "missing staticMember token");
    assert!(token_types.contains(&6), "missing valueMember token");
}

#[test]
fn first_class_test_words_are_semantic_keywords_and_declarations() {
    let data = build_semantic_token_data("test works { expect true; require false }");
    let tokens = data.chunks_exact(5).collect::<Vec<_>>();
    assert_eq!(tokens.len(), 6);
    assert_eq!(tokens[0][3], 0); // test keyword
    assert_eq!(tokens[1][3], 1); // works function-like declaration
    assert_eq!(tokens[1][4], 1); // declaration modifier
    assert_eq!(tokens[2][3], 0); // expect keyword
    assert_eq!(tokens[4][3], 0); // require keyword
}

#[test]
fn stdio_server_returns_semantic_tokens() {
    let did_open = br#"{
            "jsonrpc":"2.0",
            "method":"textDocument/didOpen",
            "params":{
                "textDocument":{
                    "uri":"file:///workspace/tokens.reml",
                    "languageId":"reml",
                    "version":1,
                    "text":"fn foo() = 1\nlet value = foo()"
                }
            }
        }"#;
    let semantic_tokens = br#"{
            "jsonrpc":"2.0",
            "id":15,
            "method":"textDocument/semanticTokens/full",
            "params":{
                "textDocument":{"uri":"file:///workspace/tokens.reml"}
            }
        }"#;
    let exit = br#"{"jsonrpc":"2.0","method":"exit","params":{}}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, did_open).expect("didOpen frame should be writable");
    write_lsp_frame(&mut input, semantic_tokens).expect("semanticTokens frame should be writable");
    write_lsp_frame(&mut input, exit).expect("exit frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    let mut out_reader = Cursor::new(output);
    let _publish = read_lsp_frame(&mut out_reader)
        .expect("publishDiagnostics should be readable")
        .expect("publishDiagnostics should exist");
    let response = read_lsp_frame(&mut out_reader)
        .expect("semanticTokens response should be readable")
        .expect("semanticTokens response should exist");
    let payload: Value =
        serde_json::from_slice(&response).expect("semanticTokens response must be json");
    assert_eq!(payload.get("id"), Some(&json!(15)));
    let data = payload
        .get("result")
        .and_then(|result| result.get("data"))
        .and_then(Value::as_array)
        .expect("semanticTokens result data must be array");
    assert!(
        data.len() >= 10,
        "semanticTokens must contain at least two encoded tokens"
    );
    assert_eq!(state.session(), LspSessionState::Exited);
}

#[test]
fn opt_in_incremental_cst_tracks_document_edits_and_consumer_cache_generations() {
    let uri = "file:///workspace/incremental.reml";
    let messages = [
        json!({
            "jsonrpc":"2.0", "id":1, "method":"initialize",
            "params":{"initializationOptions":{"reml":{"incrementalCst":true}}}
        }),
        json!({
            "jsonrpc":"2.0", "method":"textDocument/didOpen",
            "params":{"textDocument":{
                "uri":uri, "languageId":"reml", "version":1,
                "text":"fn label() = \"a😀b\"\nfn omega() = 3\n"
            }}
        }),
        json!({
            "jsonrpc":"2.0", "id":2, "method":"textDocument/semanticTokens/full",
            "params":{"textDocument":{"uri":uri}}
        }),
        json!({
            "jsonrpc":"2.0", "method":"textDocument/didChange",
            "params":{
                "textDocument":{"uri":uri,"version":2},
                "contentChanges":[{
                    "range":{
                        "start":{"line":0,"character":15},
                        "end":{"line":0,"character":17}
                    },
                    "rangeLength":2,
                    "text":"日本"
                }]
            }
        }),
        json!({
            "jsonrpc":"2.0", "id":3, "method":"textDocument/semanticTokens/full",
            "params":{"textDocument":{"uri":uri}}
        }),
        json!({"jsonrpc":"2.0","method":"exit","params":{}}),
    ];
    let mut input = Vec::new();
    for message in messages {
        write_lsp_frame(&mut input, message.to_string().as_bytes()).unwrap();
    }
    let mut output = Vec::new();
    let state = run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();

    let document = state.documents().get(uri).unwrap();
    assert_eq!(document.text, "fn label() = \"a日本b\"\nfn omega() = 3\n");
    let report = state.incremental.last_report(uri).unwrap();
    assert_eq!(report.route, IncrementalLspRoute::IncrementalLine);
    assert_eq!(report.generation, 2);
    assert!(report.debug_oracle_checked);
    assert!(state.incremental.semantic_tokens(uri).is_some());

    let mut reader = Cursor::new(output);
    let mut token_responses = 0;
    while let Some(frame) = read_lsp_frame(&mut reader).unwrap() {
        let value: Value = serde_json::from_slice(&frame).unwrap();
        if matches!(value.get("id"), Some(Value::Number(id)) if id.as_i64() == Some(2) || id.as_i64() == Some(3))
        {
            assert!(value
                .pointer("/result/data")
                .and_then(Value::as_array)
                .is_some());
            token_responses += 1;
        }
    }
    assert_eq!(token_responses, 2);
}

#[test]
fn stdio_server_returns_inlay_hints() {
    let did_open = br#"{
            "jsonrpc":"2.0",
            "method":"textDocument/didOpen",
            "params":{
                "textDocument":{
                    "uri":"file:///workspace/inlay.reml",
                    "languageId":"reml",
                    "version":1,
                    "text":"let value = 1\nlet typed: I32 = 2"
                }
            }
        }"#;
    let inlay_hint = br#"{
            "jsonrpc":"2.0",
            "id":16,
            "method":"textDocument/inlayHint",
            "params":{
                "textDocument":{"uri":"file:///workspace/inlay.reml"},
                "range":{
                    "start":{"line":0,"character":0},
                    "end":{"line":1,"character":18}
                }
            }
        }"#;
    let exit = br#"{"jsonrpc":"2.0","method":"exit","params":{}}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, did_open).expect("didOpen frame should be writable");
    write_lsp_frame(&mut input, inlay_hint).expect("inlayHint frame should be writable");
    write_lsp_frame(&mut input, exit).expect("exit frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    let mut out_reader = Cursor::new(output);
    let _publish = read_lsp_frame(&mut out_reader)
        .expect("publishDiagnostics should be readable")
        .expect("publishDiagnostics should exist");
    let response = read_lsp_frame(&mut out_reader)
        .expect("inlayHint response should be readable")
        .expect("inlayHint response should exist");
    let payload: Value =
        serde_json::from_slice(&response).expect("inlayHint response must be json");
    assert_eq!(payload.get("id"), Some(&json!(16)));
    let hints = payload
        .get("result")
        .and_then(Value::as_array)
        .expect("inlayHint result must be array");
    assert_eq!(hints.len(), 1);
    assert_eq!(hints[0].get("label"), Some(&json!(": inferred")));
    assert_eq!(state.session(), LspSessionState::Exited);
}
