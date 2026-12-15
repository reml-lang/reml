//! 文字列の位置変換を公開ABIのレコードと `Result` で受け渡す。

use crate::native_value_access::p50_record_field;
use crate::parse::ffi::reml_string_t;
use crate::{
    dec_ref, ok_result, reml_adt_new, reml_box_u64, reml_get_type_tag, reml_is_ctor_tag,
    reml_record_from, reml_result_err_payload, reml_unbox_i64, runtime_box_string,
    runtime_string_from_abi, REML_TAG_INT,
};
use reml_text_core::position::{
    self, DisplayColumnBias, GraphemeRange, TextPositionError, Utf16Range, Utf8ByteRange,
};
use std::ffi::c_void;

#[no_mangle]
pub extern "C" fn reml_std_text_slice_by_byte_checked_v2(
    text: reml_string_t,
    range: *mut c_void,
) -> *mut c_void {
    let Some((start_byte, end_byte)) = range_field(range, 1).zip(range_field(range, 0)) else {
        return error_result(TextPositionError::OutOfBounds(0));
    };
    let input = crate::abi::AbiStrInput::new(text.data, text.length);
    let Ok(text) = (unsafe { input.decode_utf8() }) else {
        return error_result(TextPositionError::OutOfBounds(0));
    };
    match position::slice_by_utf8_bytes(
        text,
        Utf8ByteRange {
            start_byte,
            end_byte,
        },
    ) {
        Ok(value) => ok_result(unsafe { runtime_box_string(value) }),
        Err(error) => error_result(error),
    }
}

#[no_mangle]
pub extern "C" fn reml_std_text_slice_from_byte_checked_v2(
    text: reml_string_t,
    start: u64,
) -> *mut c_void {
    let input = crate::abi::AbiStrInput::new(text.data, text.length);
    let Ok(text) = (unsafe { input.decode_utf8() }) else {
        return error_result(TextPositionError::OutOfBounds(0));
    };
    match position::slice_from_utf8_byte(text, start) {
        Ok(value) => ok_result(unsafe { runtime_box_string(value) }),
        Err(error) => error_result(error),
    }
}

#[no_mangle]
pub extern "C" fn reml_std_text_unicode_utf16_range_to_utf8_bytes_v1(
    text: reml_string_t,
    range: *mut c_void,
) -> *mut c_void {
    run_range(text, range, |text, start_utf16, end_utf16| {
        position::utf16_range_to_utf8_bytes(
            text,
            Utf16Range {
                start_utf16,
                end_utf16,
            },
        )
        .map(|range| (range.start_byte, range.end_byte))
    })
}

#[no_mangle]
pub extern "C" fn reml_std_text_unicode_utf8_bytes_to_utf16_range_v1(
    text: reml_string_t,
    range: *mut c_void,
) -> *mut c_void {
    run_range(text, range, |text, start_byte, end_byte| {
        position::utf8_bytes_to_utf16_range(
            text,
            Utf8ByteRange {
                start_byte,
                end_byte,
            },
        )
        .map(|range| (range.start_utf16, range.end_utf16))
    })
}

#[no_mangle]
pub extern "C" fn reml_std_text_unicode_utf8_bytes_to_grapheme_range_v1(
    text: reml_string_t,
    range: *mut c_void,
) -> *mut c_void {
    run_range(text, range, |text, start_byte, end_byte| {
        position::utf8_bytes_to_grapheme_range(
            text,
            Utf8ByteRange {
                start_byte,
                end_byte,
            },
        )
        .map(|range| (range.start_grapheme, range.end_grapheme))
    })
}

#[no_mangle]
pub extern "C" fn reml_std_text_unicode_grapheme_range_to_utf8_bytes_v1(
    text: reml_string_t,
    range: *mut c_void,
) -> *mut c_void {
    run_range(text, range, |text, start_grapheme, end_grapheme| {
        position::grapheme_range_to_utf8_bytes(
            text,
            GraphemeRange {
                start_grapheme,
                end_grapheme,
            },
        )
        .map(|range| (range.start_byte, range.end_byte))
    })
}

#[no_mangle]
pub extern "C" fn reml_std_text_unicode_expand_utf8_byte_range_to_grapheme_boundaries_v1(
    text: reml_string_t,
    range: *mut c_void,
) -> *mut c_void {
    run_range(text, range, |text, start_byte, end_byte| {
        position::expand_utf8_byte_range_to_grapheme_boundaries(
            text,
            Utf8ByteRange {
                start_byte,
                end_byte,
            },
        )
        .map(|range| (range.start_byte, range.end_byte))
    })
}

#[no_mangle]
pub extern "C" fn reml_std_text_unicode_display_column_to_utf8_byte_v1(
    text: reml_string_t,
    column: u64,
    bias: *mut c_void,
) -> *mut c_void {
    let bias = if unsafe { reml_is_ctor_tag(bias, 0) } {
        DisplayColumnBias::Before
    } else if unsafe { reml_is_ctor_tag(bias, 1) } {
        DisplayColumnBias::After
    } else {
        return error_result(TextPositionError::OutOfBounds(column));
    };
    let text = unsafe { runtime_string_from_abi(text) };
    match position::display_column_to_utf8_byte(&text, column, bias) {
        Ok(byte) => ok_result(unsafe { reml_box_u64(byte) }),
        Err(error) => error_result(error),
    }
}

fn run_range(
    text: reml_string_t,
    range: *mut c_void,
    convert: impl FnOnce(&str, u64, u64) -> Result<(u64, u64), TextPositionError>,
) -> *mut c_void {
    let Some((start, end)) = range_field(range, 1).zip(range_field(range, 0)) else {
        return error_result(TextPositionError::OutOfBounds(0));
    };
    let text = unsafe { runtime_string_from_abi(text) };
    match convert(&text, start, end) {
        Ok((start, end)) => {
            let fields = unsafe { [reml_box_u64(end), reml_box_u64(start)] };
            ok_result(record(fields))
        }
        Err(error) => error_result(error),
    }
}

fn range_field(range: *mut c_void, index: usize) -> Option<u64> {
    let field = p50_record_field(range, index, 2)?;
    if field.is_null() || unsafe { reml_get_type_tag(field) } != REML_TAG_INT {
        return None;
    }
    Some(unsafe { reml_unbox_i64(field) } as u64)
}

fn error_result(error: TextPositionError) -> *mut c_void {
    let (_, tag, offset) = error.parts();
    let fields = unsafe {
        [
            reml_adt_new(tag, std::ptr::null_mut()),
            reml_box_u64(offset),
        ]
    };
    unsafe { reml_result_err_payload(record(fields)) }
}

fn record(mut fields: [*mut c_void; 2]) -> *mut c_void {
    let record = unsafe { reml_record_from(2, fields.as_mut_ptr()) };
    for field in fields {
        unsafe { dec_ref(field) };
    }
    record
}
