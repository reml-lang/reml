//! Borrowed UTF-8 validation, byte-to-integer conversion, and native builder mutable borrow ABI.
use crate::native_value_codec::{bytes_len, read_bytes};
use crate::text_unicode_error_abi::p50_text_unicode_error_result;
use crate::{
    net_box_string, net_bytes_from_value, ok_result, reml_get_type_tag, reml_result_ok_payload,
    reml_unbox_i64, runtime_box_string, runtime_collect_ptr_list, runtime_string_from_abi,
    runtime_string_to_abi, REML_TAG_INT,
};
use reml_contracts::value_reads::{self, BinaryNumber, Number};
use std::ffi::c_void;

unsafe extern "C" {
    #[link_name = "reml_std_text_builder"]
    fn legacy_text_builder_new() -> *mut c_void;
    #[link_name = "reml_std_text_push_str"]
    fn legacy_text_builder_push_str(
        builder: *mut c_void,
        value: crate::parse::ffi::reml_string_t,
    ) -> *mut c_void;
    #[link_name = "reml_std_text_finish"]
    fn legacy_text_builder_finish(builder: *mut c_void) -> crate::parse::ffi::reml_string_t;
}

#[export_name = "reml_std_text_utf8_decode_v1"]
pub extern "C" fn reml_runtime_std_text_utf8_decode_v1(bytes: *mut c_void) -> *mut c_void {
    let bytes = match unsafe { net_bytes_from_value(bytes) } {
        Ok(bytes) => bytes,
        Err(message) => {
            return unsafe {
                p50_text_unicode_error_result(4, &message, None, "std.text.utf8.decode")
            };
        }
    };
    match std::str::from_utf8(&bytes) {
        Ok(text) => unsafe { reml_result_ok_payload(runtime_box_string(text)) },
        Err(error) => unsafe {
            p50_text_unicode_error_result(
                0,
                "byte sequence is not valid UTF-8",
                Some(error.valid_up_to()),
                "std.text.utf8.decode",
            )
        },
    }
}

#[export_name = "reml_std_text_append_v1"]
pub extern "C" fn reml_runtime_std_text_append_v1(
    left: crate::parse::ffi::reml_string_t,
    right: crate::parse::ffi::reml_string_t,
) -> crate::parse::ffi::reml_string_t {
    let mut output = unsafe { runtime_string_from_abi(left) };
    output.push_str(&unsafe { runtime_string_from_abi(right) });
    unsafe { runtime_string_to_abi(&output) }
}

#[export_name = "reml_std_text_builder_new_v1"]
pub extern "C" fn reml_runtime_std_text_builder_new_v1() -> *mut c_void {
    unsafe { legacy_text_builder_new() }
}

#[export_name = "reml_std_text_builder_push_str_v1"]
pub extern "C" fn reml_runtime_std_text_builder_push_str_v1(
    builder: *mut c_void,
    text: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let updated = unsafe { legacy_text_builder_push_str(builder, text) };
    if updated.is_null() {
        return std::ptr::null_mut();
    }
    // Reml unit uses a null pointer. The caller keeps the builder owner under a mutable borrow.
    std::ptr::null_mut()
}

/// Consumes the builder owner and returns the accumulated text.
#[export_name = "reml_std_text_builder_finish_v1"]
pub extern "C" fn reml_runtime_std_text_builder_finish_v1(
    builder: *mut c_void,
) -> crate::parse::ffi::reml_string_t {
    unsafe {
        let text = legacy_text_builder_finish(builder);
        crate::dec_ref(builder);
        text
    }
}

#[export_name = "reml_std_text_byte_len_v1"]
pub extern "C" fn reml_runtime_std_text_byte_len_v1(text: crate::parse::ffi::reml_string_t) -> i64 {
    text.length.max(0)
}

#[export_name = "reml_std_text_bytes_from_list_v1"]
pub extern "C" fn reml_runtime_std_text_bytes_from_list_v1(values: *mut c_void) -> *mut c_void {
    let mut bytes = Vec::new();
    for value in unsafe { runtime_collect_ptr_list(values) } {
        match native_byte_from_value(value) {
            Ok(byte) => bytes.push(byte),
            Err(error) => return error,
        }
    }
    unsafe { reml_result_ok_payload(crate::bytes_array_abi::runtime_box_bytes_array(&bytes)) }
}

