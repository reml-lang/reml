//! 通常のテスト用 CodeLens を、撤去前の実装から抽出した対照と照合する。
use super::*;
use reml_analysis::testing::{build_test_discovery, TestDiscoveryContext};
#[path = "../../src/server/test_lenses.rs"]
mod current;
#[path = "original.rs"]
mod original;

fn lens_state(source: &str) -> LspServerState {
    let mut state = state(source);
    let document = state.documents.get("file:///workspace/hover.reml").unwrap();
    let item = TextDocumentItem {
        uri: "file:///workspace/main.reml".into(),
        language_id: "reml".into(),
        version: document.version,
        text: document.text.clone(),
    };
    state.documents.apply_did_open(DidOpenTextDocumentParams {
        text_document: item,
    });
    state
}

#[test]
fn test_lenses_preserve_order_ranges_and_commands() {
    for source in [
        "module App.Main\nfn main() -> Int64 { 0 }\n",
        "test works { expect true }",
        "",
        "fn broken(",
    ] {
        let state = lens_state(source);
        let before = state.documents.clone();
        for p in [
            None,
            Some(Value::Null),
            Some(json!({"textDocument":{"uri":"file:///missing"}})),
            Some(json!({"textDocument":{"uri":"file:///workspace/main.reml"}})),
        ] {
            // Warm up parsing and type checking identically for both implementations.
            for _ in 0..2 {
                original::build_code_lens_response(JsonRpcId::Number(2), p.clone(), &state);
                current::build_code_lens_response(
                    JsonRpcId::Number(2),
                    p.clone(),
                    &state.documents,
                );
            }
            for _ in 0..5 {
                let (a, x) = measured(|| {
                    original::build_code_lens_response(JsonRpcId::Number(2), p.clone(), &state)
                });
                let (b, y) = measured(|| {
                    current::build_code_lens_response(
                        JsonRpcId::Number(2),
                        p.clone(),
                        &state.documents,
                    )
                });
                assert_eq!(a, b);
                // `current` reuses the cached `TypecheckReport` per unchanged document version.
                assert!(y.0 <= x.0 && y.1 <= x.1, "cached={y:?} original={x:?}");
                assert_eq!(
                    serde_json::to_vec(&a).unwrap(),
                    serde_json::to_vec(&b).unwrap()
                );
            }
        }
        if source == "test works { expect true }" {
            let response = serde_json::to_value(current::build_code_lens_response(
                JsonRpcId::Number(2),
                Some(json!({"textDocument":{"uri":"file:///workspace/main.reml"}})),
                &state.documents,
            ))
            .unwrap();
            assert_eq!(response["result"].as_array().unwrap().len(), 2);
            assert_eq!(response["result"][0]["command"]["title"], "Run Test");
            assert_eq!(response["result"][1]["command"]["title"], "Debug Test");
            assert_eq!(
                response["result"][0]["command"]["command"],
                COMMAND_RUN_TEST
            );
            assert_eq!(
                response["result"][1]["command"]["command"],
                COMMAND_DEBUG_TEST
            );
            assert_eq!(
                response["result"][0]["command"]["arguments"][0]["testId"],
                "workspace::workspace/main.reml::works"
            );
        }
        assert_eq!(state.documents, before);
    }
}
