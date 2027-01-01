//! std.encode のハンドル管理、バッファ所有権と C ABI。

use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Mutex, PoisonError};

#[path = "../../libraries/std/encode/src/mod.rs"]
mod values;
pub use values::*;

#[cfg(not(target_family = "wasm"))]
mod csv_reader;
#[cfg(not(target_family = "wasm"))]
mod stream;

enum CodecHandle {
    Csv(Mutex<CsvReader>),
    #[cfg(not(target_family = "wasm"))]
    NativeCsv(std::sync::Arc<csv_reader::NativeCsvReader>),
    JsonDecoder {
        _state: JsonDecoder,
    },
    JsonEncoder {
        _state: JsonEncoder,
    },
}

extern "C" fn drop_codec_handle(payload: *mut c_void) {
    drop(unsafe { Box::from_raw(payload.cast::<CodecHandle>()) });
}

/// 参照数を持つ所有者に入れる。`Result` やレコードへ入れても、最後の参照で一度だけ解放される。
fn codec_handle(value: CodecHandle) -> *mut c_void {
    let payload = Box::into_raw(Box::new(value));
    unsafe { crate::reml_foreign_owner_new(payload.cast(), drop_codec_handle as *mut c_void) }
}

/// ほかの種類の値なら `None` を返す。戻り値は `value` の参照がある間だけ有効。
unsafe fn codec_ref<'a>(value: *mut c_void) -> Option<&'a CodecHandle> {
    unsafe {
        crate::reml_foreign_owner_payload_for(value, drop_codec_handle as *mut c_void)
            .cast::<CodecHandle>()
            .as_ref()
    }
}

unsafe fn release_codec(value: *mut c_void, expected: impl FnOnce(&CodecHandle) -> bool) -> bool {
    let matches = unsafe { codec_ref(value) }.is_some_and(expected);
    if matches {
        unsafe { crate::dec_ref(value) };
    }
    matches
}

unsafe fn error_payload(error: &CodecError) -> *mut c_void {
    let code = unsafe { crate::runtime_box_string(error.code) };
    let message = unsafe { crate::runtime_box_string(&error.message) };
    unsafe { crate::runtime_owned_record(vec![code, message]) }
}

unsafe fn result_payload<T>(
    result: Result<T, CodecError>,
    ok: impl FnOnce(T) -> *mut c_void,
) -> *mut c_void {
    match result {
        Ok(value) => unsafe { crate::reml_result_ok_payload(ok(value)) },
        Err(error) => unsafe { crate::reml_result_err_payload(error_payload(&error)) },
    }
}

unsafe fn panic_result() -> *mut c_void {
    unsafe {
        crate::reml_result_err_payload(error_payload(&CodecError::new(
            "std.encode.panic",
            "codec boundary panic",
        )))
    }
}

unsafe fn base64_options(value: *mut c_void) -> Result<Base64Options, CodecError> {
    if value.is_null() {
        return Ok(Base64Options::default());
    }
    let alphabet = unsafe { crate::config_string_from_value(crate::net_field_ptr(value, 0)) }
        .map_err(|_| CodecError::new("std.encode.base64.invalid_options", "alphabet must be Text"))?
        .unwrap_or_else(|| "standard".into());
    let alphabet = match alphabet.as_str() {
        "standard" => Base64Alphabet::Standard,
        "url_safe" | "url-safe" => Base64Alphabet::UrlSafe,
        _ => {
            return Err(CodecError::new(
                "std.encode.base64.invalid_options",
                "unknown base64 alphabet",
            ))
        }
    };
    let padding = unsafe { crate::config_bool_from_value(crate::net_field_ptr(value, 1)) }
        .map_err(|_| {
            CodecError::new("std.encode.base64.invalid_options", "padding must be Bool")
        })?;
    let ignore_whitespace =
        unsafe { crate::config_bool_from_value(crate::net_field_ptr(value, 2)) }.map_err(|_| {
            CodecError::new(
                "std.encode.base64.invalid_options",
                "ignore_whitespace must be Bool",
            )
        })?;
    let limit =
        unsafe { crate::config_i64_from_value(crate::net_field_ptr(value, 3)) }.map_err(|_| {
            CodecError::new(
                "std.encode.base64.invalid_options",
                "max_decoded_bytes must be Int",
            )
        })?;
    let max_decoded_bytes = usize::try_from(limit)
        .ok()
        .filter(|limit| *limit > 0)
        .ok_or_else(|| {
            CodecError::new(
                "std.encode.base64.invalid_limit",
                "decoded byte limit must be positive",
            )
        })?;
    Ok(Base64Options {
        alphabet,
        padding,
        ignore_whitespace,
        max_decoded_bytes,
    })
}

