//! Compares semantic tokens and inlay hints with the original implementations using the production incremental store and public version updates.
use super::positions::byte_offset_to_lsp_position;
use super::source_keywords;
use super::symbol_lookup;
use super::symbol_lookup::{byte_column_to_utf16_column, scan_identifier_words};
use super::*;
use reml_syntax::parser::ParserDriver;
#[path = "../../src/server/semantic_display.rs"]
mod current;
#[path = "original.rs"]
mod original;
mod collection_hints {
    use reml_syntax::parser::ast::Module;
    use std::collections::BTreeMap;

    pub(super) fn inferred_types(_: &Module, _: &str) -> BTreeMap<(u32, u32), String> {
        BTreeMap::new()
    }
}
fn document_uri_from_params(params: Option<&Value>) -> Option<&str> {
    params?
        .get("textDocument")
        .and_then(|text_document| text_document.get("uri"))
        .and_then(Value::as_str)
}
fn texts() -> [&'static str; 9] {
    [
        "",
        "😀 let named = 2",
        "let x = 1",
        "fn hello(a: Int64) = a",
        "// 日本😀\r\nlet value = 1\r\nconst typed: Int64 = 2",
        "module App.Main\nuse std.collections.list\nfn main() = std.math.i64.abs(1)",
        "fn broken(",
        "let x\nlet y = 1\nvar z = 2",
        "// fn comment \"let text = 1\" \n type Box = Int64\ntrait Show {}",
    ]
}
#[test]
fn lexical_path_order_delta_utf16_and_inlay_match_original() {
    for source in texts() {
        // Initialize only the shared ParserDriver for each source before measuring.
        for _ in 0..2 {
            ParserDriver::parse(source);
        }
        for _ in 0..5 {
            let (a, x) = measured(|| original::build_semantic_token_data(source));
            let (b, y) = measured(|| current::build_semantic_token_data(source));
            assert_eq!(a, b);
            assert_eq!(x, y);
            assert_eq!(b.len() % 5, 0);
        }
    }
    assert_eq!(
        current::build_semantic_token_data("😀 let named = 2"),
        vec![0, 3, 3, 0, 0, 0, 4, 5, 2, 1]
    );
    let tokens = current::build_semantic_token_data("let x = 1");
    assert_eq!(tokens, vec![0, 0, 3, 0, 0, 0, 4, 1, 2, 1]);
    let state = super::state("// 日本😀\nlet value = 1", false);
    let p = params();
    let hints = serde_json::to_value(current::build_inlay_hint_response(
        JsonRpcId::Number(1),
        p,
        &state.documents,
    ))
    .unwrap();
    assert_eq!(
        hints["result"][0]["position"],
        json!({"line":1,"character":9})
    );
    assert_eq!(hints["result"][0]["label"], ": inferred");
}
#[test]
fn handlers_preserve_readonly_documents_and_incremental_cache_sequence() {
    let uri = "file:///workspace/formatting.reml";
    for source in texts() {
        // Initialize only the shared ParserDriver for each source before measuring.
        for _ in 0..2 {
            ParserDriver::parse(source);
        }
        for enabled in [false, true] {
            for cached in [None, Some(vec![]), Some(vec![42, 7])] {
                let mut a = super::state(source, enabled);
                let mut b = super::state(source, enabled);
                if let Some(cache) = cached {
                    a.incremental.store_semantic_tokens(uri, cache.clone());
                    b.incremental.store_semantic_tokens(uri, cache);
                }
                let documents = a.documents.clone();
                for p in [
                    None,
                    Some(Value::Null),
                    Some(json!({})),
                    Some(json!({"textDocument":{"uri":3}})),
                    Some(json!({"textDocument":{"uri":"file:///missing"}})),
                    params(),
                ] {
                    for _ in 0..5 {
                        let (x, alloc_a) = measured(|| {
                            original::build_semantic_tokens_response(
                                JsonRpcId::Number(1),
                                p.clone(),
                                &mut a,
                            )
                        });
                        let (y, alloc_b) = measured(|| {
                            current::build_semantic_tokens_response(
                                JsonRpcId::Number(1),
                                p.clone(),
                                &b.documents,
                                &mut b.incremental,
                            )
                        });
                        assert_eq!(x, y);
                        assert_eq!(alloc_a, alloc_b);
                        assert_eq!(
                            a.incremental.semantic_tokens(uri),
                            b.incremental.semantic_tokens(uri)
                        );
                        assert_eq!(
                            a.incremental.last_report(uri),
                            b.incremental.last_report(uri)
                        );
                        let (x, alloc_a) = measured(|| {
                            original::build_inlay_hint_response(JsonRpcId::Number(2), p.clone(), &a)
                        });
                        let (y, alloc_b) = measured(|| {
                            current::build_inlay_hint_response(
                                JsonRpcId::Number(2),
                                p.clone(),
                                &b.documents,
                            )
                        });
                        assert_eq!(x, y);
                        assert_eq!(alloc_a, alloc_b);
                    }
                }
                assert_eq!(a.documents, documents);
                assert_eq!(b.documents, documents);
            }
        }
    }
}
#[test]
fn public_incremental_utf16_version_update_and_hint_match_original() {
    let uri = "file:///workspace/formatting.reml";
    let before = "// 日本😀\nlet x = 1";
    let after = "// 日本😀\nlet y = 2";
    for enabled in [false, true] {
        let messages = [
            json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"initializationOptions":{"reml":{"incrementalCst":enabled}}}}),
            json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"reml","version":-10,"text":before}}}),
            json!({"jsonrpc":"2.0","id":1,"method":"textDocument/semanticTokens/full","params":{"textDocument":{"uri":uri}}}),
            json!({"jsonrpc":"2.0","id":2,"method":"textDocument/semanticTokens/full","params":{"textDocument":{"uri":uri}}}),
            json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":-9},"contentChanges":[{"range":{"start":{"line":1,"character":4},"end":{"line":1,"character":9}},"text":"y = 2"}]}}),
            json!({"jsonrpc":"2.0","id":3,"method":"textDocument/semanticTokens/full","params":{"textDocument":{"uri":uri}}}),
            json!({"jsonrpc":"2.0","id":4,"method":"textDocument/inlayHint","params":{"textDocument":{"uri":uri}}}),
            json!({"jsonrpc":"2.0","method":"exit"}),
        ];
        let mut input = vec![];
        for m in &messages {
            write_lsp_frame(&mut input, &serde_json::to_vec(m).unwrap()).unwrap();
        }
        let mut output = vec![];
        let state = run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
        assert_eq!(state.documents().get(uri).unwrap().text, after);
        assert_eq!(state.documents().get(uri).unwrap().version, -9);
        let mut reader = Cursor::new(output);
        let mut n = 0;
        while let Some(bytes) = read_lsp_frame(&mut reader).unwrap() {
            let v: Value = serde_json::from_slice(&bytes).unwrap();
            if let Some(id) = v["id"].as_u64() {
                if (1..=3).contains(&id) {
                    assert_eq!(
                        v["result"]["data"],
                        json!(original::build_semantic_token_data(if id < 3 {
                            before
                        } else {
                            after
                        }))
                    );
                    n += 1;
                } else if id == 4 {
                    assert_eq!(v["result"], json!(original::build_inlay_hints(after)));
                    n += 1;
                }
            }
        }
        assert_eq!(n, 4);
    }
}