#[export_name = "reml_std_text_bytes_slice_by_byte_v1"]
pub extern "C" fn reml_runtime_std_text_bytes_slice_by_byte_v1(
    bytes: *mut c_void,
    start: i64,
    end: i64,
) -> *mut c_void {
    let range = usize::try_from(start).ok().zip(usize::try_from(end).ok());
    // 切り出す分だけを読む。全体を写すと、少しずつ読み進める処理が長さの2乗で遅くなる。
    let part = range
        .filter(|(start, end)| start <= end && end <= &(unsafe { bytes_len(bytes) } as usize))
        .and_then(|(start, end)| unsafe {
            read_bytes(bytes, |byte| {
                (start..end).map(byte).collect::<Option<Vec<_>>>()
            })
        });
    if let Some(part) = part {
        return unsafe {
            reml_result_ok_payload(crate::bytes_array_abi::runtime_box_bytes_array(&part))
        };
    }
    let bytes = match unsafe { net_bytes_from_value(bytes) } {
        Ok(bytes) => bytes,
        Err(message) => {
            return unsafe {
                p50_text_unicode_error_result(4, &message, None, "std.text.bytes.slice_by_byte")
            };
        }
    };
    match range.and_then(|(start, end)| bytes.get(start..end)) {
        Some(slice) => unsafe {
            reml_result_ok_payload(crate::bytes_array_abi::runtime_box_bytes_array(slice))
        },
        None => unsafe {
            p50_text_unicode_error_result(
                4,
                "バイトの切り出し範囲がバイト列の外にあります",
                None,
                "std.text.bytes.slice_by_byte",
            )
        },
    }
}

#[export_name = "reml_std_text_as_bytes"]
pub extern "C" fn reml_std_text_as_bytes_export(value: *mut c_void) -> *mut c_void {
    value
}

#[export_name = "reml_std_text_bytes_decode_utf8"]
pub extern "C" fn reml_std_text_bytes_decode_utf8_export(value: *mut c_void) -> *mut c_void {
    let bytes = match unsafe { net_bytes_from_value(value) } {
        Ok(bytes) => bytes,
        Err(message) => {
            return crate::abi_error_payload::plugin_invoke_error_result(
                "text.unicode.invalid_bytes",
                &message,
            )
        }
    };
    match std::str::from_utf8(&bytes) {
        Ok(text) => ok_result(unsafe { net_box_string(text) }),
        Err(error) => crate::abi_error_payload::plugin_invoke_error_result(
            "text.unicode.invalid_utf8",
            &format!("invalid UTF-8 at byte {}", error.valid_up_to()),
        ),
    }
}

// The caller retains the byte vector and snapshot iterator, then releases them in the original order after building an element error.
fn native_byte_from_value(value: *mut c_void) -> Result<u8, *mut c_void> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_INT {
        return Err(unsafe {
            p50_text_unicode_error_result(
                4,
                "byte list contains a non-integer value",
                None,
                "std.text.bytes.from_list",
            )
        });
    }
    let value = unsafe { reml_unbox_i64(value) };
    if !(0..=255).contains(&value) {
        return Err(unsafe {
            p50_text_unicode_error_result(
                4,
                "byte list value is outside 0..=255",
                None,
                "std.text.bytes.from_list",
            )
        });
    }
    Ok(value as u8)
}

