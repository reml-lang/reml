//! Compares eager tuple reads, rejection, structured details, and owned strings with the original numeric diagnostics.
use super::*;
pub extern "C" fn before_reml_std_parse_numeric_overflow_error_v1(
    _digits: *const reml_string_t,
    _min: *const reml_string_t,
    _max: *const reml_string_t,
    _target: *const reml_string_t,
    _radix: i64,
    _span: *mut c_void,
) -> *mut reml_parse_error_t {
    let (Ok(digits), Ok(min), Ok(max), Ok(target), Ok(radix), Some(span)) = (
        string_from_ptr_checked(_digits),
        string_from_ptr_checked(_min),
        string_from_ptr_checked(_max),
        string_from_ptr_checked(_target),
        u8::try_from(_radix),
        span_from_value(_span),
    ) else {
        return std::ptr::null_mut();
    };
    if !(2..=36).contains(&radix) {
        return std::ptr::null_mut();
    }
    let info = combinator::NumericOverflowInfo { min, max, target };
    parse_error_into_ptr(combinator::numeric_overflow_error(
        span, &digits, info, radix,
    ))
}

pub extern "C" fn before_reml_std_parse_numeric_parse_error_v1(
    _repr: *const reml_string_t,
    _cause: *const reml_string_t,
    _span: *mut c_void,
) -> *mut reml_parse_error_t {
    let (Ok(repr), Ok(cause), Some(span)) = (
        string_from_ptr_checked(_repr),
        string_from_ptr_checked(_cause),
        span_from_value(_span),
    ) else {
        return std::ptr::null_mut();
    };
    parse_error_into_ptr(combinator::numeric_parse_error(span, &repr, cause))
}
use super::super::{
    dec_ref, make_span, parse_error_ref_from_ptr, reml_box_bool, reml_parse_error_release,
    reml_record_from,
};
fn arg(s: &str) -> reml_string_t {
    reml_string_t {
        data: s.as_ptr(),
        length: s.len() as i64,
    }
}
fn compare(a: *mut reml_parse_error_t, b: *mut reml_parse_error_t) {
    assert_eq!(a.is_null(), b.is_null());
    if a.is_null() {
        return;
    }
    assert_eq!(parse_error_ref_from_ptr(a), parse_error_ref_from_ptr(b));
    reml_parse_error_release(a);
    reml_parse_error_release(b);
}
#[test]
fn numeric_diagnostics_preserve_checked_carriers_radix_span_and_structured_fields() {
    let span = make_span(2, 1, 3, 8, 2, 4);
    let tag = unsafe { reml_box_bool(1) };
    let invalid_utf8 = [0xff];
    let bad = reml_string_t {
        data: invalid_utf8.as_ptr(),
        length: 1,
    };
    let negative = reml_string_t {
        data: std::ptr::dangling(),
        length: -1,
    };
    for text in [
        std::ptr::null(),
        &arg(""),
        &arg("123"),
        &arg("あ"),
        &bad,
        &negative,
    ] {
        for raw_span in [span, tag, std::ptr::null_mut()] {
            for radix in [i64::MIN, -1, 0, 1, 2, 10, 16, 36, 37, 255, 256, i64::MAX] {
                compare(
                    before_reml_std_parse_numeric_overflow_error_v1(
                        text,
                        &arg("0"),
                        &arg("255"),
                        &arg("UInt8"),
                        radix,
                        raw_span,
                    ),
                    reml_std_parse_numeric_overflow_error_v1(
                        text,
                        &arg("0"),
                        &arg("255"),
                        &arg("UInt8"),
                        radix,
                        raw_span,
                    ),
                );
            }
            compare(
                before_reml_std_parse_numeric_parse_error_v1(text, &arg("cause あ"), raw_span),
                reml_std_parse_numeric_parse_error_v1(text, &arg("cause あ"), raw_span),
            );
        }
    }
    for index in 0..4 {
        let mut fields = [arg("9"), arg("0"), arg("255"), arg("UInt8")];
        fields[index] = negative;
        compare(
            before_reml_std_parse_numeric_overflow_error_v1(
                &fields[0], &fields[1], &fields[2], &fields[3], 10, span,
            ),
            reml_std_parse_numeric_overflow_error_v1(
                &fields[0], &fields[1], &fields[2], &fields[3], 10, span,
            ),
        );
    }
    unsafe {
        dec_ref(span);
        dec_ref(tag)
    };
}
#[test]
fn numeric_errors_own_details_after_caller_releases_strings_and_span() {
    let digits = "999".to_owned();
    let span = make_span(0, 1, 1, 3, 1, 4);
    let errors = [
        before_reml_std_parse_numeric_overflow_error_v1(
            &arg(&digits),
            &arg("0"),
            &arg("255"),
            &arg("UInt8"),
            10,
            span,
        ),
        reml_std_parse_numeric_overflow_error_v1(
            &arg(&digits),
            &arg("0"),
            &arg("255"),
            &arg("UInt8"),
            10,
            span,
        ),
    ];
    drop(digits);
    unsafe { dec_ref(span) };
    compare(errors[0], errors[1]);
}
#[test]
fn numeric_error_creation_evaluates_span_even_for_invalid_strings() {
    if let Ok(mode) = std::env::var("CMR_NUMERIC_ERRORS_CHILD") {
        let raw = unsafe { reml_box_bool(1) };
        let mut fields = [raw; 3];
        let bad_position = unsafe { reml_record_from(3, fields.as_mut_ptr()) };
        let mut ends = [bad_position; 2];
        let span = unsafe { reml_record_from(2, ends.as_mut_ptr()) };
        let bad = reml_string_t {
            data: std::ptr::null(),
            length: -1,
        };
        match mode.as_str() {
            "before-overflow" => {
                before_reml_std_parse_numeric_overflow_error_v1(
                    &bad,
                    &arg("0"),
                    &arg("255"),
                    &arg("UInt8"),
                    0,
                    span,
                );
            }
            "current-overflow" => {
                reml_std_parse_numeric_overflow_error_v1(
                    &bad,
                    &arg("0"),
                    &arg("255"),
                    &arg("UInt8"),
                    0,
                    span,
                );
            }
            "before-parse" => {
                before_reml_std_parse_numeric_parse_error_v1(&bad, &arg("cause"), span);
            }
            "current-parse" => {
                reml_std_parse_numeric_parse_error_v1(&bad, &arg("cause"), span);
            }
            _ => panic!("unknown child mode"),
        };
        panic!("Spanのeager unbox拒否が必要です");
    }
    let exe = std::env::current_exe().unwrap();
    for face in ["overflow", "parse"] {
        let outputs=["before","current"].map(|side|std::process::Command::new(&exe).args(["parse::ffi::numeric_errors::tests::numeric_error_creation_evaluates_span_even_for_invalid_strings","--exact","--nocapture"]).env("CMR_NUMERIC_ERRORS_CHILD",format!("{side}-{face}")).output().unwrap());
        assert_eq!(outputs[0].status.code(), Some(1));
        assert_eq!(outputs[0].status.code(), outputs[1].status.code());
        for output in outputs {
            assert!(String::from_utf8_lossy(&output.stderr).contains("i64 unbox type tag mismatch"));
        }
    }
}
