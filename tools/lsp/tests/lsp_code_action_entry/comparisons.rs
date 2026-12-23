//! Compares candidate order and limits, rejected edits, ranges, versions, and public standard I/O.
use super::*;
#[path = "original.rs"]
mod original;
fn p(start: (u32, u32), end: (u32, u32)) -> Option<Value> {
    Some(
        json!({"textDocument":{"uri":"file:///workspace/hover.reml"},"range":{"start":{"line":start.0,"character":start.1},"end":{"line":end.0,"character":end.1}}}),
    )
}
fn response(state: &LspServerState, p: Option<Value>, old: bool) -> Value {
    let r = if old {
        original::build_code_action_response(JsonRpcId::Number(96), p, state)
    } else {
        code_actions::build_code_action_response(
            JsonRpcId::Number(96),
            p,
            &state.documents,
        )
    };
    serde_json::to_value(r).unwrap()
}

/// Drops the token insertions the original offered for every expected token of a parser
/// diagnostic. Under N70 only the certain delimiter insertion remains, so the current response
/// may hold a subset of those insertions.
fn without_token_insertions(response: &Value) -> (Value, Vec<Value>) {
    let mut rest = response.clone();
    let mut insertions = Vec::new();
    if let Some(actions) = rest.get_mut("result").and_then(Value::as_array_mut) {
        actions.retain(|action| {
            let insertion = action["kind"] == "quickfix"
                && action["title"]
                    .as_str()
                    .is_some_and(|title| title.starts_with("Insert `"));
            if insertion {
                insertions.push(action.clone());
            }
            !insertion
        });
    }
    (rest, insertions)
}

/// Returns true when the responses differ by design and only their shared part was compared.
fn assert_reference_response(before: &Value, after: &Value) -> bool {
    let (before_rest, before_insertions) = without_token_insertions(before);
    let (after_rest, after_insertions) = without_token_insertions(after);
    if before_insertions != after_insertions {
        assert!(
            after_insertions
                .iter()
                .all(|action| before_insertions.contains(action)),
            "元の実装に無い挿入候補が増えました"
        );
        assert_reference_response(&before_rest, &after_rest);
        // The responses differ by design, so the byte and allocation comparisons do not apply.
        return true;
    }
    if after.pointer("/result/0/data/compatibilityEntryId")
        != Some(&json!("compat.path.builtin-anchor"))
    {
        assert_eq!(after, before);
        return false;
    }
    let mut ordinary_actions = after.clone();
    let actions = ordinary_actions["result"].as_array_mut().unwrap();
    let migration = actions.remove(0);
    assert_eq!(migration["kind"], "quickfix.reml.canonical");
    assert_eq!(
        migration.pointer("/edit/documentChanges/0/edits/0/newText"),
        Some(&json!("std")),
    );
    assert_eq!(&ordinary_actions, before);
    true
}

