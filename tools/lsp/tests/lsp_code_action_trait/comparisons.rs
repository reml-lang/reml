//! Compares candidates, lexical boundaries, and successful public requests with the three reference helpers.
use super::*;
use reml_lsp::session::{Position, Range};
use reml_syntax::parser::ast::{DeclKind, ImplDecl};
use std::collections::BTreeMap;
#[path = "current.rs"]
mod current;
#[path = "original.rs"]
mod original;
fn r(a: (u32, u32), b: (u32, u32)) -> Range {
    Range {
        start: Position {
            line: a.0,
            character: a.1,
        },
        end: Position {
            line: b.0,
            character: b.1,
        },
    }
}
#[test]
fn prepared_trait_actions_variants_ranges_bytes_and_allocations_match_original() {
    let sources=[
        "trait Show<T> { fn show(value: T) -> i64; }\nimpl Show<i64> for i64 {\n}\n",
        "trait Limits<T> { const MAX: i64; }\nimpl Limits<i64> for i64 {\n}\n",
        "trait Items<T> { type Item; }\nimpl Items<i64> for i64 {\n}\n",
        "trait Limits<T> { const MAX: i64 = 7; }\nimpl Limits<i64> for i64 {}\n",
        "trait Show<T> { fn show(value: T) -> i64; }\nimpl Show<i64> for i64 {fn show(value: i64) -> i64 = value}\n",
        "// 日本😀\r\ntrait Pair<T> { fn first(value: T) -> T; const MAX: i64; type Item; }\r\nimpl Pair<i64> for i64 {\r\n}\r\n",
    ];
    let mut cases = 0;
    let mut positive = 0;
    for source in sources {
        let state = state(source);
        let doc = state.documents.get("file:///workspace/hover.reml").unwrap();
        let module = ParserDriver::parse(source).value.expect("AST");
        let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
        let empty = TypecheckDriver::infer_module(None, &TypecheckConfig::default());
        let end_line = source.lines().count() as u32;
        for variant in 0..4 {
            let mut ast = module.clone();
            for declaration in &mut ast.decls {
                if let DeclKind::Impl(i) = &mut declaration.kind {
                    match variant {
                        1 => i.trait_ref = None,
                        2 => {
                            if let Some(t) = &mut i.trait_ref {
                                t.name.name = "Unknown".into();
                            }
                        }
                        3 => i.span = Span::new(0, 0),
                        _ => {}
                    }
                }
            }
            for range in [
                r((0, 0), (end_line, 0)),
                r((1, 0), (2, 1)),
                r((0, 0), (0, 0)),
                r((2, 1), (1, 0)),
                r((u32::MAX, 0), (0, 0)),
                r((0, 0), (u32::MAX, u32::MAX)),
            ] {
                for report in [&report, &empty] {
                    for _ in 0..5 {
                        let (a, x) = measured(|| {
                            original::build_missing_trait_item_code_actions(
                                doc, &ast, report, range,
                            )
                        });
                        let (b, y) = measured(|| {
                            current::build_missing_trait_item_code_actions(doc, &ast, report, range)
                        });
                        assert_eq!(b, a);
                        assert_eq!(x, y);
                        assert_eq!(
                            serde_json::to_vec(&b).unwrap(),
                            serde_json::to_vec(&a).unwrap()
                        );
                        positive += usize::from(!b.is_empty());
                    }
                    cases += 1;
                }
            }
        }
    }
    assert!(positive > 0);
    println!("trait実AST/report・default/present/未知/無ref/範囲 {cases}構成・各5回Valuebytesalloc一致、positive {positive}");
}
#[test]
fn token_replacements_braces_unicode_and_span_bounds_match_original() {
    let source = "trait Show<T> { fn show(value:T)->i64; }\nimpl Show<i64> for i64 {\n}\n";
    let module = ParserDriver::parse(source).value.unwrap();
    let implementation = module
        .decls
        .iter()
        .find_map(|d| {
            if let DeclKind::Impl(i) = &d.kind {
                Some(i)
            } else {
                None
            }
        })
        .unwrap();
    let mut cases = 0;
    for text in [source, "", "}日本😀}", "// }\n{ }", "abc"] {
        for start in 0..=text.len() + 1 {
            for end in [0, start, text.len(), text.len() + 1] {
                let mut i: ImplDecl = implementation.clone();
                i.span = Span::new(start as u32, end as u32);
                let (a, x) = measured(|| original::impl_closing_brace_offset(text, &i));
                let (b, y) = measured(|| current::impl_closing_brace_offset(text, &i));
                assert_eq!(b, a);
                assert_eq!(x, y);
                cases += 1;
            }
        }
    }
    for text in [
        "",
        "T",
        "Self",
        "T_T T2 T Self",
        "日本_日本😀 T",
        "'T' \"Self\" // T",
        "a\r\nb\nT",
    ] {
        for entries in [
            vec![],
            vec![("T", "Int64")],
            vec![("Self", "Target"), ("T", "日本")],
            vec![("日本", "X"), ("T_T", "TT")],
        ] {
            let replacements = entries
                .into_iter()
                .map(|(k, v)| (k, v.to_string()))
                .collect::<BTreeMap<_, _>>();
            for _ in 0..5 {
                let (a, x) = measured(|| original::replace_identifier_tokens(text, &replacements));
                let (b, y) = measured(|| current::replace_identifier_tokens(text, &replacements));
                assert_eq!(b, a);
                assert_eq!(x, y);
            }
            cases += 1;
        }
    }
    println!("brace/byte/Unicode/token置換 {cases}構成・値/割当一致");
}
#[test]
fn public_stdio_offers_positive_missing_trait_action_and_preserves_document() {
    let source = "trait Show<T> { fn show(value: T) -> i64; }\nimpl Show<i64> for i64 {\n}\n";
    let uri = "file:///workspace/hover.reml";
    let state = state(source);
    let params = json!({"textDocument":{"uri":uri},"range":{"start":{"line":1,"character":0},"end":{"line":2,"character":1}},"context":{"diagnostics":[]}});
    let expected = code_action_shared::build_missing_trait_item_code_actions(
        state.documents.get(uri).unwrap(),
        &ParserDriver::parse(source).value.unwrap(),
        &TypecheckDriver::infer_module(
            Some(&ParserDriver::parse(source).value.unwrap()),
            &TypecheckConfig::default(),
        ),
        r((1, 0), (2, 1)),
    );
    assert!(!expected.is_empty());
    let mut input = vec![];
    for message in [
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"reml","version":7,"text":source}}}),
        json!({"jsonrpc":"2.0","id":303,"method":"textDocument/codeAction","params":params}),
        json!({"jsonrpc":"2.0","method":"exit"}),
    ] {
        write_lsp_frame(&mut input, &serde_json::to_vec(&message).unwrap()).unwrap();
    }
    let mut output = vec![];
    let public = run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
    assert_eq!(public.documents(), &state.documents);
    let mut reader = Cursor::new(output);
    let mut found = false;
    while let Some(bytes) = read_lsp_frame(&mut reader).unwrap() {
        let v: Value = serde_json::from_slice(&bytes).unwrap();
        if v["id"] == 303 {
            let actual = v["result"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|a| a["kind"] == "quickfix.reml.trait.missingItem")
                .cloned()
                .collect::<Vec<_>>();
            assert_eq!(actual, expected);
            let text = actual[0]["edit"]["changes"][uri][0]["newText"]
                .as_str()
                .unwrap();
            assert!(text.contains("fn show(value: i64) -> i64"));
            assert!(text.contains("TODO: implement Show::show"));
            found = true;
        }
    }
    assert!(found);
}