#[cfg(test)]
mod text_bytes_boundary_tests {
    use super::*;
    use crate::{
        dec_ref, inc_ref, net_field_ptr, net_string_from_value, reml_adt_payload, reml_array_from,
        reml_box_i64, reml_get_type_tag, reml_is_ctor_tag, reml_string_release, reml_unbox_i64,
        runtime_box_string, runtime_string_from_abi, RESULT_TAG_ERR, RESULT_TAG_OK,
    };
    fn abi(s: &str) -> crate::parse::ffi::reml_string_t {
        crate::parse::ffi::reml_string_t {
            data: s.as_ptr(),
            length: s.len() as i64,
        }
    }
    fn array(mut values: Vec<*mut c_void>) -> *mut c_void {
        let array = unsafe { reml_array_from(values.len() as i64, values.as_mut_ptr()) };
        for value in values {
            unsafe {
                dec_ref(value);
            }
        }
        array
    }
    fn error(result: *mut c_void, message: &str) {
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
        let payload = unsafe { reml_adt_payload(result) };
        assert!(unsafe { reml_is_ctor_tag(net_field_ptr(payload, 0), 4) });
        assert_eq!(
            unsafe { net_string_from_value(net_field_ptr(payload, 1)) }.as_deref(),
            Some(message)
        );
        assert!(net_field_ptr(payload, 2).is_null());
        assert_eq!(
            unsafe { net_string_from_value(net_field_ptr(payload, 3)) }.as_deref(),
            Some("std.text.bytes.from_list")
        );
        unsafe {
            dec_ref(result);
        }
    }

    #[test]
    fn byte_lists_check_integer_ranges_reject_null_types_and_return_owned_values() {
        let values = array(vec![
            unsafe { reml_box_i64(0) },
            unsafe { reml_box_i64(127) },
            unsafe { reml_box_i64(255) },
        ]);
        let result = reml_runtime_std_text_bytes_from_list_v1(values);
        unsafe {
            dec_ref(values);
        }
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
        assert_eq!(
            unsafe { net_bytes_from_value(reml_adt_payload(result)) }.unwrap(),
            [0, 127, 255]
        );
        unsafe {
            dec_ref(result);
        }
        for invalid in [std::ptr::null_mut(), unsafe { runtime_box_string("x") }] {
            let values = array(vec![unsafe { reml_box_i64(1) }, invalid]);
            let result = reml_runtime_std_text_bytes_from_list_v1(values);
            error(result, "byte list contains a non-integer value");
            unsafe {
                dec_ref(values);
            }
        }
        for invalid in [-1, 256] {
            let values = array(vec![unsafe { reml_box_i64(1) }, unsafe {
                reml_box_i64(invalid)
            }]);
            let result = reml_runtime_std_text_bytes_from_list_v1(values);
            error(result, "byte list value is outside 0..=255");
            unsafe {
                dec_ref(values);
            }
        }
        let empty = reml_runtime_std_text_bytes_from_list_v1(std::ptr::null_mut());
        assert!(unsafe { reml_is_ctor_tag(empty, RESULT_TAG_OK) });
        let payload = unsafe { reml_adt_payload(empty) };
        assert_eq!(unsafe { reml_get_type_tag(payload) }, crate::REML_TAG_ARRAY);
        assert_eq!(unsafe { (*payload.cast::<crate::RemlArray>()).len }, 0);
        assert!(unsafe { net_bytes_from_value(payload) }.unwrap().is_empty());
        unsafe {
            dec_ref(empty);
        }
    }

