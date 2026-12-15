//! Compares expected label byte limits, ordering, the five-candidate cap, rejected FixIts, and public responses.
use super::*;
#[path = "original.rs"]
mod original;
fn diagnostic(primary: Value, alternatives: Value) -> Value {
    json!({"primary":primary,"expected":{"alternatives":alternatives}})
}
#[test]
fn expected_labels_ranges_order_limit_bytes_allocations_and_versions_match_original() {
    let labels = [
        "",
        "identifier",
        "IDENTIFIER",
        "expression",
        "Expression",
        "`identifier`",
        " ",
        " `(` ",
        ";",
        "日本",
        "😀",
        "x y",
        "abcdefghijklmnopqrstuvwx",
        "abcdefghijklmnopqrstuvwxy",
        "日本日本日本日本日本",
        "``Text``",
    ];
    let mixed = Value::Array(
        labels
            .iter()
            .map(|label| json!({"label":label}))
            .chain([Value::Null, json!(12), json!({}), json!({"label":false})])
            .collect(),
    );
    let many = Value::Array(
        (0..12)
            .map(|i| json!({"label":format!("token{i}")}))
            .collect(),
    );
    let mut cases = 0;
    for source in ["", "fn main() = 1\n", "日本😀\r\nabc\n", "fn bad( =\n"] {
        let state = state(source);
        let doc = state.documents.get("file:///workspace/hover.reml").unwrap();
        for primary in [
            json!({}),
            json!({"start_line":1,"start_col":1}),
            json!({"start_line":1,"start_col":4}),
            json!({"start_line":2,"start_col":1,"end_line":1,"end_col":1}),
            json!({"start_line":u64::MAX,"start_col":u64::MAX}),
            json!(false),
            Value::Null,
        ] {
            for alternatives in [
                mixed.clone(),
                many.clone(),
                Value::Null,
                json!({}),
                json!([]),
            ] {
                let d = diagnostic(primary.clone(), alternatives);
                for _ in 0..5 {
                    let (a, x) = measured(|| original::build_expected_token_code_actions(doc, &d));
                    let (b, y) =
                        measured(|| code_actions::build_expected_token_code_actions(doc, &d));
                    assert_eq!(b, a);
                    // The current builder shares the faster edit validation, so it may allocate less.
                    assert!(
                        y.0 <= x.0 && y.1 <= x.1,
                        "現行の実装が元の実装より多く割り当てました"
                    );
                    assert_eq!(
                        serde_json::to_vec(&b).unwrap(),
                        serde_json::to_vec(&a).unwrap()
                    );
                    assert!(b.len() <= 5);
                }
                cases += 1;
            }
        }
        let r = code_actions::build_expected_token_code_actions(
            doc,
            &diagnostic(json!({"start_line":1,"start_col":1}), many.clone()),
        );
        assert_eq!(r.len(), 5);
        for (i, a) in r.iter().enumerate() {
            assert_eq!(a["title"], format!("Insert `token{i}`"));
            assert_eq!(
                a["edit"]["documentChanges"][0]["textDocument"]["version"],
                doc.version
            );
        }
        for d in diagnostics::collect_parser_diagnostics_json(doc) {
            assert_eq!(
                original::build_expected_token_code_actions(doc, &d),
                code_actions::build_expected_token_code_actions(doc, &d)
            );
        }
    }
    println!("expected label/範囲拒否/順/5上限/版/Valuebytesalloc {cases}構成・各5回一致");
}
