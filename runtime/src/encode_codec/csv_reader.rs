use std::ffi::c_void;
use std::io::BufReader;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::null_mut;
use std::sync::{Arc, Mutex};

use reml_runtime_core::csv::{CsvError, CsvReadMode, CsvReader};

use super::{codec_handle, csv_options, CodecHandle};
use crate::abi::{with_abi_handle_ref, AbiHandleKind};
use crate::stdlib::io::read_chunk::NativeReader;
use crate::{
    reml_box_bool, reml_box_i64, reml_is_ctor_tag, reml_result_err_payload, reml_result_ok_payload,
    runtime_box_string, runtime_owned_list, runtime_owned_record,
};

type Value = *mut c_void;

pub(super) struct NativeCsvReader(Mutex<ReaderState>);

enum ReaderState {
    Reading(CsvReader<BufReader<NativeReader>>),
    Invalid(Option<CsvError>),
}

fn start(input: NativeReader, options: Value, mode: Result<CsvReadMode, CsvError>) -> Value {
    let reader = mode.and_then(|mode| {
        let options = unsafe { csv_options(options) }
            .map_err(|error| CsvError::new(error.code, error.message))?;
        let capacity = options.max_record_bytes.saturating_add(1).min(8192);
        CsvReader::with_mode(BufReader::with_capacity(capacity, input), options, mode)
    });
    let state = match reader {
        Ok(reader) => ReaderState::Reading(reader),
        Err(error) => ReaderState::Invalid(Some(error)),
    };
    codec_handle(CodecHandle::NativeCsv(Arc::new(NativeCsvReader(
        Mutex::new(state),
    ))))
}

#[export_name = "reml_std_encode_csv_reader_v2"]
pub extern "C" fn reader(input: Value, options: Value) -> Value {
    catch_unwind(AssertUnwindSafe(|| {
        start(
            unsafe { NativeReader::adopt(input) },
            options,
            Ok(CsvReadMode::FailFast),
        )
    }))
    .unwrap_or(null_mut())
}

#[export_name = "reml_std_encode_csv_reader_with_mode_v1"]
pub extern "C" fn reader_with_mode(input: Value, options: Value, mode: Value) -> Value {
    catch_unwind(AssertUnwindSafe(|| {
        let input = unsafe { NativeReader::adopt(input) };
        let mode = if unsafe { reml_is_ctor_tag(mode, 0) } {
            Ok(CsvReadMode::FailFast)
        } else if unsafe { reml_is_ctor_tag(mode, 1) } {
            Ok(CsvReadMode::RecoverRecord)
        } else {
            Err(CsvError::new(
                "std.encode.csv.invalid_mode",
                "CSVの読み取りモードが不正です",
            ))
        };
        start(input, options, mode)
    }))
    .unwrap_or(null_mut())
}

fn next(handle: Value) -> Result<Option<Vec<String>>, CsvError> {
    // C側のReaderを呼ぶ前にハンドル表のロックを解放する。
    let state = unsafe {
        with_abi_handle_ref(
            handle,
            AbiHandleKind::StdEncodeCodecValue,
            |handle| match handle {
                CodecHandle::NativeCsv(state) => Some(Arc::clone(state)),
                _ => None,
            },
        )
    }
    .ok()
    .flatten()
    .ok_or_else(|| {
        CsvError::new(
            "std.encode.csv.invalid_reader",
            "CSV Readerが無効または解放済みです",
        )
    })?;
    let mut state = state
        .0
        .try_lock()
        .map_err(|_| CsvError::new("std.encode.csv.reader_busy", "CSV Readerは処理中です"))?;
    match &mut *state {
        ReaderState::Reading(reader) => reader.read_record(),
        ReaderState::Invalid(error) => Err(error.take().unwrap_or_else(|| {
            CsvError::new(
                "std.encode.csv.reader_terminal",
                "CSV Readerは失敗により終了しました",
            )
        })),
    }
}

fn error_record(error: CsvError) -> Value {
    let number =
        |value: Option<usize>| unsafe { value.map_or(null_mut(), |n| reml_box_i64(n as i64)) };
    unsafe {
        runtime_owned_record(vec![
            number(error.byte_offset),
            reml_box_bool(u8::from(error.can_continue)),
            runtime_box_string(error.code),
            runtime_box_string(&error.message),
            number(error.record_number),
        ])
    }
}

#[export_name = "reml_std_encode_csv_read_record_v2"]
pub extern "C" fn read_record(handle: Value) -> Value {
    let result = catch_unwind(AssertUnwindSafe(|| next(handle))).unwrap_or_else(|_| {
        Err(CsvError::new(
            "std.encode.panic",
            "CSV Readerの処理中にパニックが発生しました",
        ))
    });
    unsafe {
        match result {
            Ok(Some(fields)) => {
                let fields = fields
                    .iter()
                    .map(|field| runtime_box_string(field))
                    .collect();
                reml_result_ok_payload(runtime_owned_list(fields))
            }
            Ok(None) => reml_result_ok_payload(null_mut()),
            Err(error) => reml_result_err_payload(error_record(error)),
        }
    }
}
