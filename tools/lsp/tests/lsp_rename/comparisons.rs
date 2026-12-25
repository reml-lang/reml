//! Compares rename behavior for static aliases, separate namespaces, cross-document edits, and public responses.
use super::*;
use crate::lsp::protocol::JsonRpcResponse;
#[path = "original.rs"]
mod original;
fn same<T: std::fmt::Debug + PartialEq + serde::Serialize>(
    old: impl Fn() -> T,
    new: impl Fn() -> T,
) {
    // Exclude initial parser cache construction from measurement, and compare the results of the first calls too.
    for _ in 0..2 {
        assert_eq!(old(), new());
    }
    for _ in 0..5 {
        let (before, a) = measured(&old);
        let (after, b) = measured(&new);
        assert_eq!(after, before);
        assert_eq!(a, b);
        assert_eq!(
            serde_json::to_vec(&after).unwrap(),
            serde_json::to_vec(&before).unwrap()
        );
    }
}
#[test]
fn canonical_import_rename_edits_and_member_namespace_are_preserved() {
    for word in [
        "",
        "name",
        "_",
        "_1",
        "1name",
        "name_suffix",
        "name name",
        "日本",
        "😀",
        "name-foo",
        "fn",
        "use",
        "const",
        "true",
        "false",
        "require",
        "as",
        "Name",
        "a9",
        "\n",
    ] {
        same(
            || original::is_rename_identifier(word),
            || rename::is_rename_identifier(word),
        );
    }
    let uri = "file:///main.reml";
    for (source, selected, inserted) in [
        (
            "use std.collections.list.{push_back}\nfn f(xs: List<int>) = push_back(xs, 1)\n",
            "push_back",
            "push_back as extend",
        ),
        (
            "use std.collections.list.{push_back as append}\nfn f(xs: List<int>) = append(xs, 1)\n",
            "append",
            "extend",
        ),
        (
            "use std.collections.list.push_back as append\nfn f(xs: List<int>) = append(xs, 1)\n",
            "append",
            "extend",
        ),
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(parsed.diagnostics.is_empty());
        let tokens = imports::reference_tokens(&parsed);
        let selected_at = source.rfind(selected).unwrap();
        let token = imports::identifier_at(&tokens, selected_at).unwrap();
        let edit = rename::build_standard_import_rename_edit(uri, source, &parsed, token, "extend")
            .expect("正準の導入名を変更できる");
        let edits = edit["changes"][uri].as_array().unwrap();
        assert_eq!(edits.len(), 2);
        assert_eq!(edits[0]["newText"], inserted);
        assert_eq!(edits[1]["newText"], "extend");
        assert!(
            rename::build_standard_import_rename_edit(uri, source, &parsed, token, "xs").is_none()
        );
    }

    let source = "fn use_both(value: Owner) = { type(Owner).same(value); value.same() }\n";
    let static_offset = source.find(").same").unwrap() + 2;
    let value_offset = source.rfind(".same").unwrap() + 1;
    assert_eq!(
        rename::rename_namespace_at_offset(source, static_offset),
        rename::RenameNamespace::Static
    );
    assert_eq!(
        rename::rename_namespace_at_offset(source, value_offset),
        rename::RenameNamespace::Value
    );
}
#[test]
fn workspace_edits_and_location_namespace_defaults_match_original() {
    let state = state("fn f(value: Owner) = { type(Owner).same(value); value.same() }\n");
    let uri = "file:///workspace/hover.reml";
    let malformed = [
        Value::Null,
        json!({}),
        json!({"uri":7}),
        json!({"uri":"missing"}),
        json!({"uri":uri,"range":null}),
        json!({"uri":uri,"range":{"start":{"line":4294967296_u64,"character":0}}}),
        json!({"uri":uri,"range":{"start":{"line":0,"character":4294967296_u64}}}),
        json!({"uri":uri,"range":{"start":{"line":-1,"character":"bad"}}}),
    ];
    for location in malformed.iter().chain(
        [
            json!({"uri":uri,"range":{"start":{"line":0,"character":28}}}),
            json!({"uri":uri,"range":{"start":{"line":0,"character":47}}}),
        ]
        .iter(),
    ) {
        // 初回だけ行う共有データの初期化を、割り当ての計測から外す。
        original::rename_location_namespace(&state, location);
        let (before, a) = measured(|| original::rename_location_namespace(&state, location));
        let (after, b) = measured(|| rename::rename_location_namespace(&state.documents, location));
        assert_eq!(format!("{after:?}"), format!("{before:?}"));
        assert_eq!(a, b);
    }
    let samples = [
        Value::Null,
        json!({}),
        json!({"uri":"z","range":null}),
        json!({"uri":"a","range":{"start":{"line":2,"character":3}}}),
        json!({"uri":"z","range":{"start":{"line":1,"character":0}}}),
        json!({"uri":3,"range":0}),
    ];
    for count in 0..=samples.len() {
        for shift in 0..samples.len() {
            let locations = samples
                .iter()
                .cycle()
                .skip(shift)
                .take(count)
                .cloned()
                .collect::<Vec<_>>();
            for name in ["new", "", "😀"] {
                let old = locations.clone();
                let new = locations.clone();
                let (before, a) =
                    measured(|| original::build_workspace_edit_from_locations(old, name));
                let (after, b) =
                    measured(|| rename::build_workspace_edit_from_locations(new, name));
                assert_eq!(before, after);
                assert_eq!(a, b);
                assert_eq!(
                    serde_json::to_vec(&before).unwrap(),
                    serde_json::to_vec(&after).unwrap()
                );
            }
        }
    }
    assert_eq!(
        rename::build_workspace_edit_from_locations(vec![], "new"),
        Value::Null
    );
    let edit = rename::build_workspace_edit_from_locations(
        vec![json!({"uri":"a","range":1}), json!({"uri":"a","range":2})],
        "new",
    );
    assert_eq!(edit["changes"]["a"][0]["range"], 1);
    assert_eq!(edit["changes"]["a"][1]["range"], 2);
}
fn response(state: &LspServerState, p: Option<Value>, old: bool) -> Value {
    let r = if old {
        original::build_rename_response(JsonRpcId::Number(94), p, state)
    } else {
        rename::build_rename_response(
            JsonRpcId::Number(94),
            p,
            &state.documents,
            &project::ProjectContext::default(),
        )
    };
    serde_json::to_value(r).unwrap()
}
#[test]
fn rename_response_and_public_multiple_documents_match_original() {
    let uri = "file:///workspace/hover.reml";
    let sources = [
        "fn name() = 1\nfn f() = name()\n// 😀 name\n",
        "use std.collections.list.{push_back}\nfn f(xs: List<int>) = push_back(xs,1)\n",
        "use std.collections.list.{push_back as append}\nfn f(xs: List<int>) = append(xs,1)\n",
        "fn f(value: Owner) = { type(Owner).same(value); value.same() }\n",
        "",
    ];
    let mut cases = 0;
    for source in sources {
        let mut state = state(source);
        let others = [
            (
                "file:///z.reml",
                "name push_back append type(Owner).same(v)\n",
            ),
            (
                "file:///a.reml",
                "// 日本😀 name\nfn f(v: Owner) = v.same()\n",
            ),
        ];
        for (u, text) in others {
            state.documents.apply_did_open(DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: u.into(),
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
            Some(
                json!({"textDocument":{"uri":"missing"},"position":{"line":0,"character":0},"newName":"new"}),
            ),
        ];
        let offsets = [
            0,
            source.find("name").unwrap_or(0),
            source.find("push_back").unwrap_or(0),
            source.rfind("append").unwrap_or(0),
            source.find(").same").map_or(0, |i| i + 2),
            source.rfind(".same").map_or(0, |i| i + 1),
            source.len(),
        ];
        for offset in offsets {
            let (line, character) = positions::byte_offset_to_lsp_position(source, offset).unwrap();
            for new_name in ["new_name", " new_name ", "fn", "", "1bad", "name"] {
                inputs.push(Some(json!({"textDocument":{"uri":uri},"position":{"line":line,"character":character},"newName":new_name})));
            }
        }
        inputs.push(Some(json!({"textDocument":{"uri":uri},"position":{"line":u32::MAX,"character":u32::MAX},"newName":"new_name"})));
        let mut input = vec![];
        for (u, text) in std::iter::once((uri, source)).chain(others) {
            write_lsp_frame(&mut input,&serde_json::to_vec(&json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":u,"languageId":"reml","version":-10,"text":text}}})).unwrap()).unwrap();
        }
        let mut expected = vec![];
        for p in inputs {
            let after = response(&state, p.clone(), false);
            if source.is_empty() {
                assert_eq!(after, response(&state, p.clone(), true));
            }
            cases += 1;
            if let Some(p) = p {
                let mut e = after;
                e["id"] = json!(expected.len() + 100);
                expected.push(e);
                write_lsp_frame(&mut input,&serde_json::to_vec(&json!({"jsonrpc":"2.0","id":expected.len()-1+100,"method":"textDocument/rename","params":p})).unwrap()).unwrap();
            }
        }
        if source.starts_with("fn name") {
            let mut p = params(0, 4).unwrap();
            p["newName"] = json!("new_name");
            let r = response(&state, Some(p), false);
            assert_eq!(r["result"]["changes"].as_object().unwrap().len(), 3);
        }
        write_lsp_frame(
            &mut input,
            &serde_json::to_vec(&json!({"jsonrpc":"2.0","method":"exit"})).unwrap(),
        )
        .unwrap();
        let mut output = vec![];
        let public = run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
        for (u, text) in std::iter::once((uri, source)).chain(others) {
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
    }
    println!("rename応答/public {cases} 構成");
}
