//! Numeric diagnostic ABI with eager input evaluation, span and radix validation, and structured errors.
use super::error_ownership::parse_error_into_ptr;
use super::native_strings::string_from_ptr_checked;
use super::span_codec::span_from_value;
use super::{reml_parse_error_t, reml_result_err_payload, reml_result_ok_payload, reml_string_t};
use crate::parse::combinator::{self, Span};
use crate::{reml_box_i64, text_conversion_abi::runtime_string_error_value};
use std::ffi::c_void;
struct OverflowInput {
    digits: String,
    info: combinator::NumericOverflowInfo,
    radix: u8,
    span: Span,
}
fn overflow_input(
    _digits: *const reml_string_t,
    _min: *const reml_string_t,
    _max: *const reml_string_t,
    _target: *const reml_string_t,
    _radix: i64,
    _span: *mut c_void,
) -> Option<OverflowInput> {
    let (Ok(digits), Ok(min), Ok(max), Ok(target), Ok(radix), Some(span)) = (
        string_from_ptr_checked(_digits),
        string_from_ptr_checked(_min),
        string_from_ptr_checked(_max),
        string_from_ptr_checked(_target),
        u8::try_from(_radix),
        span_from_value(_span),
    ) else {
        return None;
    };
    if !(2..=36).contains(&radix) {
        return None;
    }
    let info = combinator::NumericOverflowInfo { min, max, target };
    Some(OverflowInput {
        digits,
        info,
        radix,
        span,
    })
}
/// Builds a `ParseError` for numeric overflow.
#[no_mangle]
pub extern "C" fn reml_std_parse_numeric_overflow_error_v1(
    _digits: *const reml_string_t,
    _min: *const reml_string_t,
    _max: *const reml_string_t,
    _target: *const reml_string_t,
    _radix: i64,
    _span: *mut c_void,
) -> *mut reml_parse_error_t {
    let Some(OverflowInput {
        digits,
        info,
        radix,
        span,
    }) = overflow_input(_digits, _min, _max, _target, _radix, _span)
    else {
        return std::ptr::null_mut();
    };
    parse_error_into_ptr(combinator::numeric_overflow_error(
        span, &digits, info, radix,
    ))
}

fn parse_error_input(
    _repr: *const reml_string_t,
    _cause: *const reml_string_t,
    _span: *mut c_void,
) -> Option<(String, String, Span)> {
    let (Ok(repr), Ok(cause), Some(span)) = (
        string_from_ptr_checked(_repr),
        string_from_ptr_checked(_cause),
        span_from_value(_span),
    ) else {
        return None;
    };
    Some((repr, cause, span))
}
/// Builds a `ParseError` for a numeric parse failure.
#[no_mangle]
pub extern "C" fn reml_std_parse_numeric_parse_error_v1(
    _repr: *const reml_string_t,
    _cause: *const reml_string_t,
    _span: *mut c_void,
) -> *mut reml_parse_error_t {
    let Some((repr, cause, span)) = parse_error_input(_repr, _cause, _span) else {
        return std::ptr::null_mut();
    };
    parse_error_into_ptr(combinator::numeric_parse_error(span, &repr, cause))
}

/// 文字列全体をUIntに変換し、失敗時はStringErrorを返す。
#[export_name = "reml_std_parse_parse_u64"]
pub extern "C" fn reml_parse_parse_u64(value: *const reml_string_t, radix: i64) -> *mut c_void {
    let Ok(value) = string_from_ptr_checked(value) else {
        return unsafe {
            reml_result_err_payload(runtime_string_error_value(0, 0, "invalid UTF-8 string"))
        };
    };
    unsafe {
        match reml_parse_plan::parse_unsigned_text(&value, radix.into()) {
            // LLVMの整数carrierは、UIntでも64ビット列をi64として格納する。
            Ok(value) => reml_result_ok_payload(reml_box_i64(value as i64)),
            Err(error) => reml_result_err_payload(runtime_string_error_value(
                error.offset as i64,
                error.byte,
                &error.detail,
            )),
        }
    }
}

#[cfg(test)]
#[path = "parse_u64_tests.rs"]
mod integer_tests;
#[cfg(test)]
#[path = "numeric_errors_tests.rs"]
mod tests;
