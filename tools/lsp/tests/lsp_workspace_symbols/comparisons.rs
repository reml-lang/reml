//! Compares workspace search recursion, ordering, limits, UTF-16 positions, and read-only document access.
use super::document_symbols_current as document_symbols;
use super::lsp_symbol_kind;
use super::*;
use document_symbols::build_document_symbols;
use reml_lsp::protocol::JsonRpcResponse;
use reml_syntax::parser::{ParserOptions, RunConfig};
#[path = "../../src/server/workspace_symbols.rs"]
mod current;
#[path = "original.rs"]
mod original;
fn corpus() -> [&'static str; 4] {
    [
        "module Sample.Core { fn alpha() = 1\n module Child { fn beta() = 2 } }\n",
        "// 日本😀\r\nfn unicode() = 1\r\nfn ALPHA() = 2\r\n",
        "fn broken(",
        "fn empty() = 1\n",
    ]
}
fn opened() -> LspServerState {
    let mut state = super::state(corpus()[0]);
    for (i, source) in corpus().iter().enumerate() {
        state.documents.apply_did_open(DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: format!("file:///workspace/{i}.reml"),
                language_id: "reml".into(),
                version: i as i64,
                text: (*source).into(),
            },
        });
    }
    state
}
#[test]
fn recursive_json_refusals_query_order_and_allocations_match_original() {
    let range = json!({"start":{"line":2,"character":3},"end":{"line":2,"character":7}});
    let mut deep = json!({"name":"leaf","kind":12,"selectionRange":range});
    for i in 0..32 {
        deep = json!({"name":format!("Layer{i}"),"range":range,"children":[deep]});
    }
    let values = vec![
        Value::Null,
        json!({"name":3}),
        json!({"name":"missing"}),
        json!({"name":"fallback","range":range}),
        json!({"name":"withBoth","range":null,"selectionRange":range}),
        json!({"name":"ALPHA","kind":null,"range":range}),
        json!({"name":"日本😀","range":range}),
        deep,
    ];
    for query in [
        "",
        " ",
        "alpha",
        "aa",
        "LYR",
        "日本",
        "😀",
        "absent",
        " missing ",
    ] {
        for container in ["", "Root"] {
            for _ in 0..5 {
                let (a, x) = measured(|| {
                    let mut out = Vec::new();
                    original::collect_workspace_symbols_from_document_symbols(
                        "file:///x",
                        container,
                        &values,
                        query,
                        &mut out,
                    );
                    out
                });
                let (b, y) = measured(|| {
                    let mut out = Vec::new();
                    current::collect_workspace_symbols_from_document_symbols(
                        "file:///x",
                        container,
                        &values,
                        query,
                        &mut out,
                    );
                    out
                });
                assert_eq!(a, b);
                assert_eq!(x, y);
                assert_eq!(
                    serde_json::to_vec(&a).unwrap(),
                    serde_json::to_vec(&b).unwrap()
                );
            }
        }
    }
    let mut positive = Vec::new();
    current::collect_workspace_symbols_from_document_symbols(
        "file:///x",
        "",
        &values,
        "alpha",
        &mut positive,
    );
    assert_eq!(positive.len(), 1);
    assert_eq!(positive[0]["name"], "ALPHA");
    assert_eq!(positive[0]["kind"], 13);
}
#[test]
fn documents_input_shapes_sort_limit_and_readonly_match_original() {
    for source in corpus() {
        for _ in 0..2 {
            ParserDriver::parse(source);
        }
    }
    let mut state = opened();
    let large = (0..230)
        .map(|i| format!("fn item{i}() = {i}\n"))
        .collect::<String>();
    for _ in 0..2 {
        ParserDriver::parse(&large);
    }
    state.documents.apply_did_open(DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: "file:///workspace/large.reml".into(),
            language_id: "reml".into(),
            version: 9,
            text: large,
        },
    });
    let before = state.documents.clone();
    for query in ["", "alpha", "ap", "UNICODE", "absent"] {
        for _ in 0..5 {
            let (a, x) = measured(|| original::build_workspace_symbols(&state, query));
            let (b, y) = measured(|| current::build_workspace_symbols(&state.documents, query));
            assert_eq!(a, b);
            assert_eq!(x, y);
            assert_eq!(
                serde_json::to_vec(&a).unwrap(),
                serde_json::to_vec(&b).unwrap()
            );
        }
    }
    assert_eq!(
        current::build_workspace_symbols(&state.documents, "").len(),
        200
    );
    assert!(!current::build_workspace_symbols(&state.documents, "alpha").is_empty());
    for params in [
        None,
        Some(Value::Null),
        Some(json!({})),
        Some(json!({"query":3})),
        Some(json!({"query":"alpha"})),
        Some(json!({"query":"absent"})),
    ] {
        for _ in 0..5 {
            let (a, x) = measured(|| {
                original::build_workspace_symbol_response(
                    JsonRpcId::Number(1),
                    params.clone(),
                    &state,
                )
            });
            let (b, y) = measured(|| {
                current::build_workspace_symbol_response(
                    JsonRpcId::Number(1),
                    params.clone(),
                    &state.documents,
                )
            });
            assert_eq!(a, b);
            assert_eq!(x, y);
        }
    }
    assert_eq!(state.documents, before);
}
#[test]
fn public_workspace_symbols_query_and_utf16_match_original() {
    let mut messages = Vec::new();
    let mut expected = super::state(corpus()[0]);
    for (i, source) in corpus().iter().enumerate() {
        let uri = format!("file:///workspace/{i}.reml");
        messages.push(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"reml","version":i,"text":source}}}));
        expected
            .documents
            .apply_did_open(DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri,
                    language_id: "reml".into(),
                    version: i as i64,
                    text: (*source).into(),
                },
            });
    }
    // Use the same initial hover document on both sides of the comparison.
    messages.insert(0,json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///workspace/hover.reml","languageId":"reml","version":7,"text":corpus()[0]}}}));
    for (i, query) in ["", "alpha", "unicode", "absent"].iter().enumerate() {
        messages.push(
            json!({"jsonrpc":"2.0","id":i+1,"method":"workspace/symbol","params":{"query":query}}),
        );
    }
    messages.push(json!({"jsonrpc":"2.0","method":"exit"}));
    let mut input = Vec::new();
    for m in &messages {
        write_lsp_frame(&mut input, &serde_json::to_vec(m).unwrap()).unwrap();
    }
    let mut output = Vec::new();
    let state = run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
    assert_eq!(state.documents(), &expected.documents);
    let mut reader = Cursor::new(output);
    let mut count = 0;
    while let Some(bytes) = read_lsp_frame(&mut reader).unwrap() {
        let value: Value = serde_json::from_slice(&bytes).unwrap();
        if let Some(id) = value["id"].as_i64() {
            let query = ["", "alpha", "unicode", "absent"][(id - 1) as usize];
            let want = serde_json::to_value(original::build_workspace_symbol_response(
                JsonRpcId::Number(id),
                Some(json!({"query":query})),
                &expected,
            ))
            .unwrap();
            assert_eq!(value, want);
            count += 1;
        }
    }
    assert_eq!(count, 4);
}
