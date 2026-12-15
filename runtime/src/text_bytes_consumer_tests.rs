//! Compares actual producer and UTF-8 consumer behavior for empty arrays and borrowed and owned outputs with the baseline.
use super::*;
use crate::{
    dec_ref, inc_ref, net_field_ptr, net_string_from_value, reml_adt_new, reml_adt_payload,
    reml_array_from, reml_box_i64, reml_record_from, reml_result_err_payload, reml_unbox_string,
    RemlArray, REML_TAG_STRING, RESULT_TAG_ERR, RESULT_TAG_OK,
};
mod before {
    use super::*;
    pub(super) extern "C" fn reml_runtime_std_text_bytes_from_list_v1(
        values: *mut c_void,
    ) -> *mut c_void {
        let mut bytes = Vec::new();
        for value in unsafe { runtime_collect_ptr_list(values) } {
            match native_byte_from_value(value) {
                Ok(byte) => bytes.push(byte),
                Err(error) => return error,
            }
        }
        unsafe { reml_result_ok_payload(runtime_box_bytes_array(&bytes)) }
    }
    pub(super) fn native_byte_from_value(value: *mut c_void) -> Result<u8, *mut c_void> {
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
    pub(super) extern "C" fn reml_runtime_std_text_utf8_decode_v1(
        bytes: *mut c_void,
    ) -> *mut c_void {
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
    pub(super) unsafe fn runtime_box_bytes_array(bytes: &[u8]) -> *mut c_void {
        let mut items = bytes
            .iter()
            .map(|byte| unsafe { reml_box_i64(i64::from(*byte)) })
            .collect::<Vec<_>>();
        unsafe {
            let array = reml_array_from(items.len() as i64, items.as_mut_ptr());
            for item in items {
                dec_ref(item);
            }
            array
        }
    }
    pub(super) unsafe fn net_bytes_from_value(value: *mut c_void) -> Result<Vec<u8>, String> {
        if value.is_null() {
            return Ok(Vec::new());
        }
        match unsafe { reml_get_type_tag(value) } {
            REML_TAG_STRING => {
                let raw = unsafe { reml_unbox_string(value) };
                if raw.data.is_null() || raw.length <= 0 {
                    Ok(Vec::new())
                } else {
                    let bytes =
                        unsafe { std::slice::from_raw_parts(raw.data, raw.length as usize) };
                    Ok(bytes.to_vec())
                }
            }
            11 => unsafe { decode_byte_array(value.cast()) },
            _ => Err("bytes must be String or Array<i64>".into()),
        }
    }
    pub(super) unsafe fn decode_byte_array(array: *mut RemlArray) -> Result<Vec<u8>, String> {
        if array.is_null() || unsafe { (*array).len } < 0 || unsafe { (*array).items }.is_null() {
            return Err("bytes array is invalid".into());
        }
        let len = unsafe { (*array).len as usize };
        let mut out = Vec::with_capacity(len);
        for index in 0..len {
            let item = unsafe { *(*array).items.add(index) };
            out.push(unsafe { decode_byte_item(item) }?);
        }
        Ok(out)
    }
    pub(super) unsafe fn decode_byte_item(item: *mut c_void) -> Result<u8, String> {
        if item.is_null() || unsafe { reml_get_type_tag(item) } != REML_TAG_INT {
            return Err("bytes array contains non-integer".into());
        }
        let byte = unsafe { reml_unbox_i64(item) };
        if !(0..=255).contains(&byte) {
            return Err("bytes array contains value out of range".into());
        }
        Ok(byte as u8)
    }
    pub(super) unsafe fn p50_text_unicode_error_result(
        kind_tag: i32,
        message: &str,
        offset: Option<usize>,
        phase: &str,
    ) -> *mut c_void {
        let kind = unsafe { reml_adt_new(kind_tag, std::ptr::null_mut()) };
        let message = unsafe { runtime_box_string(message) };
        let offset = offset
            .map(|value| unsafe { reml_box_i64(value.min(i64::MAX as usize) as i64) })
            .unwrap_or(std::ptr::null_mut());
        let phase = unsafe { runtime_box_string(phase) };
        let mut fields = [kind, message, offset, phase];
        let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
        for field in fields {
            if !field.is_null() {
                unsafe { dec_ref(field) };
            }
        }
        unsafe { reml_result_err_payload(record) }
    }
}
fn list(bytes: &[u8]) -> *mut c_void {
    let mut items: Vec<_> = bytes
        .iter()
        .map(|byte| unsafe { reml_box_i64(i64::from(*byte)) })
        .collect();
    let value = unsafe { reml_array_from(items.len() as i64, items.as_mut_ptr()) };
    for item in items {
        unsafe { dec_ref(item) };
    }
    value
}
fn snapshot(result: *mut c_void) -> (i64, Option<String>, Option<i64>, Option<String>) {
    let tag = unsafe { (*(result.cast::<i32>())) as i64 };
    let payload = unsafe { reml_adt_payload(result) };
    if tag == i64::from(RESULT_TAG_OK) {
        (tag, unsafe { net_string_from_value(payload) }, None, None)
    } else {
        assert_eq!(tag, i64::from(RESULT_TAG_ERR));
        let kind = net_field_ptr(payload, 0);
        (
            unsafe { *(kind.cast::<i32>()) } as i64,
            unsafe { net_string_from_value(net_field_ptr(payload, 1)) },
            (!net_field_ptr(payload, 2).is_null())
                .then(|| unsafe { reml_unbox_i64(net_field_ptr(payload, 2)) }),
            unsafe { net_string_from_value(net_field_ptr(payload, 3)) },
        )
    }
}
#[test]
fn utf8_consumer_accepts_empty_bytes_and_preserves_other_results() {
    for bytes in [
        vec![],
        b"a\0z".to_vec(),
        "あb".as_bytes().to_vec(),
        vec![0xff],
    ] {
        let mut outcomes = Vec::new();
        for new in [false, true] {
            let values = if bytes.is_empty() {
                std::ptr::null_mut()
            } else {
                list(&bytes)
            };
            let produced = if new {
                reml_runtime_std_text_bytes_from_list_v1(values)
            } else {
                before::reml_runtime_std_text_bytes_from_list_v1(values)
            };
            unsafe { dec_ref(values) };
            assert_eq!(unsafe { *(produced.cast::<i32>()) }, RESULT_TAG_OK);
            let payload = unsafe { reml_adt_payload(produced) };
            unsafe {
                inc_ref(payload);
                dec_ref(produced);
            }
            let result = if new {
                reml_runtime_std_text_utf8_decode_v1(payload)
            } else {
                before::reml_runtime_std_text_utf8_decode_v1(payload)
            };
            unsafe { dec_ref(payload) };
            let outcome = snapshot(result);
            outcomes.push(outcome);
            unsafe { dec_ref(result) };
        }
        if bytes.is_empty() {
            assert_eq!(
                outcomes[0],
                (
                    4,
                    Some("bytes array is invalid".into()),
                    None,
                    Some("std.text.utf8.decode".into()),
                )
            );
            assert_eq!(outcomes[1], (0, Some(String::new()), None, None));
            continue;
        }
        assert_eq!(outcomes[0], outcomes[1]);
        let expected = if bytes == [0xff] {
            (
                0,
                Some("byte sequence is not valid UTF-8".into()),
                Some(0),
                Some("std.text.utf8.decode".into()),
            )
        } else {
            (0, Some(String::from_utf8(bytes).unwrap()), None, None)
        };
        assert_eq!(outcomes[1], expected);
    }
    // NULLを使う空入力の既存のABIも確認する。
    for new in [false, true] {
        let result = if new {
            reml_runtime_std_text_utf8_decode_v1(std::ptr::null_mut())
        } else {
            before::reml_runtime_std_text_utf8_decode_v1(std::ptr::null_mut())
        };
        assert_eq!(snapshot(result), (0, Some(String::new()), None, None));
        unsafe { dec_ref(result) };
    }
}
