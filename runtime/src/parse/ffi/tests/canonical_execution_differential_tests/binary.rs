//! Existing binary parser outputs, rejection cases, and ownership.
use super::*;

pub(super) fn p50_parse_test_only_001_four_binary_values_preserve_checked_boundaries() {
    fn run_bytes(
        parser: *mut super::super::reml_parse_parser_t,
        input: &[u8],
    ) -> super::super::reml_parse_result_t {
        let bytes = unsafe { crate::net_box_bytes(input) };
        let result = super::super::reml_parse_run_bytes(parser, bytes, std::ptr::null());
        unsafe { dec_ref(bytes) };
        result
    }

    let any = super::super::reml_parse_bytes_any();
    let any_result = run_bytes(any, &[0x5a]);
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(any_result.value) },
        0x5a
    );
    assert!(super::super::reml_parse_result_release(any_result));

    let byte = super::super::reml_parse_bytes_byte(0x5a);
    let byte_result = run_bytes(byte, &[0x5a]);
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(byte_result.value) },
        0x5a
    );
    assert!(super::super::reml_parse_result_release(byte_result));
    let mismatch = run_bytes(byte, &[0x5b]);
    assert!(mismatch.value.is_null());
    assert!(!mismatch.diagnostics.is_null());
    assert!(super::super::reml_parse_result_release(mismatch));
    assert!(super::super::reml_parse_bytes_byte(-1).is_null());
    assert!(super::super::reml_parse_bytes_byte(256).is_null());

    let widths = unsafe { crate::net_box_bytes(&[3, 5]) };
    let fields = super::super::reml_parse_bytes_bit_fields(widths, string_arg("msb_first"), true);
    unsafe { dec_ref(widths) };
    let fields_result = run_bytes(fields, &[0b1011_0010]);
    assert!(!fields_result.value.is_null());
    assert!(super::super::reml_parse_result_release(fields_result));

    let invalid_widths = unsafe { crate::net_box_bytes(&[64, 1]) };
    let invalid_fields =
        super::super::reml_parse_bytes_bit_fields(invalid_widths, string_arg("msb"), true);
    unsafe { dec_ref(invalid_widths) };
    let invalid_fields_result = run_bytes(invalid_fields, &[0; 9]);
    let invalid_fields_error =
        parse_error_ref_from_ptr(invalid_fields_result.diagnostics.cast()).unwrap();
    assert_eq!(
        invalid_fields_error.code,
        Some("parse.plan.invalid_bit_fields")
    );
    assert!(super::super::reml_parse_result_release(
        invalid_fields_result
    ));

    let pattern_bytes = unsafe { crate::net_box_bytes(&[0xa0]) };
    let pattern =
        super::super::reml_parse_bytes_bit_pattern(pattern_bytes, 4, string_arg("msb_first"));
    unsafe { dec_ref(pattern_bytes) };
    let pattern_result = run_bytes(pattern, &[0xa0]);
    assert!(!pattern_result.value.is_null());
    assert!(super::super::reml_parse_result_release(pattern_result));
    let pattern_mismatch = run_bytes(pattern, &[0xb0]);
    let pattern_error = parse_error_ref_from_ptr(pattern_mismatch.diagnostics.cast()).unwrap();
    assert_eq!(
        pattern_error.code,
        Some("parse.binary.bit_pattern_mismatch")
    );
    assert!(super::super::reml_parse_result_release(pattern_mismatch));

    let invalid_pattern_bytes = unsafe { crate::net_box_bytes(&[0xa0]) };
    assert!(super::super::reml_parse_bytes_bit_pattern(
        invalid_pattern_bytes,
        4,
        string_arg("network")
    )
    .is_null());
    unsafe { dec_ref(invalid_pattern_bytes) };

    for parser in [any, byte, fields, invalid_fields, pattern] {
        reml_parse_parser_release(parser);
    }
}