unsafe fn csv_options(value: *mut c_void) -> Result<CsvOptions, CodecError> {
    if value.is_null() {
        return Ok(CsvOptions::default());
    }
    let one_ascii = |value: *mut c_void, name: &'static str| unsafe {
        crate::config_string_from_value(value)
            .map_err(|_| {
                CodecError::new(
                    "std.encode.csv.invalid_options",
                    format!("{name} must be Text"),
                )
            })?
            .and_then(|text| (text.len() == 1 && text.is_ascii()).then(|| text.as_bytes()[0]))
            .ok_or_else(|| {
                CodecError::new(
                    "std.encode.csv.invalid_options",
                    format!("{name} must be one ASCII byte"),
                )
            })
    };
    let positive = |value: *mut c_void, name: &'static str| unsafe {
        usize::try_from(crate::config_i64_from_value(value).map_err(|_| {
            CodecError::new(
                "std.encode.csv.invalid_options",
                format!("{name} must be Int"),
            )
        })?)
        .ok()
        .filter(|value| *value > 0)
        .ok_or_else(|| {
            CodecError::new(
                "std.encode.csv.invalid_options",
                format!("{name} must be positive"),
            )
        })
    };
    CsvOptions {
        delimiter: one_ascii(crate::net_field_ptr(value, 0), "delimiter")?,
        quote: one_ascii(crate::net_field_ptr(value, 1), "quote")?,
        allow_crlf: crate::config_bool_from_value(crate::net_field_ptr(value, 2)).map_err(
            |_| CodecError::new("std.encode.csv.invalid_options", "allow_crlf must be Bool"),
        )?,
        max_record_bytes: positive(crate::net_field_ptr(value, 3), "max_record_bytes")?,
        max_field_bytes: positive(crate::net_field_ptr(value, 4), "max_field_bytes")?,
        max_fields: positive(crate::net_field_ptr(value, 5), "max_fields")?,
    }
    .validate()
    .map_err(Into::into)
}

unsafe fn json_decode_options(value: *mut c_void) -> Result<JsonDecodeOptions, CodecError> {
    if value.is_null() {
        return Ok(JsonDecodeOptions::default());
    }
    let positive = |value: *mut c_void, name: &'static str| unsafe {
        usize::try_from(crate::config_i64_from_value(value).map_err(|_| {
            CodecError::new(
                "std.encode.json.invalid_options",
                format!("{name} must be Int"),
            )
        })?)
        .ok()
        .filter(|value| *value > 0)
        .ok_or_else(|| {
            CodecError::new(
                "std.encode.json.invalid_options",
                format!("{name} must be positive"),
            )
        })
    };
    let options = JsonDecodeOptions {
        max_input_bytes: positive(crate::net_field_ptr(value, 0), "max_input_bytes")?,
        max_depth: positive(crate::net_field_ptr(value, 1), "max_depth")?,
        reject_duplicate_keys: crate::config_bool_from_value(crate::net_field_ptr(value, 2))
            .map_err(|_| {
                CodecError::new(
                    "std.encode.json.invalid_options",
                    "reject_duplicate_keys must be Bool",
                )
            })?,
    };
    validate_json_decode_options(options)?;
    Ok(options)
}

