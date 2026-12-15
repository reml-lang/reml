//! Compares requests, notifications, and document state through public standard I/O with the recorded baseline.
use reml_lsp::frame::{read_lsp_frame, write_lsp_frame};
use reml_lsp::server::run_stdio_server;
use serde_json::{json, Value};
use std::io::Cursor;

fn run(messages: Vec<Value>) -> Value {
    let mut input = Vec::new();
    for message in messages {
        write_lsp_frame(&mut input, &serde_json::to_vec(&message).unwrap()).unwrap();
    }
    let mut output = Vec::new();
    let state = run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
    let mut reader = Cursor::new(output);
    let mut outbound = Vec::new();
    while let Some(bytes) = read_lsp_frame(&mut reader).unwrap() {
        let mut value: Value = serde_json::from_slice(&bytes).unwrap();
        normalize_clock(&mut value);
        outbound.push(value);
    }
    let documents: Vec<_> = state
        .documents()
        .iter()
        .map(|(uri, doc)| {
            json!({
                "uri": uri, "languageId": doc.language_id, "version": doc.version,
                "text": doc.text, "lastSavedVersion": doc.last_saved_version
            })
        })
        .collect();
    json!({"outbound":outbound,"session":format!("{:?}",state.session()),"documents":documents})
}

// Exclude wall-clock diagnostic timestamps from the comparison. Compare the other strings, positions, and diagnostic order.
fn normalize_clock(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                if key == "timestamp" {
                    *child = json!("wall-clock");
                } else {
                    normalize_clock(child);
                }
            }
        }
        Value::Array(values) => {
            for child in values {
                normalize_clock(child);
            }
        }
        _ => {}
    }
}
fn notification(method: &str, params: Value) -> Value {
    json!({"jsonrpc":"2.0","method":method,"params":params})
}
fn open(uri: &str) -> Value {
    notification(
        "textDocument/didOpen",
        json!({"textDocument":{
            "uri":uri,"languageId":"reml","version":1,
            "text":"fn label() = \"a😀日本b\"\nfn omega() = 3\n"
        }}),
    )
}