pub(super) fn p50_parse_test_only_002_eight_binary_values_preserve_checked_rules_and_ownership() {
    fn run_bytes(
        parser: *mut super::super::reml_parse_parser_t,
        input: &[u8],
    ) -> super::super::reml_parse_result_t {
        let bytes = unsafe { crate::net_box_bytes(input) };
        let result = super::super::reml_parse_run_bytes(parser, bytes, std::ptr::null());
        unsafe { dec_ref(bytes) };
        result
    }

    fn error_code(result: &super::super::reml_parse_result_t) -> Option<&'static str> {
        parse_error_ref_from_ptr(result.diagnostics.cast()).and_then(|error| error.code)
    }

    let range = super::super::reml_parse_bytes_byte_range(0x20, 0x7e);
    let range_ok = run_bytes(range, &[0x41]);
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(range_ok.value) },
        0x41
    );
    assert!(super::super::reml_parse_result_release(range_ok));
    let range_mismatch = run_bytes(range, &[0x1f]);
    assert!(range_mismatch.value.is_null());
    assert!(super::super::reml_parse_result_release(range_mismatch));
    assert!(super::super::reml_parse_bytes_byte_range(-1, 1).is_null());
    assert!(super::super::reml_parse_bytes_byte_range(10, 9).is_null());
    assert!(super::super::reml_parse_bytes_byte_range(0, 256).is_null());

    let signed_be = super::super::reml_parse_bytes_signed(2, string_arg("be"));
    let signed_be_result = run_bytes(signed_be, &[0xff, 0x80]);
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(signed_be_result.value) },
        -128
    );
    assert!(super::super::reml_parse_result_release(signed_be_result));
    let signed_le = super::super::reml_parse_bytes_signed(2, string_arg("little"));
    let signed_le_result = run_bytes(signed_le, &[0x80, 0xff]);
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(signed_le_result.value) },
        -128
    );
    assert!(super::super::reml_parse_result_release(signed_le_result));
    assert!(super::super::reml_parse_bytes_signed(3, string_arg("be")).is_null());
    assert!(super::super::reml_parse_bytes_signed(2, string_arg("network")).is_null());

    let expected = unsafe { crate::net_box_bytes(&[0xca, 0xfe]) };
    let magic = super::super::reml_parse_bytes_magic(expected);
    unsafe { dec_ref(expected) };
    let magic_ok = run_bytes(magic, &[0xca, 0xfe, 0x01]);
    assert_eq!(
        unsafe { crate::net_bytes_from_value(magic_ok.value) }.unwrap(),
        vec![0xca, 0xfe]
    );
    assert!(super::super::reml_parse_result_release(magic_ok));
    let magic_mismatch = run_bytes(magic, &[0xca, 0xff]);
    assert_eq!(
        error_code(&magic_mismatch),
        Some("parse.binary.magic_mismatch")
    );
    assert!(super::super::reml_parse_result_release(magic_mismatch));

    // CRC32("123456789") is 0xcbf43926. The provider returns the payload as owned Bytes.
    let crc = super::super::reml_parse_bytes_crc32(9, string_arg("big"));
    let crc_input = b"123456789\xcb\xf4\x39\x26";
    let crc_ok = run_bytes(crc, crc_input);
    assert_eq!(
        unsafe { crate::net_bytes_from_value(crc_ok.value) }.unwrap(),
        b"123456789"
    );
    assert!(super::super::reml_parse_result_release(crc_ok));
    let mut bad_crc = *crc_input;
    bad_crc[12] ^= 1;
    let crc_mismatch = run_bytes(crc, &bad_crc);
    assert_eq!(
        error_code(&crc_mismatch),
        Some("parse.binary.checksum_mismatch")
    );
    assert!(super::super::reml_parse_result_release(crc_mismatch));
    let crc_incomplete = run_bytes(crc, b"123456789\xcb\xf4");
    assert_eq!(error_code(&crc_incomplete), Some("parse.binary.incomplete"));
    assert!(super::super::reml_parse_result_release(crc_incomplete));
    assert!(super::super::reml_parse_bytes_crc32(-1, string_arg("be")).is_null());
    assert!(super::super::reml_parse_bytes_crc32(1, string_arg("middle")).is_null());

    let remaining = super::super::reml_parse_bytes_remaining();
    let remaining_result = run_bytes(remaining, &[1, 2, 3]);
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(remaining_result.value) },
        3
    );
    assert!(super::super::reml_parse_result_release(remaining_result));
    let remaining_plan = runtime_plan_from_ptr(remaining).expect("remaining plan");
    let remaining_execution = execute_shared_plan(
        remaining_plan.plan(),
        "\u{1}\u{2}\u{3}",
        &PlanVerifyLimits::default(),
        &PlanExecutionLimits::default(),
        &mut RejectCallbacks,
    );
    assert_eq!(
        remaining_execution.offset, 0,
        "remaining must not consume input"
    );

    let child_u8 = super::super::reml_parse_bytes_u8();
    let length_u8 = super::super::reml_parse_bytes_length_prefixed_u8(child_u8, 8);
    reml_parse_parser_release(child_u8);
    let length_u8_ok = run_bytes(length_u8, &[1, 0x7f]);
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(length_u8_ok.value) },
        0x7f
    );
    assert!(super::super::reml_parse_result_release(length_u8_ok));

    let child_be = super::super::reml_parse_bytes_u8();
    let length_be = super::super::reml_parse_bytes_length_prefixed_u16_be(child_be, 8);
    reml_parse_parser_release(child_be);
    let length_be_ok = run_bytes(length_be, &[0, 1, 0x55]);
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(length_be_ok.value) },
        0x55
    );
    assert!(super::super::reml_parse_result_release(length_be_ok));

    let child_le = super::super::reml_parse_bytes_u8();
    let length_le = super::super::reml_parse_bytes_length_prefixed_u16_le(child_le, 8);
    reml_parse_parser_release(child_le);
    let length_le_ok = run_bytes(length_le, &[1, 0, 0x66]);
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(length_le_ok.value) },
        0x66
    );
    assert!(super::super::reml_parse_result_release(length_le_ok));

    let substream_remaining = run_bytes(length_u8, &[2, 0x7f, 0]);
    assert_eq!(
        error_code(&substream_remaining),
        Some("parse.binary.substream_remaining")
    );
    assert!(super::super::reml_parse_result_release(substream_remaining));
    let length_incomplete = run_bytes(length_u8, &[2, 0x7f]);
    assert_eq!(
        error_code(&length_incomplete),
        Some("parse.binary.incomplete")
    );
    assert!(super::super::reml_parse_result_release(length_incomplete));
    let limit_child = super::super::reml_parse_bytes_u8();
    let limited = super::super::reml_parse_bytes_length_prefixed_u8(limit_child, 1);
    reml_parse_parser_release(limit_child);
    let over_limit = run_bytes(limited, &[2, 0x7f, 0]);
    assert_eq!(
        error_code(&over_limit),
        Some("parse.binary.length_limit_exceeded")
    );
    assert!(super::super::reml_parse_result_release(over_limit));
    let invalid_child = super::super::reml_parse_bytes_u8();
    assert!(super::super::reml_parse_bytes_length_prefixed_u8(invalid_child, 0).is_null());
    reml_parse_parser_release(invalid_child);

    for parser in [
        range, signed_be, signed_le, magic, crc, remaining, length_u8, length_be, length_le,
        limited,
    ] {
        reml_parse_parser_release(parser);
    }
}