    #[test]
    fn utf8_keeps_distinct_legacy_and_four_field_diagnostics_and_preserves_input_borrows() {
        let source = unsafe { runtime_string_to_abi("α🙂") };
        let bytes = crate::reml_runtime_std_text_utf8_encode_v1(source);
        let slice = crate::reml_runtime_std_text_utf8_encode_v1(source);
        let decoded = [
            reml_runtime_std_text_utf8_decode_v1(bytes),
            reml_std_text_bytes_decode_utf8_export(bytes),
        ];
        assert_eq!(reml_std_text_as_bytes_export(bytes), bytes);
        unsafe {
            reml_string_release(source);
            dec_ref(bytes);
        }
        assert_eq!(
            unsafe { net_bytes_from_value(slice) }.unwrap(),
            "α🙂".as_bytes()
        );
        unsafe {
            dec_ref(slice);
        }
        for result in decoded {
            assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
            assert_eq!(
                unsafe { net_string_from_value(reml_adt_payload(result)) }.as_deref(),
                Some("α🙂")
            );
            unsafe {
                dec_ref(result);
            }
        }
        let invalid = unsafe { crate::net_box_bytes(&[b'A', 0xff]) };
        let canonical = reml_runtime_std_text_utf8_decode_v1(invalid);
        let legacy = reml_std_text_bytes_decode_utf8_export(invalid);
        unsafe {
            dec_ref(invalid);
        }
        assert!(unsafe { reml_is_ctor_tag(canonical, RESULT_TAG_ERR) });
        let error = unsafe { reml_adt_payload(canonical) };
        assert_eq!(
            unsafe { (*error.cast::<crate::RemlRecord>()).field_count },
            4
        );
        assert!(unsafe { reml_is_ctor_tag(net_field_ptr(error, 0), 0) });
        assert_eq!(unsafe { reml_unbox_i64(net_field_ptr(error, 2)) }, 1);
        assert_eq!(
            unsafe { net_string_from_value(net_field_ptr(error, 3)) }.as_deref(),
            Some("std.text.utf8.decode")
        );
        assert!(unsafe { reml_is_ctor_tag(legacy, RESULT_TAG_ERR) });
        let diagnostic = unsafe { reml_adt_payload(legacy) };
        assert_eq!(
            unsafe { (*diagnostic.cast::<crate::RemlRecord>()).field_count },
            2
        );
        assert_eq!(
            unsafe { net_string_from_value(net_field_ptr(diagnostic, 0)) }.as_deref(),
            Some("text.unicode.invalid_utf8")
        );
        unsafe {
            dec_ref(canonical);
            dec_ref(legacy);
        }
        let wrong = unsafe { reml_box_i64(42) };
        let canonical = reml_runtime_std_text_utf8_decode_v1(wrong);
        let legacy = reml_std_text_bytes_decode_utf8_export(wrong);
        assert!(unsafe { reml_is_ctor_tag(canonical, RESULT_TAG_ERR) });
        assert!(unsafe { reml_is_ctor_tag(legacy, RESULT_TAG_ERR) });
        let diagnostic = unsafe { reml_adt_payload(legacy) };
        assert_eq!(
            unsafe { net_string_from_value(net_field_ptr(diagnostic, 0)) }.as_deref(),
            Some("text.unicode.invalid_bytes")
        );
        unsafe {
            dec_ref(canonical);
            dec_ref(legacy);
            dec_ref(wrong);
        }
        let empty = reml_runtime_std_text_utf8_decode_v1(std::ptr::null_mut());
        assert!(unsafe { reml_is_ctor_tag(empty, RESULT_TAG_OK) });
        unsafe {
            dec_ref(empty);
        }
    }

    #[test]
    fn builder_checks_mutable_borrows_and_finished_state_and_returns_independent_values() {
        let left = unsafe { runtime_string_to_abi("Re") };
        let right = unsafe { runtime_string_to_abi("ml🙂") };
        let appended = reml_runtime_std_text_append_v1(left, right);
        let builder = reml_runtime_std_text_builder_new_v1();
        assert_eq!(
            unsafe { reml_get_type_tag(builder) },
            crate::REML_TAG_FOREIGN_OWNER
        );
        unsafe {
            inc_ref(builder);
        }
        assert!(reml_runtime_std_text_builder_push_str_v1(builder, left).is_null());
        unsafe {
            dec_ref(builder);
        }
        assert!(reml_runtime_std_text_builder_push_str_v1(builder, right).is_null());
        unsafe {
            reml_string_release(left);
            reml_string_release(right);
        }
        let finished = reml_runtime_std_text_builder_finish_v1(builder);
        assert!(reml_runtime_std_text_builder_push_str_v1(builder, abi("ignored")).is_null());
        assert!(reml_runtime_std_text_builder_finish_v1(builder)
            .data
            .is_null());
        unsafe {
            dec_ref(builder);
        }
        for output in [appended, finished] {
            assert_eq!(unsafe { runtime_string_from_abi(output) }, "Reml🙂");
            assert_eq!(reml_runtime_std_text_byte_len_v1(output), 8);
            unsafe {
                reml_string_release(output);
            }
        }
        let wrong = unsafe { reml_box_i64(0) };
        for builder in [std::ptr::null_mut(), wrong] {
            assert!(reml_runtime_std_text_builder_push_str_v1(builder, abi("x")).is_null());
            assert!(reml_runtime_std_text_builder_finish_v1(builder)
                .data
                .is_null());
        }
        unsafe {
            dec_ref(wrong);
        }
        assert_eq!(
            reml_runtime_std_text_byte_len_v1(crate::parse::ffi::reml_string_t {
                data: std::ptr::null(),
                length: -1
            }),
            0
        );
    }
}

