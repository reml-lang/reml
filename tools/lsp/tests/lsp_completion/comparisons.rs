//! Checks completion behavior and state use through the production namespace handler.
use super::*;
#[path = "original.rs"]
mod original;
macro_rules! compare {
    ($name:ident($($arg:expr),*)) => {{
        let (before,a)=measured(||original::$name($($arg),*));
        let (after,b)=measured(||completion::$name($($arg),*));
        assert_eq!(after,before,stringify!($name));
        assert_eq!(serde_json::to_vec(&after).unwrap(),serde_json::to_vec(&before).unwrap());
        assert_eq!(b,a,stringify!($name));
    }};
}
#[test]
fn completion_context_prefix_and_items_match_original() {
    let mut cases = 0;
    let owners = reml_contracts::stdlib_api::manifest()
        .entries
        .into_iter()
        .map(|e| e.owner_namespace)
        .collect::<std::collections::BTreeSet<_>>();
    for owner in owners
        .iter()
        .map(String::as_str)
        .chain(["unknown", "builtin.std.math"])
    {
        for leaves in [
            "",
            "a",
            "sin",
            "sin, sin",
            "sin as cos, cos",
            "sin,,",
            "_",
            "日",
            "😀",
            "a b",
            "a}",
        ] {
            let source = format!("日本😀\n  use {owner}::{{{leaves}");
            let column = source.rsplit('\n').next().unwrap().encode_utf16().count() as u32;
            let (before, a) =
                measured(|| original::static_item_completion_context(&source, 1, column));
            let (after, b) =
                measured(|| completion::static_item_completion_context(&source, 1, column));
            assert_eq!(a, b);
            assert_eq!(
                before
                    .as_ref()
                    .map(|c| (&c.owner, &c.prefix, &c.prior_bindings)),
                after
                    .as_ref()
                    .map(|c| (&c.owner, &c.prefix, &c.prior_bindings))
            );
            if let Some((before, after)) = before.zip(after) {
                let (before, a) =
                    measured(|| original::build_static_item_completion_items(&before));
                let (after, b) =
                    measured(|| completion::build_static_item_completion_items(&after));
                assert_eq!(after, before);
                assert_eq!(a, b);
                assert_eq!(
                    serde_json::to_vec(&after).unwrap(),
                    serde_json::to_vec(&before).unwrap()
                );
            }
            cases += 1;
        }
    }
    // 先に測る片方だけが共有レジストリの初期化費用を負わないようにする。
    let _ = crate::lsp::canonical_profile().profile();
    for prefix in ["", "I", "Int", "Str", "String", "Nat", "unknown", "日"] {
        compare!(build_canonical_type_completion_items(prefix));
        cases += 1;
    }
    for text in [
        "",
        "Int64",
        "fn f(x: string)",
        "日本😀 name_12\r\n終",
        "\n",
        "😀",
    ] {
        for line in [0, 1, 2, u32::MAX] {
            for column in (0..=text.encode_utf16().count() as u32 + 2).chain([u32::MAX]) {
                compare!(identifier_completion_prefix(text, line, column));
                cases += 1;
            }
        }
    }
    println!("補完文脈/prefix/候補 {cases} 構成");
}
#[test]
fn diagnostic_candidates_order_duplicates_and_allocations_match_original() {
    let labels = [
        Value::Null,
        json!({}),
        json!({"label":7}),
        json!({"label":""}),
        json!({"label":"x"}),
        json!({"label":"x","kind":"keyword"}),
        json!({"label":"x","kind":"class"}),
        json!({"label":"y","kind":"unknown"}),
        json!({"label":"日😀","kind":null}),
    ];
    let mut cases = 0;
    for a in &labels {
        for b in &labels {
            for c in &labels {
                let diagnostics = vec![
                    json!(null),
                    json!({"expected":{"alternatives":7}}),
                    json!({"expected":{"alternatives":[a,b]}}),
                    json!({"expected":{"alternatives":[c,a]}}),
                ];
                compare!(build_completion_items_from_diagnostics(&diagnostics));
                cases += 1;
            }
        }
    }
    println!("診断候補 {cases} 構成");
}
fn response(state: &LspServerState, params: Option<Value>, old: bool) -> Value {
    let r = if old {
        original::build_completion_response(JsonRpcId::Number(71), params, state)
    } else {
        completion::build_completion_response(
            JsonRpcId::Number(71),
            params,
            &state.documents,
            &project::ProjectContext::default(),
        )
    };
    serde_json::to_value(r).unwrap()
}

