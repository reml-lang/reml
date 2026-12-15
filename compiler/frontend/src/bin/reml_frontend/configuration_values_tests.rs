//! Covers value interpretation and JSON extension overrides, preserving differences in trimming, case handling, and shallow merges.
use super::configuration_values::{
    convert_stage_id, merge_extension, parse_left_recursion_strategy, parse_on_off,
};
use reml_frontend::typeck::StageId;
use reml_runtime::{run_config::LeftRecursionStrategy, stage::StageId as RuntimeStageId};
use serde_json::json;

#[test]
fn scalar_aliases_and_stage_boundaries_keep_existing_values() {
    assert_eq!(parse_on_off(" TRUE "), Ok(true));
    assert_eq!(parse_on_off("0"), Ok(false));
    assert_eq!(
        parse_on_off(" maybe "),
        Err("値 `maybe` は on/off ではありません".into())
    );
    assert_eq!(
        parse_left_recursion_strategy(" AUTO "),
        Ok(LeftRecursionStrategy::Auto)
    );
    assert_eq!(
        parse_left_recursion_strategy("unknown"),
        Err("値 `unknown` は off/on/auto ではありません".into())
    );
    for (input, expected) in [
        ("stable", RuntimeStageId::Stable),
        ("BETA", RuntimeStageId::Beta),
        ("Alpha", RuntimeStageId::Alpha),
        ("exp", RuntimeStageId::Experimental),
        (" stable ", RuntimeStageId::Experimental),
        ("日本😀", RuntimeStageId::Experimental),
    ] {
        assert_eq!(convert_stage_id(&StageId::new(input)), expected);
    }
}

#[test]
fn extension_merge_replaces_nested_values_and_keeps_detached_opaque_fields() {
    let existing = json!({"opaque": [null, {"日本😀": 1}], "nested": {"keep": 1, "replace": 2}});
    let overrides = json!({"nested": {"replace": false}, "new": []});
    let before = existing.clone();
    let mut actual = merge_extension(Some(&existing), overrides.as_object().unwrap());
    assert_eq!(
        actual,
        json!({"opaque": [null, {"日本😀": 1}], "nested": {"replace": false}, "new": []})
    );
    actual["opaque"][1]["日本😀"] = json!(2);
    assert_eq!(existing, before);
    assert_eq!(
        merge_extension(Some(&json!(false)), overrides.as_object().unwrap()),
        overrides
    );
    assert_eq!(
        merge_extension(None, json!({}).as_object().unwrap()),
        json!({})
    );
}
