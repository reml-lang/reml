//! Existing result ownership, rejection, and value projections.
use super::*;

pub(super) fn ok_retains_borrowed_input_and_returns_an_independent_owner_per_run() {
    let input = box_string_from_str("captured");
    let parser = reml_parse_ok_value(input.ptr());
    assert!(!parser.is_null());
    unsafe { dec_ref(input.ptr()) };

    for _ in 0..2 {
        let parsed = run(
            &parser_from_ptr(parser).expect("ok parser"),
            "unchanged",
            &RunConfig::default(),
        );
        assert_eq!(parsed.span.expect("zero-width span").end.byte, 0);
        let value = parsed.value.expect("captured result").ptr();
        assert_eq!(string_from_value(value).as_deref(), Some("captured"));
        unsafe { dec_ref(value) };
    }
    reml_parse_parser_release(parser);
    assert!(reml_parse_ok_value(std::ptr::null_mut()).is_null());
}

pub(super) fn owned_parse_string_has_matching_release() {
    let value = string_value_from_str("diagnostic");
    assert!(!value.data.is_null());
    assert!(reml_parse_string_release(value));
    assert!(!reml_parse_string_release(value));
}

pub(super) fn parse_result_aliases_share_nested_owners_and_span_until_last_release() {
    let value = box_string_from_str("value").ptr();
    let diagnostics = parse_error_into_ptr(ParseError::new(
        "diagnostic",
        InputPosition {
            byte: 0,
            line: 1,
            column: 1,
        },
    )) as *mut c_void;
    let span = unsafe { reml_adt_new(0, std::ptr::null_mut()) };
    let result = reml_parse_result_t { value, diagnostics };
    register_parse_result_span(value, span);

    assert!(reml_parse_result_retain(result));
    assert!(reml_parse_result_release(result));
    assert!(!reml_parse_result_span(result).is_null());
    assert!(reml_parse_result_release(result));
    assert!(reml_parse_result_span(result).is_null());
    assert!(!super::super::result_ownership::contains_span(
        value as usize
    ));
}