#[test]
fn all_routes_refusals_utf16_versions_and_document_states_match_baseline() {
    let uri = "file:///workspace/dispatch.reml";
    let methods = [
        "initialize",
        "shutdown",
        "textDocument/hover",
        "textDocument/completion",
        "textDocument/definition",
        "textDocument/implementation",
        "textDocument/references",
        "textDocument/rename",
        "textDocument/formatting",
        "textDocument/rangeFormatting",
        "textDocument/codeAction",
        "textDocument/signatureHelp",
        "workspace/executeCommand",
        "reml/commandDryRun",
        "reml/parseAnalyze",
        "reml/proofStatus",
        "textDocument/documentSymbol",
        "textDocument/codeLens",
        "textDocument/semanticTokens/full",
        "textDocument/inlayHint",
        "workspace/symbol",
        "unknown/request",
    ];
    let mut results = Vec::new();
    for method in methods {
        for params in [
            None,
            Some(Value::Null),
            Some(json!({})),
            Some(json!({
                "textDocument":{"uri":uri},"position":{"line":0,"character":3},
                "range":{"start":{"line":0,"character":0},"end":{"line":1,"character":0}},
                "context":{"diagnostics":[],"includeDeclaration":true},"newName":"renamed",
                "options":{"tabSize":2,"insertSpaces":true},"query":"label",
                "command":"unknown.command","arguments":[]
            })),
        ] {
            let mut request = json!({"jsonrpc":"2.0","id":"route","method":method});
            if let Some(params) = params {
                request["params"] = params;
            }
            let result = run(vec![open(uri), request]);
            assert_eq!(result["outbound"].as_array().unwrap().len(), 2, "{method}");
            assert_eq!(result["outbound"][1]["id"], "route");
            results.push(result);
        }
    }
    for incremental in [false, true] {
        let initialize = json!({"jsonrpc":"2.0","id":1,"method":"initialize",
            "params":{"initializationOptions":{"reml":{"incrementalCst":incremental}}}});
        let change = |version, range: Value, text: &str| {
            notification(
                "textDocument/didChange",
                json!({
            "textDocument":{"uri":uri,"version":version},"contentChanges":[{"range":range,"text":text}]}),
            )
        };
        let cases = vec![
            vec![initialize.clone(), notification("initialized", json!({}))],
            vec![
                initialize.clone(),
                open(uri),
                change(
                    2,
                    json!({"start":{"line":0,"character":15},"end":{"line":0,"character":17}}),
                    "Z",
                ),
            ],
            vec![
                initialize.clone(),
                open(uri),
                change(
                    2,
                    json!({"start":{"line":0,"character":16},"end":{"line":0,"character":17}}),
                    "Z",
                ),
            ],
            vec![
                initialize.clone(),
                open(uri),
                change(
                    0,
                    json!({"start":{"line":99,"character":0},"end":{"line":99,"character":1}}),
                    "Z",
                ),
            ],
            vec![
                initialize.clone(),
                notification(
                    "textDocument/didChange",
                    json!({"textDocument":{"uri":uri,"version":3},"contentChanges":[{"text":"fn fresh() = 4\n"}]}),
                ),
            ],
            vec![
                initialize.clone(),
                notification(
                    "textDocument/didSave",
                    json!({"textDocument":{"uri":uri},"text":"fn fresh() = 4\n"}),
                ),
            ],
            vec![
                initialize.clone(),
                open(uri),
                notification("textDocument/didSave", json!({"textDocument":{"uri":uri}})),
            ],
            vec![
                initialize.clone(),
                open(uri),
                notification(
                    "textDocument/didSave",
                    json!({"textDocument":{"uri":uri},"text":"fn saved() = 5\n"}),
                ),
            ],
            vec![
                initialize.clone(),
                open(uri),
                json!({"jsonrpc":"2.0","id":2,"method":"shutdown"}),
                notification("exit", json!({})),
                notification(
                    "textDocument/didSave",
                    json!({"textDocument":{"uri":uri},"text":"ignored"}),
                ),
            ],
        ];
        for messages in cases {
            results.push(run(messages));
        }
        for method in [
            "textDocument/didOpen",
            "textDocument/didChange",
            "textDocument/didSave",
        ] {
            for params in [None, Some(Value::Null), Some(json!({})), Some(json!([]))] {
                let mut message = json!({"jsonrpc":"2.0","method":method});
                if let Some(params) = params {
                    message["params"] = params;
                }
                let result = run(vec![initialize.clone(), open(uri), message]);
                assert_eq!(result["outbound"].as_array().unwrap().len(), 2);
                assert_eq!(result["documents"][0]["version"], 1);
                results.push(result);
            }
        }
    }
    for message in [
        notification("unknown/notification", json!({})),
        json!({"jsonrpc":"2.0","id":9,"result":null}),
        json!({"jsonrpc":"2.0","id":10,"error":{"code":-32601,"message":"Method not found"}}),
    ] {
        let result = run(vec![message]);
        assert!(result["outbound"].as_array().unwrap().is_empty());
        results.push(result);
    }
    assert_eq!(results.len(), 133);
    let result = Value::Array(results);
    if let Some(path) = std::env::var_os("CMR_LSP_BASELINE_OUTPUT") {
        std::fs::write(path, serde_json::to_vec_pretty(&result).unwrap()).unwrap();
    } else {
        let baseline: Value =
            serde_json::from_str(include_str!("lsp_dispatch_documents/baseline.json")).unwrap();
        assert_eq!(result, baseline);
        assert_eq!(
            serde_json::to_vec(&result).unwrap(),
            serde_json::to_vec(&baseline).unwrap()
        );
    }
}
