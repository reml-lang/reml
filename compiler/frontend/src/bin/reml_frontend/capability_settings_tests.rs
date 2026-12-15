//! Covers JSON capability forms, string and object semantics, recursion order, and overrides.
use super::capability_settings::extend_capabilities;
use reml_frontend::typeck::RuntimeCapability;
use serde_json::json;

#[test]
fn json_shapes_keep_identifier_stage_and_last_occurrence_order() {
    let mut target = vec![RuntimeCapability::parse("seed@beta").unwrap()];
    let value = json!([
        null, false, 12, {"id": null}, {"stage": "beta"}, " ", "@beta",
        " Alpha@beta ",
        [{"id": "Alpha", "stage": " ExP "}, {"id": "日本😀", "stage": null}],
        {"id": "alpha", "stage": " CUSTOM "},
        {"id": "", "stage": []},
        {"id": "seed", "stage": " "},
        "gamma:experimental"
    ]);
    let before = value.clone();
    extend_capabilities(&mut target, &value);
    assert_eq!(value, before);
    let actual: Vec<_> = target
        .iter()
        .map(|cap| (cap.id().as_str(), cap.stage().as_str()))
        .collect();
    assert_eq!(
        actual,
        [
            ("Alpha", "experimental"),
            ("日本😀", "stable"),
            ("alpha", "custom"),
            ("", "stable"),
            ("seed", "stable"),
            ("gamma", "experimental")
        ]
    );
}

#[test]
fn nested_arrays_keep_depth_order_and_replacement_position() {
    let mut nested = json!(["early", {"id":"middle","stage":"beta"}, "early@experimental"]);
    for _ in 0..32 {
        nested = json!([null, nested]);
    }
    let mut target = Vec::new();
    extend_capabilities(&mut target, &nested);
    let actual: Vec<_> = target
        .iter()
        .map(|cap| (cap.id().as_str(), cap.stage().as_str()))
        .collect();
    assert_eq!(actual, [("middle", "beta"), ("early", "experimental")]);
}
