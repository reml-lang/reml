//! Compares identifier positions, exclusions, ordering, allocations, and public cross-document reference responses.
use super::*;
#[path = "original.rs"]
mod original;
macro_rules! compare {
    ($owner:ident::$name:ident($($arg:expr),*)) => {{
        let (before,a)=measured(||original::$name($($arg),*));let (after,b)=measured(||$owner::$name($($arg),*));assert_eq!(after,before,stringify!($name));assert_eq!(a,b,stringify!($name));assert_eq!(serde_json::to_vec(&after).unwrap(),serde_json::to_vec(&before).unwrap());
    }};
}
#[test]
fn line_scanning_ranges_exclusion_order_bytes_and_allocations_match_original() {
    let mut cases = 0;
    let uris = ["file:///a.reml", "file:///日本 😀.reml", ""];
    let sources = [
        "",
        "name name_suffix _name name",
        "。😀 name\r\nname\n",
        "name::name.name",
        "// name\n\"name\"\n",
        "(name)",
        "\n\nname\n",
        "_1 23 name",
    ];
    for source in sources {
        compare!(symbol_lookup::scan_identifier_words(source));
        cases += 1;
        for offset in (0..=source.len() + 1)
            .chain([usize::MAX])
            .filter(|offset| source.is_char_boundary((*offset).min(source.len())))
        {
            compare!(symbol_lookup::byte_column_to_utf16_column(source, offset));
            cases += 1;
        }
        for uri in uris {
            for symbol in ["name", "name_suffix", "_name", "", "unknown", "23", "日"] {
                let mut reference = vec![];
                original::collect_identifier_locations_in_document(
                    uri,
                    source,
                    symbol,
                    None,
                    &mut reference,
                );
                let mut excluded = vec![
                    None,
                    Some((uri.to_string(), json!(null))),
                    Some((
                        "other".into(),
                        json!({"start":{"line":0,"character":0},"end":{"line":0,"character":4}}),
                    )),
                ];
                if let Some(first) = reference.first() {
                    excluded.push(Some((uri.to_string(), first["range"].clone())));
                }
                for excluded in excluded {
                    let collect = |old| {
                        let mut values = vec![json!({"prior":true})];
                        if old {
                            original::collect_identifier_locations_in_document(
                                uri,
                                source,
                                symbol,
                                excluded.as_ref(),
                                &mut values,
                            );
                        } else {
                            references::collect_identifier_locations_in_document(
                                uri,
                                source,
                                symbol,
                                excluded.as_ref(),
                                &mut values,
                            );
                        }
                        values
                    };
                    let (before, a) = measured(|| collect(true));
                    let (after, b) = measured(|| collect(false));
                    assert_eq!(after, before);
                    assert_eq!(a, b);
                    assert_eq!(
                        serde_json::to_vec(&after).unwrap(),
                        serde_json::to_vec(&before).unwrap()
                    );
                    assert_eq!(after[0], json!({"prior":true}));
                    cases += 1;
                }
            }
        }
    }
    // Preserve the panic when this private entry point receives an offset inside a UTF-8 code point.
    for (source, offset) in [("日本", 1), ("😀", 1)] {
        let before =
            std::panic::catch_unwind(|| original::byte_column_to_utf16_column(source, offset));
        let after =
            std::panic::catch_unwind(|| symbol_lookup::byte_column_to_utf16_column(source, offset));
        assert!(before.is_err() && after.is_err());
        cases += 1;
    }
    let locations = [
        Value::Null,
        json!({}),
        json!({"uri":7}),
        json!({"uri":"a"}),
        json!({"uri":"a","range":{"start":{"line":2,"character":3}}}),
        json!({"uri":"a","range":{"start":{"line":-1,"character":"bad"}}}),
    ];
    for location in &locations {
        compare!(references::location_sort_key(location));
        cases += 1;
        for excluded in [None, Some(("a".into(), location.clone()))] {
            compare!(references::is_excluded_location(
                "a",
                location,
                excluded.as_ref()
            ));
            cases += 1;
        }
    }
    println!("行/範囲/除外/順/Unicode {cases} 構成");
}
#[test]
fn document_collection_include_declaration_and_allocations_match_original() {
    let mut state = state("fn name() = 1\nfn f() = name()\n// 😀 name\n");
    for (uri, source) in [
        ("file:///z.reml", "name name name_suffix\n"),
        ("file:///a.reml", "日本😀 name\r\nname\n"),
        ("file:///empty.reml", ""),
    ] {
        state.documents.apply_did_open(DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri.into(),
                language_id: "reml".into(),
                version: -10,
                text: source.into(),
            },
        });
    }
    let mut cases = 0;
    for value in [
        Value::Null,
        json!({}),
        json!({"context":null}),
        json!({"context":{"includeDeclaration":true}}),
        json!({"context":{"includeDeclaration":false}}),
        json!({"context":{"includeDeclaration":0}}),
        json!({"context":{"includeDeclaration":"false"}}),
    ] {
        compare!(references::references_include_declaration(&value));
        cases += 1;
    }
    for symbol in ["name", "f", "name_suffix", "unknown", ""] {
        for excluded in [
            None,
            definition::find_definition_location(
                &state.documents,
                "file:///workspace/hover.reml",
                symbol,
            ),
            Some(("other".into(), json!(null))),
        ] {
            let (before, a) = measured(|| {
                original::build_identifier_reference_locations(&state, symbol, excluded.as_ref())
            });
            let (after, b) = measured(|| {
                references::build_identifier_reference_locations(
                    &state.documents,
                    symbol,
                    excluded.as_ref(),
                )
            });
            assert_eq!(after, before);
            assert_eq!(a, b);
            assert_eq!(
                serde_json::to_vec(&after).unwrap(),
                serde_json::to_vec(&before).unwrap()
            );
            assert!(after
                .windows(2)
                .all(|v| references::location_sort_key(&v[0])
                    <= references::location_sort_key(&v[1])));
            cases += 1;
        }
    }
    println!("文書横断/宣言除外 {cases} 構成");
}
fn response(state: &LspServerState, p: Option<Value>, old: bool) -> Value {
    let r = if old {
        original::build_references_response(JsonRpcId::Number(92), p, state)
    } else {
        references::build_references_response(JsonRpcId::Number(92), p, &state.documents)
    };
    serde_json::to_value(r).unwrap()
}
#[test]
fn references_response_and_public_include_declaration_routes_match_original() {
    let uri = "file:///workspace/hover.reml";
    let source = "fn name() = 1\nfn f() = name()\n// 😀 name\n";
    let other = [
        ("file:///z.reml", "name name_suffix\n"),
        ("file:///a.reml", "日本😀 name\r\nname\n"),
    ];
    let mut state = state(source);
    for (uri, text) in other {
        state.documents.apply_did_open(DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri.into(),
                language_id: "reml".into(),
                version: -10,
                text: text.into(),
            },
        });
    }
    let mut inputs = vec![
        None,
        Some(Value::Null),
        Some(json!({})),
        Some(json!(false)),
        Some(json!({"textDocument":{"uri":"missing"},"position":{"line":0,"character":0}})),
        params(0, u32::MAX),
        params(u32::MAX, 0),
    ];
    for include in [
        Value::Null,
        json!(false),
        json!(true),
        json!(0),
        json!("false"),
    ] {
        let mut p = params(0, 4).unwrap();
        p["context"] = json!({"includeDeclaration":include});
        inputs.push(Some(p));
    }
    let included = response(&state, params(0, 4), false);
    let mut p = params(0, 4).unwrap();
    p["context"] = json!({"includeDeclaration":false});
    let excluded = response(&state, Some(p), false);
    let all = included["result"].as_array().unwrap();
    let without = excluded["result"].as_array().unwrap();
    assert_eq!(all.len(), without.len() + 1);
    assert!(all.len() >= 6);
    let mut input = vec![];
    for (u, text) in std::iter::once((uri, source)).chain(other) {
        write_lsp_frame(&mut input,&serde_json::to_vec(&json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":u,"languageId":"reml","version":-10,"text":text}}})).unwrap()).unwrap();
    }
    let mut expected = vec![];
    let mut cases = 0;
    for p in inputs {
        let before = response(&state, p.clone(), true);
        let after = response(&state, p.clone(), false);
        assert_eq!(after, before);
        assert_eq!(
            serde_json::to_vec(&after).unwrap(),
            serde_json::to_vec(&before).unwrap()
        );
        cases += 1;
        if let Some(p) = p {
            let mut e = before;
            e["id"] = json!(expected.len() + 100);
            expected.push(e);
            write_lsp_frame(&mut input,&serde_json::to_vec(&json!({"jsonrpc":"2.0","id":expected.len()-1+100,"method":"textDocument/references","params":p})).unwrap()).unwrap();
        }
    }
    write_lsp_frame(
        &mut input,
        &serde_json::to_vec(&json!({"jsonrpc":"2.0","method":"exit"})).unwrap(),
    )
    .unwrap();
    let mut output = vec![];
    let public = run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
    for (u, text) in std::iter::once((uri, source)).chain(other) {
        let d = public.documents().get(u).unwrap();
        assert_eq!(d.text, text);
        assert_eq!(d.version, -10);
    }
    let mut reader = Cursor::new(output);
    let mut actual = vec![];
    while let Some(bytes) = read_lsp_frame(&mut reader).unwrap() {
        let v: Value = serde_json::from_slice(&bytes).unwrap();
        if v["id"].as_u64().is_some_and(|id| id >= 100) {
            actual.push(v);
        }
    }
    assert_eq!(actual, expected);
    assert_eq!(
        serde_json::to_vec(&actual).unwrap(),
        serde_json::to_vec(&expected).unwrap()
    );
    cases += 1;
    println!("references応答/public {cases} 構成");
}