// Uses the ParserDriver as a control for allocation variability alongside the regular handler test.
#[test]
fn allocation_investigation_parser_controls() {
    if let Ok(mode) = std::env::var("CMR_SEMANTIC_ALLOCATION_MODE") {
        for (i, input) in texts().iter().enumerate() {
            for round in 0..5 {
                let mut values = Vec::new();
                for _ in 0..2 {
                    let counts = match mode.as_str() {
                        "old" => measured(|| original::build_semantic_token_data(input)).1,
                        "new" => measured(|| current::build_semantic_token_data(input)).1,
                        "parser" => measured(|| ParserDriver::parse(input)).1,
                        _ => panic!("未知の対照mode"),
                    };
                    values.push(counts);
                }
                println!("cold mode={mode} source={i} round={round} counts={values:?}");
            }
        }
        return;
    }
    for (i, text) in texts().iter().enumerate() {
        for _ in 0..2 {
            original::build_semantic_token_data(text);
            current::build_semantic_token_data(text);
            ParserDriver::parse(text);
        }
        for round in 0..5 {
            let (_, aa) = measured(|| original::build_semantic_token_data(text));
            let (_, ab) = measured(|| original::build_semantic_token_data(text));
            let (_, ba) = measured(|| current::build_semantic_token_data(text));
            let (_, bb) = measured(|| current::build_semantic_token_data(text));
            let (_, pa) = measured(|| ParserDriver::parse(text));
            let (_, pb) = measured(|| ParserDriver::parse(text));
            println!(
                "source={i} round={round} old={aa:?}/{ab:?} new={ba:?}/{bb:?} parser={pa:?}/{pb:?}"
            );
        }
    }
}