unsafe fn json_write_options(value: *mut c_void) -> Result<JsonWriteOptions, CodecError> {
    if value.is_null() {
        return Ok(JsonWriteOptions::default());
    }
    let max_output_bytes = usize::try_from(
        crate::config_i64_from_value(crate::net_field_ptr(value, 2)).map_err(|_| {
            CodecError::new(
                "std.encode.json.invalid_options",
                "max_output_bytes must be Int",
            )
        })?,
    )
    .ok()
    .filter(|value| *value > 0)
    .ok_or_else(|| {
        CodecError::new(
            "std.encode.json.invalid_options",
            "max_output_bytes must be positive",
        )
    })?;
    Ok(JsonWriteOptions {
        pretty: crate::config_bool_from_value(crate::net_field_ptr(value, 0)).map_err(|_| {
            CodecError::new("std.encode.json.invalid_options", "pretty must be Bool")
        })?,
        sort_keys: crate::config_bool_from_value(crate::net_field_ptr(value, 1)).map_err(|_| {
            CodecError::new("std.encode.json.invalid_options", "sort_keys must be Bool")
        })?,
        max_output_bytes,
    })
}

unsafe fn json_limits(value: *mut c_void) -> Result<JsonLimits, CodecError> {
    if value.is_null() {
        return Ok(JsonLimits::default());
    }
    let positive = |value: *mut c_void, name: &'static str| unsafe {
        usize::try_from(crate::config_i64_from_value(value).map_err(|_| {
            CodecError::new(
                "std.encode.json.invalid_limits",
                format!("{name} must be Int"),
            )
        })?)
        .ok()
        .filter(|value| *value > 0)
        .ok_or_else(|| {
            CodecError::new(
                "std.encode.json.invalid_limits",
                format!("{name} must be positive"),
            )
        })
    };
    let limits = JsonLimits {
        max_depth: positive(crate::net_field_ptr(value, 0), "max_depth")?,
        max_input_bytes: positive(crate::net_field_ptr(value, 1), "max_input_bytes")?,
    };
    json_options_from_limits(limits)?;
    Ok(limits)
}

fn letter_case_from_value(value: *mut c_void) -> Result<LetterCase, CodecError> {
    if value.is_null() || unsafe { crate::reml_is_ctor_tag(value, 0) } {
        Ok(LetterCase::Lower)
    } else if unsafe { crate::reml_is_ctor_tag(value, 1) } {
        Ok(LetterCase::Upper)
    } else {
        Err(CodecError::new(
            "std.encode.hex.invalid_case",
            "invalid LetterCase value",
        ))
    }
}

unsafe fn abi_bytes(value: crate::parse::ffi::reml_string_t) -> Result<Vec<u8>, CodecError> {
    let length = usize::try_from(value.length).map_err(|_| {
        CodecError::new(
            "std.encode.invalid_length",
            "input length must be non-negative",
        )
    })?;
    if length == 0 {
        return Ok(Vec::new());
    }
    if value.data.is_null() {
        return Err(CodecError::new(
            "std.encode.null_input",
            "non-empty input must not have a null data pointer",
        ));
    }
    Ok(unsafe { std::slice::from_raw_parts(value.data, length) }.to_vec())
}

#[export_name = "reml_std_encode_base64_decode_v1"]
pub extern "C" fn base64_decode_v1(
    text: crate::parse::ffi::reml_string_t,
    options: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let result = base64_options(options).and_then(|options| {
            let text = abi_bytes(text)?;
            let text = std::str::from_utf8(&text).map_err(|_| {
                CodecError::new(
                    "std.encode.base64.invalid_input",
                    "input must be UTF-8 Text",
                )
            })?;
            base64_decode(text, options)
        });
        result_payload(result, |bytes| crate::net_box_bytes(&bytes))
    }))
    .unwrap_or_else(|_| unsafe { panic_result() })
}

#[export_name = "reml_std_encode_base64_encode_v1"]
pub extern "C" fn base64_encode_v1(
    bytes: *mut c_void,
    options: *mut c_void,
) -> crate::parse::ffi::reml_string_t {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        // The public encoding signature has no failure envelope. The panic boundary returns an empty string
        // only for malformed typed ABI records and reads valid options as supplied.
        let options = base64_options(options).unwrap_or_default();
        let bytes = crate::net_bytes_from_value(bytes).unwrap_or_default();
        crate::runtime_string_to_abi(&base64_encode(&bytes, options))
    }))
    .unwrap_or(crate::parse::ffi::reml_string_t {
        data: std::ptr::null(),
        length: 0,
    })
}

