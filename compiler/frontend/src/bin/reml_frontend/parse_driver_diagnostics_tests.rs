//! Covers expected-token ordering, context boundaries, and left-recursion diagnostic compatibility.
use super::*;
#[test]
fn rule_labels_and_token_categories_keep_order_and_single_rule() {
    let error = runtime_parse::ParseError::new(
        "value",
        runtime_parse::Input::new("1+").advance(2).position(),
    )
    .with_expected_tokens([
        "identifier".to_owned(),
        "式".to_owned(),
        "<eof>".to_owned(),
        "+".to_owned(),
    ]);
    let diagnostic = build_parse_driver_diagnostic(&error, "1+", Some("式"));
    assert_eq!(diagnostic["code"], "parser.syntax.expected_tokens");
    assert_eq!(
        diagnostic["message"],
        "構文エラー: `+` の後に 式 が必要です"
    );
    let alternatives = diagnostic["expected"]["alternatives"].as_array().unwrap();
    assert_eq!(
        alternatives
            .iter()
            .filter(|item| item["label"] == "式")
            .count(),
        1
    );
    assert!(alternatives
        .iter()
        .any(|item| item["label"] == "identifier"));
    assert!(alternatives.iter().any(|item| item["label"] == "+"));
}
#[test]
fn context_handles_utf8_boundary_and_empty_expected_fallback() {
    assert_eq!(derive_context_note("日本", 1, Some("式")), None);
    assert_eq!(
        derive_context_note("1+ \n", 4, None),
        Some("`+` の後に 項 が必要です".to_owned())
    );
    let error = runtime_parse::ParseError::new("value", runtime_parse::Input::new("").position());
    let diagnostic = build_parse_driver_diagnostic(&error, "", None);
    assert_eq!(diagnostic["expected"]["alternatives"][0]["label"], "value");
}
#[test]
fn left_recursion_diagnostic_keeps_its_early_return_shape() {
    let error = runtime_parse::ParseError::new(
        LEFT_RECURSION_MESSAGE,
        runtime_parse::Input::new("日本").position(),
    );
    assert_eq!(
        build_parse_driver_diagnostic(&error, "日本", Some("式")),
        serde_json::json!({
            "severity":"error", "code":"E4001", "domain":"parser", "message":"左再帰を検出しました", "expected":[]
        })
    );
}
