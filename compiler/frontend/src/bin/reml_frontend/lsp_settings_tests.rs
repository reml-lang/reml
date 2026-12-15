//! Covers LSP configuration normalization, accepted and rejected inputs, and load errors.
use super::*;
#[test]
fn normalization_keeps_outer_keys_nested_collisions_arrays_and_scalar_values() {
    let input = json!({"extensions":{"OuterName":{"xY":1,"x_y":2,"nestedArray":[{"minBytes":3},"日本",4,null]}}});
    let output = parse_lsp_config_value(&input).unwrap().to_json();
    assert_eq!(
        output["extensions"],
        json!({"OuterName":{"x_y":2,"nested_array":[{"min_bytes":3},"日本",4,null]}})
    );
    assert_eq!(normalize_lsp_key("HTTPServer2ID"), "httpserver2_id");
    assert_eq!(normalize_lsp_key("日本A1B"), "日本a1_b");
    assert_eq!(input["extensions"]["OuterName"]["xY"], 1);
}
#[test]
fn scalar_selection_ignores_wrong_types_but_rejects_invalid_recursion_labels() {
    assert_eq!(
        parse_lsp_config_value(&json!([])).unwrap_err(),
        "LSP 設定は JSON オブジェクトである必要があります"
    );
    let output = parse_lsp_config_value(&json!({"requireEof":1,"packrat":false,"trace":"true","leftRecursion":true,"extensions":[]})).unwrap().to_json();
    assert_eq!(output, json!({"packrat":false}));
    assert_eq!(
        parse_lsp_config_value(&json!({"leftRecursion":"invalid","extensions":{}})).unwrap_err(),
        "leftRecursion は off/on/auto のいずれかである必要があります: invalid"
    );
    assert_eq!(parse_lsp_config_value(&json!({"leftRecursion":"auto","requireEof":true,"mergeWarnings":false,"legacyResult":false,"experimentalEffects":true})).unwrap().to_json(), json!({"left_recursion":"auto","require_eof":true,"merge_warnings":false,"legacy_result":false,"experimental_effects":true}));
}
#[test]
fn load_rejections_keep_path_and_normalized_file_payload() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("日本 config.json");
    let missing = load_lsp_config_normalized_json(&path).unwrap_err();
    assert!(missing.starts_with(&format!("{}: ", path.display())));
    fs::write(&path, "{").unwrap();
    let invalid = load_lsp_config_normalized_json(&path).unwrap_err();
    assert!(invalid.starts_with(&format!("{}: ", path.display())));
    assert_ne!(missing, invalid);
    fs::write(&path, r#"{"extensions":{"stream":{"minBytes":2}}}"#).unwrap();
    assert_eq!(
        load_lsp_config_normalized_json(&path).unwrap(),
        json!({"extensions":{"stream":{"min_bytes":2}}})
    );
}