#[export_name = "reml_std_encode_csv_reader_v1"]
pub extern "C" fn csv_reader_v1(reader: *mut c_void, options: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Ok(bytes) = crate::net_bytes_from_value(reader) else {
            return std::ptr::null_mut();
        };
        let Ok(options) = csv_options(options) else {
            return std::ptr::null_mut();
        };
        match CsvReader::new(bytes, options) {
            Ok(reader) => codec_handle(CodecHandle::Csv(Mutex::new(reader))),
            Err(_) => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_std_encode_csv_read_record_v1"]
pub extern "C" fn csv_read_record_v1(reader: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let result = match codec_ref(reader) {
            Some(CodecHandle::Csv(reader)) => reader
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .read_record()
                .map_err(Into::into),
            _ => Err(CodecError::new(
                "std.encode.csv.invalid_reader",
                "value is not a CSV reader",
            )),
        };
        result_payload(result, |record| match record {
            None => crate::reml_adt_new(0, std::ptr::null_mut()),
            Some(fields) => {
                let values = fields
                    .into_iter()
                    .map(|field| crate::runtime_box_string(&field))
                    .collect();
                let list = crate::runtime_owned_list(values);
                crate::reml_adt_new(1, list)
            }
        })
    }))
    .unwrap_or_else(|_| unsafe { panic_result() })
}

#[export_name = "reml_std_encode_hex_decode_v1"]
pub extern "C" fn hex_decode_v1(text: crate::parse::ffi::reml_string_t) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let result = abi_bytes(text).and_then(|text| {
            let text = std::str::from_utf8(&text).map_err(|_| {
                CodecError::new("std.encode.hex.invalid_input", "input must be UTF-8 Text")
            })?;
            hex_decode(text)
        });
        result_payload(result, |bytes| crate::net_box_bytes(&bytes))
    }))
    .unwrap_or_else(|_| unsafe { panic_result() })
}

#[export_name = "reml_std_encode_hex_encode_v1"]
pub extern "C" fn hex_encode_v1(
    bytes: *mut c_void,
    case: *mut c_void,
) -> crate::parse::ffi::reml_string_t {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let bytes = crate::net_bytes_from_value(bytes).unwrap_or_default();
        let case = letter_case_from_value(case).unwrap_or_default();
        crate::runtime_string_to_abi(&hex_encode(&bytes, case))
    }))
    .unwrap_or(crate::parse::ffi::reml_string_t {
        data: std::ptr::null(),
        length: 0,
    })
}

#[export_name = "reml_std_encode_json_decode_v1"]
pub extern "C" fn json_decode_v1(
    text: crate::parse::ffi::reml_string_t,
    options: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let result = json_decode_options(options).and_then(|options| {
            let text = abi_bytes(text)?;
            let text = std::str::from_utf8(&text).map_err(|_| {
                CodecError::new("std.encode.json.invalid_input", "input must be UTF-8 Text")
            })?;
            json_decode(text, options)
        });
        result_payload(result, crate::runtime_json_value)
    }))
    .unwrap_or_else(|_| unsafe { panic_result() })
}

#[export_name = "reml_std_encode_json_decoder_v1"]
pub extern "C" fn json_decoder_v1(options: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        match json_decode_options(options).and_then(JsonDecoder::new) {
            Ok(decoder) => codec_handle(CodecHandle::JsonDecoder { _state: decoder }),
            Err(_) => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_std_encode_json_encode_v1"]
pub extern "C" fn json_encode_v1(value: *mut c_void, options: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let result = json_write_options(options).and_then(|options| {
            let value = crate::runtime_json_from_value(value).ok_or_else(|| {
                CodecError::new(
                    "std.encode.json.invalid_value",
                    "typed Json pilot requires a Json value",
                )
            })?;
            json_encode(value, options)
        });
        result_payload(result, |text| crate::runtime_box_string(&text))
    }))
    .unwrap_or_else(|_| unsafe { panic_result() })
}

#[export_name = "reml_std_encode_json_stringify_v1"]
pub extern "C" fn json_stringify_v1(value: *mut c_void) -> crate::parse::ffi::reml_string_t {
    let empty = || crate::parse::ffi::reml_string_t {
        data: std::ptr::null(),
        length: 0,
    };
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let json = if value.is_null() {
            None
        } else {
            match crate::runtime_json_from_value(value) {
                Some(value) => Some(value),
                None => return empty(),
            }
        };
        let text = crate::data::json::Json::stringify(json);
        crate::runtime_string_to_abi(&text)
    }))
    .unwrap_or_else(|_| empty())
}

