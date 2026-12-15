//! UIntのABI、境界値、構造化された変換失敗を確認する。
use super::super::{dec_ref, field_ptr, reml_adt_t, reml_unbox_i64, string_from_value};
use super::*;

fn arg(text: &str) -> reml_string_t {
    reml_string_t {
        data: text.as_ptr(),
        length: text.len() as i64,
    }
}

fn assert_error(result: *mut c_void, offset: i64, byte: u8, detail: &str) {
    let error = unsafe { &*result.cast::<reml_adt_t>() };
    assert_eq!(error.tag, 1);
    assert_eq!(
        unsafe { reml_unbox_i64(field_ptr(error.payload, 2)) },
        offset
    );
    assert_eq!(
        unsafe { reml_unbox_i64(field_ptr(error.payload, 0)) },
        i64::from(byte)
    );
    let rendered = string_from_value(field_ptr(error.payload, 1)).unwrap();
    assert!(rendered.contains(detail), "{rendered}");
    unsafe { dec_ref(result) };
}

#[test]
fn unsigned_integer_result_owns_the_full_uint_range() {
    for (text, radix, expected) in [
        ("0", 10, 0),
        ("+1", 10, 1),
        ("9223372036854775807", 10, i64::MAX as u64),
        ("9223372036854775808", 10, 1 << 63),
        ("18446744073709551615", 10, u64::MAX),
        ("ffffffffffffffff", 16, u64::MAX),
        ("FFFFFFFFFFFFFFFF", 16, u64::MAX),
        ("3w5e11264sgsf", 36, u64::MAX),
    ] {
        let input = text.to_owned();
        let result = reml_parse_parse_u64(&arg(&input), radix);
        drop(input);
        let ok = unsafe { &*result.cast::<reml_adt_t>() };
        assert_eq!(ok.tag, 0);
        assert_eq!(unsafe { reml_unbox_i64(ok.payload) } as u64, expected);
        unsafe { dec_ref(result) };
    }
}

#[test]
fn unsigned_integer_failure_preserves_byte_offset_and_reason() {
    for (text, radix, offset, byte, detail) in [
        ("18446744073709551616", 10, 19, b'6', "too large"),
        ("10000000000000000", 16, 16, b'0', "too large"),
        ("-1", 10, 0, b'-', "negative sign"),
        ("12z", 10, 2, b'z', "invalid digit"),
        ("12 ", 10, 2, b' ', "invalid digit"),
        ("12\0", 10, 2, 0, "invalid digit"),
        ("12あ", 10, 2, 0xe3, "invalid digit"),
        ("", 10, 0, 0, "empty"),
        ("+", 10, 1, 0, "invalid digit"),
    ] {
        let input = text.to_owned();
        let result = reml_parse_parse_u64(&arg(&input), radix);
        drop(input);
        assert_error(result, offset, byte, detail);
    }
    for radix in [i64::MIN, -1, 0, 1, 37, i64::MAX] {
        assert_error(
            reml_parse_parse_u64(&arg("1"), radix),
            0,
            0,
            &format!("invalid radix: {radix}"),
        );
    }
    let invalid = [0xff_u8];
    let invalid = reml_string_t {
        data: invalid.as_ptr(),
        length: 1,
    };
    for input in [std::ptr::null(), &invalid] {
        assert_error(reml_parse_parse_u64(input, 10), 0, 0, "invalid UTF-8");
    }
}
