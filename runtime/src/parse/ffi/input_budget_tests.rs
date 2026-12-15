use super::super::{parse_error_ref_from_ptr, reml_parse_result_release};
use super::*;

#[test]
fn input_limit_checks_bytes_and_rejects_invalid_settings_before_execution() {
    let mut config = RunConfig::default();
    for (value, code) in [
        (serde_json::json!(0), "parser.budget.input_bytes"),
        (serde_json::json!(1), "parser.budget.input_bytes"),
        (serde_json::json!(-1), "parse.plan.resource_limit_invalid"),
        (serde_json::json!("1"), "parse.plan.resource_limit_invalid"),
    ] {
        config
            .extensions
            .entry("limits".into())
            .or_default()
            .insert("max_input_bytes".into(), value);
        let failure = input_budget_failure("é", &config).unwrap();
        assert!(failure.value.is_null());
        let error = parse_error_ref_from_ptr(failure.diagnostics.cast()).unwrap();
        assert_eq!(error.code, Some(code));
        assert!(error.message.contains("max_input_bytes"));
        assert!(error.message.contains("compatibility setting"));
        assert!(reml_parse_result_release(failure));
    }
    config
        .extensions
        .get_mut("limits")
        .unwrap()
        .insert("max_input_bytes".into(), 2.into());
    assert!(input_budget_failure("é", &config).is_none());
    assert!(input_budget_failure("", &config).is_none());
}

#[test]
fn byte_limit_reports_raw_offset_and_returns_owned_diagnostics() {
    let input = "\nあ".to_owned();
    let mut config = RunConfig::default();
    config
        .extensions
        .entry("limits".into())
        .or_default()
        .insert("max_input_bytes".into(), 2.into());
    let current = input_budget_failure(&input, &config).unwrap();
    drop(input);
    drop(config);

    let error = parse_error_ref_from_ptr(current.diagnostics.cast()).unwrap();
    assert_eq!(error.code, Some("parser.budget.input_bytes"));
    assert_eq!(error.position.byte, 2);
    assert_eq!(error.position.line, 2);
    assert!(error.message.contains("used 4, effective limit 2"));
    assert!(reml_parse_result_release(current));
}
