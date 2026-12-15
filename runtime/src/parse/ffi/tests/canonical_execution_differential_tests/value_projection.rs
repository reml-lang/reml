//! Existing value projection outputs, rejection cases, and ownership.
use super::*;

pub(super) fn optional_string_projects_to_nullable_native_value() {
    let text = string_arg("a");
    let literal = reml_std_parse_string_v1(&text);
    let parser = reml_parse_opt(literal);
    let result =
        run_registered_plan(parser, "a", &RunConfig::default()).expect("registered optional plan");
    assert!(result.diagnostics.is_null());
    assert_eq!(string_from_value(result.value), Some("a".into()));
    unsafe { dec_ref(result.value) };

    let missing = run_registered_plan(parser, "x", &RunConfig::default())
        .expect("registered optional plan accepts missing value");
    assert!(missing.diagnostics.is_null());
    assert!(!missing.value.is_null());
    assert!(super::super::reml_option_is_none_value(missing.value));
    unsafe { dec_ref(missing.value) };

    let reference = run(
        &parser_from_ptr(parser).expect("optional reference parser"),
        "x",
        &RunConfig::default(),
    );
    let reference_value = reference.value.expect("optional reference succeeds");
    assert!(super::super::reml_option_is_none_value(
        reference_value.ptr()
    ));
    unsafe { dec_ref(reference_value.ptr()) };
    reml_parse_parser_release(literal);
    reml_parse_parser_release(parser);
}

pub(super) fn registered_unknown_node_rejects_without_silent_legacy_fallback() {
    let parser = reml_parse_ok();
    register_runtime_plan(parser, primitive_runtime_plan(PlanNode::Unknown));
    let result = run_registered_plan(parser, "", &RunConfig::default())
        .expect("unknown node remains a registered plan");
    assert!(result.value.is_null());
    let error = parse_error_ref_from_ptr(result.diagnostics.cast())
        .expect("structured unknown-operation diagnostic");
    assert_eq!(error.code, Some("parse.plan.unknown_operation"));
    reml_parse_error_release(result.diagnostics.cast());
    reml_parse_parser_release(parser);
}