fn without_api_discovery(mut response: Value) -> Value {
    if let Some(items) = response["result"].as_array_mut() {
        items.retain(|item| {
            !matches!(
                item.pointer("/data/importKind").and_then(Value::as_str),
                Some("api_import" | "api_member")
            )
        });
    }
    response
}

#[test]
fn completion_response_and_public_route_match_original() {
    let mut cases = 0;
    let uri = "file:///workspace/hover.reml";
    let sources = [
        "",
        "fn f(x: i64) = x\n",
        "fn broken(\n",
        "@cal",
        "std.math.",
        "std.parse.",
        "std.concurrency.plan.",
        "use std.math::{",
        "use std.math::{sin, sin",
        "use builtin.std.math::{sin as cos, cos",
        "日本😀\r\nInt",
        "String",
    ];
    for source in sources {
        let state = state(source);
        for p in [
            None,
            Some(Value::Null),
            Some(json!({})),
            Some(json!({"textDocument":{"uri":"missing"},"position":{"line":0,"character":0}})),
            params(0, u32::MAX),
            params(
                0,
                source.lines().next().unwrap_or("").encode_utf16().count() as u32,
            ),
            params(1, 0),
        ] {
            let mut before = response(&state, p.clone(), true);
            // 比較元の実装より後に追加された伝播構文の候補も、順序を含めて照合する。
            if let Some(params) = p.as_ref().filter(|p| p["textDocument"]["uri"] == uri) {
                before["result"]
                    .as_array_mut()
                    .unwrap()
                    .extend(propagation::completions(
                        source,
                        params["position"]["line"].as_u64().unwrap() as u32,
                        params["position"]["character"].as_u64().unwrap() as u32,
                    ));
            }
            if source == "@cal" {
                for item in before["result"].as_array_mut().unwrap() {
                    if item.pointer("/data/canonicalAttribute").is_some() {
                        item["textEdit"] = json!({"range": {
                            "start":{"line":0,"character":0}, "end":{"line":0,"character":4}
                        }, "newText":item["insertText"]});
                    }
                }
            }
            let full_after = response(&state, p, false);
            let after = without_api_discovery(full_after.clone());
            if source.starts_with('@') {
                assert_eq!(full_after, after, "属性の補完にAPI候補を混ぜない");
            }
            assert_eq!(after, before, "source={source:?}");
            assert_eq!(
                serde_json::to_vec(&after).unwrap(),
                serde_json::to_vec(&before).unwrap()
            );
            cases += 1;
        }
        let p = params(
            0,
            source.lines().next().unwrap_or("").encode_utf16().count() as u32,
        );
        let expected = response(&state, p.clone(), false);
        let mut input = Vec::new();
        for message in [
            json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"reml","version":-7,"text":source}}}),
            json!({"jsonrpc":"2.0","id":71,"method":"textDocument/completion","params":p.unwrap()}),
            json!({"jsonrpc":"2.0","method":"exit"}),
        ] {
            write_lsp_frame(&mut input, &serde_json::to_vec(&message).unwrap()).unwrap();
        }
        let mut output = Vec::new();
        let public_state = run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
        let document = public_state.documents().get(uri).unwrap();
        assert_eq!(document.version, -7);
        assert_eq!(document.text, source);
        let mut reader = Cursor::new(output);
        let mut found = false;
        while let Some(bytes) = read_lsp_frame(&mut reader).unwrap() {
            let value: Value = serde_json::from_slice(&bytes).unwrap();
            if value["id"] == 71 {
                assert_eq!(value, expected);
                found = true;
            }
        }
        assert!(found);
        cases += 1;
    }
    println!("補完応答/public {cases} 構成");
}