pub(super) fn p50_parse_test_only_003_preserves_binary_failure_lifecycle_and_ownership() {
    fn run_bytes(
        parser: *mut super::super::reml_parse_parser_t,
        input: &[u8],
    ) -> super::super::reml_parse_result_t {
        let bytes = unsafe { crate::net_box_bytes(input) };
        let result = super::super::reml_parse_run_bytes(parser, bytes, std::ptr::null());
        unsafe { dec_ref(bytes) };
        result
    }

    fn error_code(result: &super::super::reml_parse_result_t) -> Option<&'static str> {
        parse_error_ref_from_ptr(result.diagnostics.cast()).and_then(|error| error.code)
    }

    let take = super::super::reml_parse_bytes_take(2);
    let take_ok = run_bytes(take, b"ABC");
    assert_eq!(
        unsafe { crate::net_bytes_from_value(take_ok.value) }.unwrap(),
        b"AB"
    );
    assert!(super::super::reml_parse_result_release(take_ok));
    let take_incomplete = run_bytes(take, b"A");
    assert_eq!(
        error_code(&take_incomplete),
        Some("parse.binary.incomplete")
    );
    assert!(super::super::reml_parse_result_release(take_incomplete));
    assert!(super::super::reml_parse_bytes_take(-1).is_null());
    assert!(super::super::reml_parse_bytes_take(i64::from(u32::MAX) + 1).is_null());

    let u8_parser = super::super::reml_parse_bytes_u8();
    let u16_be = super::super::reml_parse_bytes_u16_be();
    let u16_le = super::super::reml_parse_bytes_u16_le();
    let u32_be = super::super::reml_parse_bytes_u32_be();
    let u32_le = super::super::reml_parse_bytes_u32_le();
    for (parser, input, expected) in [
        (u8_parser, &[0x7f][..], 0x7f),
        (u16_be, &[0x12, 0x34][..], 0x1234),
        (u16_le, &[0x34, 0x12][..], 0x1234),
        (u32_be, &[0x01, 0x23, 0x45, 0x67][..], 0x0123_4567),
        (u32_le, &[0x67, 0x45, 0x23, 0x01][..], 0x0123_4567),
    ] {
        let result = run_bytes(parser, input);
        assert_eq!(
            unsafe { super::super::reml_unbox_i64(result.value) },
            expected
        );
        assert!(super::super::reml_parse_result_release(result));
    }
    let fixed_incomplete = run_bytes(u32_be, &[1, 2, 3]);
    assert_eq!(
        error_code(&fixed_incomplete),
        Some("parse.binary.incomplete")
    );
    assert!(super::super::reml_parse_result_release(fixed_incomplete));

    let wide = super::super::reml_parse_bytes_unsigned_wide(8, string_arg("be"));
    let wide_result = run_bytes(wide, b"ABCDEFGH");
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(field_ptr(wide_result.value, 0)) },
        63
    );
    let nested_bytes = field_ptr(wide_result.value, 1);
    unsafe { inc_ref(nested_bytes) };
    assert!(super::super::reml_parse_result_release(wide_result));
    assert_eq!(
        unsafe { crate::net_bytes_from_value(nested_bytes) }.unwrap(),
        b"ABCDEFGH"
    );
    unsafe { dec_ref(nested_bytes) };
    assert!(super::super::reml_parse_bytes_unsigned_wide(3, string_arg("be")).is_null());
    assert!(super::super::reml_parse_bytes_unsigned_wide(8, string_arg("network")).is_null());

    let varint = super::super::reml_parse_bytes_varint(10);
    let varint_ok = run_bytes(varint, &[0xac, 0x02]);
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(varint_ok.value) },
        300
    );
    assert!(super::super::reml_parse_result_release(varint_ok));
    let non_canonical = run_bytes(varint, &[0x80, 0x00]);
    assert_eq!(
        error_code(&non_canonical),
        Some("parse.binary.varint_non_canonical")
    );
    assert!(super::super::reml_parse_result_release(non_canonical));
    let incomplete = run_bytes(varint, &[0x80]);
    assert_eq!(
        error_code(&incomplete),
        Some("parse.binary.varint_incomplete")
    );
    assert!(super::super::reml_parse_result_release(incomplete));
    let short_varint = super::super::reml_parse_bytes_varint(1);
    let too_long = run_bytes(short_varint, &[0x80]);
    assert_eq!(error_code(&too_long), Some("parse.binary.varint_too_long"));
    assert!(super::super::reml_parse_result_release(too_long));
    let integer_overflow = run_bytes(
        varint,
        &[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01],
    );
    assert_eq!(
        error_code(&integer_overflow),
        Some("parse.binary.integer_overflow")
    );
    assert!(super::super::reml_parse_result_release(integer_overflow));
    assert!(super::super::reml_parse_bytes_varint(0).is_null());
    assert!(super::super::reml_parse_bytes_varint(11).is_null());

    for parser in [
        take,
        u8_parser,
        u16_be,
        u16_le,
        u32_be,
        u32_le,
        wide,
        varint,
        short_varint,
    ] {
        reml_parse_parser_release(parser);
    }
}