fn compare(state: &LspServerState, p: Option<Value>, measure: bool, repetitions: usize) -> Value {
    for _ in 0..2 {
        assert_reference_response(
            &response(state, p.clone(), true),
            &response(state, p.clone(), false),
        );
    }
    let mut last = Value::Null;
    for _ in 0..repetitions {
        let input = p.clone();
        let input2 = p.clone();
        let (before, a) = measured(|| response(state, input, true));
        let (after, b) = measured(|| response(state, input2, false));
        let contains_migration = assert_reference_response(&before, &after);
        if measure && !contains_migration {
            assert!(
                b.0 <= a.0 && b.1 <= a.1,
                "現行の実装が元の実装より多く割り当てました"
            );
        }
        if !contains_migration {
            assert_eq!(
                serde_json::to_vec(&after).unwrap(),
                serde_json::to_vec(&before).unwrap()
            );
        }
        last = after;
    }
    last
}
#[test]
fn candidate_order_limit_and_allocations_match_original() {
    let sources = [
        "fn main()=1\n",
        "fn main(x: String) = x\n",
        "use builtin.std.collections.list::{push_back, push_back}\nfn main()=1\n",
        "trait Show<T> { fn show(value: T) -> i64; }\nimpl Show<i64> for i64 {\n}\n",
        "fn bad( =\n",
        "",
    ];
    let mut cases = 0;
    for source in sources {
        let state = state(source);
        let r = compare(
            &state,
            p((0, 0), (u32::MAX, u32::MAX)),
            source != sources[3],
            5,
        );
        assert!(r["result"].as_array().unwrap().len() <= 20);
        if source == sources[0] {
            let actions = r["result"].as_array().unwrap();
            assert_eq!(actions[0]["kind"], "source.fixAll.reml.formatting");
            assert_eq!(actions[1]["kind"], "source.fixAll.reml.formatting.command");
        }
        if source == sources[2] {
            assert_eq!(
                r.pointer("/result/0/data/compatibilityEntryId"),
                Some(&json!("compat.path.builtin-anchor")),
            );
        }
        cases += 1;
    }
    println!("候補順と上限 {cases} 構成の応答と割当てを照合した");
}
#[test]
fn refusal_ranges_uri_and_document_state_match_original() {
    let source = "// 日本😀\r\nfn main(x: String) = x\r\n";
    let state = state(source);
    let before = state.documents.clone();
    let inputs = [
        None,
        Some(Value::Null),
        Some(json!({})),
        Some(json!(false)),
        Some(
            json!({"textDocument":{"uri":"missing"},"range":{"start":{"line":0,"character":0},"end":{"line":1,"character":1}}}),
        ),
        p((0, 0), (0, 0)),
        p((1, 0), (1, 30)),
        p((2, 0), (0, 0)),
        p((u32::MAX, u32::MAX), (u32::MAX, u32::MAX)),
        p((0, 4), (0, 5)),
    ];
    for input in inputs {
        compare(&state, input, false, 1);
        assert_eq!(state.documents, before);
    }
}
#[test]
fn public_code_actions_match_original_and_preserve_negative_versions() {
    let uri = "file:///workspace/hover.reml";
    let sources = [
        "fn main()=1\n",
        "fn main(x: String) = x\n",
        "use builtin.std.collections.list::{push_back, push_back}\nfn main()=1\n",
        "trait Show<T> { fn show(value: T) -> i64; }\nimpl Show<i64> for i64 {\n}\n",
        "// 日本😀\r\nfn bad( =\r\n",
    ];
    let mut cases = 0;
    for source in sources {
        let mut state = LspServerState {
            documents: DocumentStore::new(),
        };
        state.documents.apply_did_open(DidOpenTextDocumentParams {
            text_document: TextDocumentItem {
                uri: uri.into(),
                language_id: "reml".into(),
                version: -10,
                text: source.into(),
            },
        });
        let mut input = vec![];
        write_lsp_frame(&mut input,&serde_json::to_vec(&json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"reml","version":-10,"text":source}}})).unwrap()).unwrap();
        let mut expected = vec![];
        for p in [
            p((0, 0), (u32::MAX, u32::MAX)),
            p((0, 0), (0, 0)),
            Some(Value::Null),
            Some(json!({})),
            p((u32::MAX, 0), (0, 0)),
        ] {
            let mut e = response(&state, p.clone(), false);
            assert_reference_response(&response(&state, p.clone(), true), &e);
            e["id"] = json!(expected.len() + 100);
            expected.push(e);
            write_lsp_frame(&mut input,&serde_json::to_vec(&json!({"jsonrpc":"2.0","id":expected.len()-1+100,"method":"textDocument/codeAction","params":p})).unwrap()).unwrap();
            cases += 1;
        }
        write_lsp_frame(
            &mut input,
            &serde_json::to_vec(&json!({"jsonrpc":"2.0","method":"exit"})).unwrap(),
        )
        .unwrap();
        let mut output = vec![];
        let public = run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
        assert_eq!(public.documents(), &state.documents);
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
    }
    println!("公開codeAction {cases} 構成");
}
