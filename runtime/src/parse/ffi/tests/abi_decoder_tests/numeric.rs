//! Existing numeric ABI outputs, rejection rules, and ownership.
use super::*;

pub(super) fn numeric_error_preserves_radix_and_span_without_silent_correction() {
    let span = super::super::make_span(2, 1, 3, 5, 1, 6);
    let error = reml_std_parse_numeric_overflow_error_v1(
        &string_arg("999"),
        &string_arg("0"),
        &string_arg("255"),
        &string_arg("u8"),
        10,
        span,
    );
    let decoded = parse_error_ref_from_ptr(error.cast()).expect("overflow error");
    assert_eq!(decoded.position.byte, 2);
    assert!(decoded.message.contains("999"));
    reml_parse_error_release(error);

    for radix in [1, 37, i64::MAX] {
        assert!(reml_std_parse_numeric_overflow_error_v1(
            &string_arg("999"),
            &string_arg("0"),
            &string_arg("255"),
            &string_arg("u8"),
            radix,
            span,
        )
        .is_null());
    }
    assert!(reml_std_parse_numeric_parse_error_v1(
        &string_arg("x"),
        &string_arg("invalid digit"),
        std::ptr::null_mut(),
    )
    .is_null());
    assert!(reml_std_parse_numeric_parse_error_v1(
        std::ptr::null(),
        &string_arg("invalid digit"),
        span,
    )
    .is_null());
    unsafe { dec_ref(span) };
}

pub(super) fn explicit_parse_diagnostics_numeric_and_normalization_are_lossless() {
    let first = box_string_from_str("identifier");
    let second = box_string_from_str("number");
    let expected = unsafe {
        let list = List_u002Eempty();
        let list = List_u002Epush_back(list, first.ptr());
        List_u002Epush_back(list, second.ptr())
    };
    let parser = reml_parse_fail_with_expectations(
        &string_arg("expected expression"),
        expected,
        &string_arg("}"),
    );
    let failed = run(
        &parser_from_ptr(parser).expect("failure parser"),
        "}",
        &RunConfig::default(),
    );
    assert!(failed.value.is_none());
    assert_eq!(failed.diagnostics[0].message, "expected expression");
    assert_eq!(
        failed.diagnostics[0].expected_tokens,
        ["identifier", "number"]
    );
    assert_eq!(
        failed.diagnostics[0].extensions["parser.syntax.unexpected"],
        "}"
    );
    reml_parse_parser_release(parser);
    unsafe { dec_ref(expected) };

    let ok_ptr = reml_parse_parse_u64(&string_arg("ff"), 16);
    let ok = unsafe { &*(ok_ptr as *const reml_adt_t) };
    assert_eq!(ok.tag, 0);
    assert_eq!(unsafe { reml_unbox_i64(ok.payload) } as u64, 255);
    let invalid = reml_parse_parse_u64(&string_arg("1"), 1);
    assert_eq!(unsafe { (*(invalid as *const reml_adt_t)).tag }, 1);

    let nfc = reml_parse_require_nfc(&string_arg("é"));
    assert_eq!(unsafe { (*(nfc as *const reml_adt_t)).tag }, 0);
    let non_nfc = reml_parse_require_nfc(&string_arg("e\u{301}"));
    assert_eq!(unsafe { (*(non_nfc as *const reml_adt_t)).tag }, 1);
    for value in [ok_ptr, invalid, nfc, non_nfc] {
        unsafe { dec_ref(value) };
    }
}
