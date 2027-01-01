//! `std.io.csv.write_record`、`std.io.json.read`、`std.io.json.write` のC ABI。
//!
//! `callback` は、型検査が選んだ `Reader.read` か `Writer.write` を呼ぶクロージャ。

use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::null_mut;

use super::{
    csv_options, csv_record, json_decode_options, json_encode, json_read, json_write_options,
    panic_result, result_payload, validate_json_decode_options, CodecError,
};
use crate::callback::{panicked, propagating};
use crate::stdlib::io::read_chunk::take_error_message;
use crate::{
    dec_ref, net_box_bytes, net_bytes_from_value, net_string_from_value, reml_adt_payload,
    reml_is_ctor_tag, runtime_iter_values_from_input, runtime_json_from_value, runtime_json_value,
    RESULT_TAG_ERR,
};

type Value = *mut c_void;

const READ_CHUNK_BYTES: usize = 64 * 1024;

unsafe extern "C" {
    fn reml_std_io_stream_read_v2(reader: Value, max_bytes: i64, callback: Value) -> Value;
    fn reml_std_io_stream_write_all_v1(writer: Value, bytes: Value, callback: Value) -> Value;
}

/// 操作を実行し、結果を返す。利用者の関数がパニックした場合は `null` を返し、呼び出し元が調べる。
fn respond<T>(
    operation: impl FnOnce() -> Result<T, CodecError>,
    ok: impl FnOnce(T) -> Value,
) -> Value {
    propagating(|| {
        catch_unwind(AssertUnwindSafe(|| {
            let result = operation();
            if panicked() {
                return null_mut();
            }
            unsafe { result_payload(result, ok) }
        }))
        .unwrap_or_else(|_| unsafe { panic_result() })
    })
}

/// `std.io.stream` の結果から成功値を取り出し、失敗なら `code` のエラーにする。
unsafe fn stream_result<T>(
    result: Value,
    code: &'static str,
    ok: impl FnOnce(Value) -> Result<T, CodecError>,
) -> Result<T, CodecError> {
    if result.is_null() {
        return Err(CodecError::new(code, "stream callback panicked"));
    }
    if unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) } {
        return Err(CodecError::new(code, unsafe { take_error_message(result) }));
    }
    let value = ok(unsafe { reml_adt_payload(result) });
    unsafe { dec_ref(result) };
    value
}

/// 変換し終えたバイト列をまとめて書く。
fn write_all(
    writer: Value,
    bytes: &[u8],
    callback: Value,
    code: &'static str,
) -> Result<(), CodecError> {
    unsafe {
        let bytes = net_box_bytes(bytes);
        let result = reml_std_io_stream_write_all_v1(writer, bytes, callback);
        dec_ref(bytes);
        stream_result(result, code, |_| Ok(()))
    }
}

#[export_name = "reml_std_encode_csv_write_record_v2"]
pub extern "C" fn csv_write_record_v2(
    writer: Value,
    fields: Value,
    options: Value,
    callback: Value,
) -> Value {
    respond(
        || {
            let invalid = || {
                CodecError::new(
                    "std.encode.csv.invalid_fields",
                    "fields must be an Iter<string>",
                )
            };
            let options = unsafe { csv_options(options) }?;
            let fields = unsafe { runtime_iter_values_from_input(fields) }.ok_or_else(invalid)?;
            let fields = fields
                .into_iter()
                .map(|field| unsafe { net_string_from_value(field) }.ok_or_else(invalid))
                .collect::<Result<Vec<_>, _>>()?;
            if panicked() {
                return Ok(());
            }
            let record = csv_record(&fields, options)?;
            write_all(writer, &record, callback, "std.encode.csv.write_failed")
        },
        |()| null_mut(),
    )
}

#[export_name = "reml_std_encode_json_read_v2"]
pub extern "C" fn json_read_v2(reader: Value, options: Value, callback: Value) -> Value {
    respond(
        || {
            let options = unsafe { json_decode_options(options) }?;
            validate_json_decode_options(options)?;
            // 上限を1バイト超えるまで読めば、上限を超えた入力だと分かる。
            let limit = options.max_input_bytes.saturating_add(1);
            let mut input = Vec::new();
            while input.len() < limit {
                let size = READ_CHUNK_BYTES.min(limit - input.len());
                let chunk = unsafe {
                    stream_result(
                        reml_std_io_stream_read_v2(reader, size as i64, callback),
                        "std.encode.json.read_failed",
                        |bytes| {
                            net_bytes_from_value(bytes).map_err(|message| {
                                CodecError::new("std.encode.json.read_failed", message)
                            })
                        },
                    )
                }?;
                if chunk.is_empty() {
                    break;
                }
                input.extend_from_slice(&chunk);
            }
            json_read(&input, options)
        },
        runtime_json_value,
    )
}

#[export_name = "reml_std_encode_json_write_v2"]
pub extern "C" fn json_write_v2(
    writer: Value,
    value: Value,
    options: Value,
    callback: Value,
) -> Value {
    respond(
        || {
            let options = unsafe { json_write_options(options) }?;
            let value = unsafe { runtime_json_from_value(value) }.ok_or_else(|| {
                CodecError::new("std.encode.json.invalid_value", "value must be Json")
            })?;
            let text = json_encode(value, options)?;
            write_all(
                writer,
                text.as_bytes(),
                callback,
                "std.encode.json.write_failed",
            )
        },
        |()| null_mut(),
    )
}
