//! Existing runner outputs, rejection cases, and ownership.
use super::*;

pub(super) fn both_run_entries_reject_wrong_input_kind_with_same_stable_code() {
    let text_parser = reml_std_parse_string_v1(&string_arg("a"));
    let bytes = unsafe { crate::net_box_bytes(b"a") };
    let text_as_bytes = super::super::reml_parse_run_bytes(text_parser, bytes, std::ptr::null());
    unsafe { dec_ref(bytes) };
    let text_error = parse_error_ref_from_ptr(text_as_bytes.diagnostics.cast())
        .expect("text parser on bytes must fail");
    assert_eq!(text_error.code, Some("parse.plan.input_kind_mismatch"));
    assert!(super::super::reml_parse_result_release(text_as_bytes));

    let byte_parser = super::super::reml_parse_bytes_u16_be();
    let byte_as_text =
        super::super::reml_parse_run(byte_parser, &string_arg("ab"), std::ptr::null());
    let byte_error = parse_error_ref_from_ptr(byte_as_text.diagnostics.cast())
        .expect("byte parser on text must fail");
    assert_eq!(byte_error.code, Some("parse.plan.input_kind_mismatch"));
    assert!(super::super::reml_parse_result_release(byte_as_text));

    reml_parse_parser_release(text_parser);
    reml_parse_parser_release(byte_parser);
}

pub(super) fn canonical_run_enforces_eof_like_reference_execution() {
    let text = string_arg("a");
    let parser = reml_std_parse_string_v1(&text);
    let config = RunConfig {
        require_eof: true,
        ..RunConfig::default()
    };
    let reference = run(
        &parser_from_ptr(parser).expect("valid reference parser"),
        "ax",
        &config,
    );
    assert!(reference.value.is_none());
    let canonical = run_registered_plan(parser, "ax", &config).expect("registered plan");
    assert!(canonical.value.is_null());
    assert!(!canonical.diagnostics.is_null());
    reml_parse_error_release(canonical.diagnostics.cast());
    reml_parse_parser_release(parser);
}
