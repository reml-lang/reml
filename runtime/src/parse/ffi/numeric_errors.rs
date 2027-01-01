//! Unsigned integer conversion ABI with radix validation and structured errors.
use super::native_strings::string_from_ptr_checked;
use super::{reml_result_err_payload, reml_result_ok_payload, reml_string_t};
use crate::{reml_box_i64, text_conversion_abi::runtime_string_error_value};
use std::ffi::c_void;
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
