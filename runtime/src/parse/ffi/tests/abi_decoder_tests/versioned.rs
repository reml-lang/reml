//! Existing versioned ABI outputs, rejection rules, and ownership.
use super::*;

pub(super) fn versioned_run_distinguishes_null_parser_from_invalid_utf8() {
    let valid = reml_string_t {
        data: b"x".as_ptr(),
        length: 1,
    };
    let null_parser = reml_parse_run_v2(std::ptr::null_mut(), &valid, std::ptr::null());
    assert_eq!(null_parser.status, reml_parse_status_t::InvalidParser);

    let invalid = [0xffu8];
    let invalid = reml_string_t {
        data: invalid.as_ptr(),
        length: 1,
    };
    let invalid_input = reml_parse_run_v2(
        std::ptr::dangling_mut::<super::super::reml_parse_parser_t>(),
        &invalid,
        std::ptr::null(),
    );
    assert_eq!(invalid_input.status, reml_parse_status_t::InvalidInput);
}