unsafe extern "C" {
    fn reml_option_some(value: *mut c_void) -> *mut c_void;
    fn reml_panic_raise(message: *const u8, length: i64);
}

unsafe fn byte_at(bytes: *mut c_void, index: i64) -> Option<i64> {
    let index = usize::try_from(index).ok()?;
    unsafe { read_bytes(bytes, |byte| byte(index)) }.map(i64::from)
}

#[export_name = "reml_std_text_bytes_len_v1"]
pub unsafe extern "C" fn text_bytes_len(bytes: *mut c_void) -> i64 {
    unsafe { bytes_len(bytes) }
}

#[export_name = "reml_std_text_bytes_get_v1"]
pub unsafe extern "C" fn text_bytes_get(bytes: *mut c_void, index: i64) -> *mut c_void {
    unsafe {
        byte_at(bytes, index).map_or(std::ptr::null_mut(), |byte| {
            reml_option_some(crate::reml_box_i64(byte))
        })
    }
}

#[export_name = "reml_std_text_bytes_at_v1"]
pub unsafe extern "C" fn text_bytes_at(bytes: *mut c_void, index: i64) -> i64 {
    unsafe { byte_at(bytes, index) }.unwrap_or_else(|| {
        let message = value_reads::BYTES_AT_PANIC;
        reml_panic_raise(message.as_ptr(), message.len() as i64);
        0
    })
}

/// `endian` の `Big` は 0、`Little` は 1。1バイトの値では使わない。
unsafe fn binary_number(
    number: BinaryNumber,
    bytes: *mut c_void,
    at: i64,
    endian: *mut c_void,
) -> *mut c_void {
    unsafe {
        let little = !endian.is_null() && crate::reml_is_ctor_tag(endian, 1);
        let value = read_bytes(bytes, |byte| number.read(at, little, byte));
        value.map_or(std::ptr::null_mut(), |value| {
            reml_option_some(match value {
                Number::Int(value) => crate::reml_box_i64(value),
                Number::UInt(value) => crate::reml_box_u64(value),
                Number::Float(value) => crate::reml_box_float(value),
            })
        })
    }
}

#[export_name = "reml_std_encode_binary_read_i8_v1"]
pub unsafe extern "C" fn binary_read_i8(bytes: *mut c_void, at: i64) -> *mut c_void {
    unsafe { binary_number(BinaryNumber::I8, bytes, at, std::ptr::null_mut()) }
}

macro_rules! binary_numbers {
    ($($symbol:literal $name:ident => $number:ident;)+) => {
        $(
            #[export_name = $symbol]
            pub unsafe extern "C" fn $name(
                bytes: *mut c_void,
                at: i64,
                endian: *mut c_void,
            ) -> *mut c_void {
                unsafe { binary_number(BinaryNumber::$number, bytes, at, endian) }
            }
        )+
    };
}

binary_numbers! {
    "reml_std_encode_binary_read_u16_v1" binary_read_u16 => U16;
    "reml_std_encode_binary_read_i16_v1" binary_read_i16 => I16;
    "reml_std_encode_binary_read_u32_v1" binary_read_u32 => U32;
    "reml_std_encode_binary_read_i32_v1" binary_read_i32 => I32;
    "reml_std_encode_binary_read_u64_v1" binary_read_u64 => U64;
    "reml_std_encode_binary_read_i64_v1" binary_read_i64 => I64;
    "reml_std_encode_binary_read_f32_v1" binary_read_f32 => F32;
    "reml_std_encode_binary_read_f64_v1" binary_read_f64 => F64;
}