#[export_name = "reml_std_encode_json_encoder_v1"]
pub extern "C" fn json_encoder_v1(options: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        match json_write_options(options).and_then(JsonEncoder::new) {
            Ok(encoder) => codec_handle(CodecHandle::JsonEncoder { _state: encoder }),
            Err(_) => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_std_encode_json_parse_v1"]
pub extern "C" fn json_parse_v1(
    text: crate::parse::ffi::reml_string_t,
    limits: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let result = json_limits(limits).and_then(|limits| {
            let text = abi_bytes(text)?;
            let text = std::str::from_utf8(&text).map_err(|_| {
                CodecError::new("std.encode.json.invalid_input", "input must be UTF-8 Text")
            })?;
            json_parse(text, limits)
        });
        result_payload(result, crate::runtime_json_value)
    }))
    .unwrap_or_else(|_| unsafe { panic_result() })
}

#[export_name = "reml_std_encode_codec_value_release_v1"]
pub extern "C" fn codec_value_release_v1(value: *mut c_void) -> bool {
    unsafe { release_codec(value, |_| true) }
}

#[export_name = "reml_std_encode_csv_reader_release_v1"]
pub extern "C" fn csv_reader_release_v1(value: *mut c_void) -> bool {
    unsafe {
        release_codec(value, |handle| match handle {
            CodecHandle::Csv(_) => true,
            #[cfg(not(target_family = "wasm"))]
            CodecHandle::NativeCsv(_) => true,
            _ => false,
        })
    }
}

#[export_name = "reml_std_encode_json_decoder_release_v1"]
pub extern "C" fn json_decoder_release_v1(value: *mut c_void) -> bool {
    unsafe {
        release_codec(value, |handle| {
            matches!(handle, CodecHandle::JsonDecoder { .. })
        })
    }
}

#[export_name = "reml_std_encode_json_encoder_release_v1"]
pub extern "C" fn json_encoder_release_v1(value: *mut c_void) -> bool {
    unsafe {
        release_codec(value, |handle| {
            matches!(handle, CodecHandle::JsonEncoder { .. })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_stringify_ffi_maps_none_and_borrowed_json_to_owned_text() {
        let none = json_stringify_v1(std::ptr::null_mut());
        assert_eq!(unsafe { abi_bytes(none).unwrap() }, b"null");
        unsafe { crate::reml_string_release(none) };

        let value = crate::data::json::Json::array([
            crate::data::json::Json::integer(2),
            crate::data::json::Json::string("x"),
        ]);
        let raw = crate::runtime_json_value(value);
        let text = json_stringify_v1(raw);
        assert_eq!(unsafe { abi_bytes(text).unwrap() }, br#"[2,"x"]"#);
        unsafe {
            crate::reml_string_release(text);
            crate::dec_ref(raw);
        }
    }

    #[test]
    fn codec_owners_are_counted_and_reject_other_kinds() {
        let foreign = unsafe { crate::reml_box_i64(1) };
        let result = csv_read_record_v1(foreign);
        assert!(!result.is_null());
        assert!(!codec_value_release_v1(foreign));
        unsafe {
            crate::dec_ref(result);
            crate::dec_ref(foreign);
        }

        let decoder = json_decoder_v1(std::ptr::null_mut());
        assert!(!decoder.is_null());
        let result = csv_read_record_v1(decoder);
        assert!(!result.is_null());
        unsafe { crate::dec_ref(result) };
        assert!(!csv_reader_release_v1(decoder));
        assert!(!json_encoder_release_v1(decoder));
        // 解放を一つ余分な参照で受け止めると、値はまだ使える。
        unsafe { crate::inc_ref(decoder) };
        assert!(json_decoder_release_v1(decoder));
        assert!(unsafe { codec_ref(decoder) }.is_some());
        assert!(json_decoder_release_v1(decoder));

        let encoder = json_encoder_v1(std::ptr::null_mut());
        assert!(!encoder.is_null());
        assert!(!json_decoder_release_v1(encoder));
        assert!(json_encoder_release_v1(encoder));
    }
}
