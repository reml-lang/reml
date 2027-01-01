use std::ffi::c_void;
use std::io::{self, Read};

use crate::native_value_access::p50_record_field;
use crate::{dec_ref, net_string_from_value, reml_adt_payload};

type Value = *mut c_void;

unsafe extern "C" {
    fn reml_io_read_chunk_v1(
        reader: Value,
        bytes: *mut u8,
        length: usize,
        count: *mut usize,
    ) -> Value;
}

/// 入出力の失敗 `Err(IoError)` から説明を取り出し、結果を解放する。
pub(crate) unsafe fn take_error_message(error: Value) -> String {
    let record = unsafe { reml_adt_payload(error) };
    // ランタイムが作った失敗は5欄、コールバックが返した失敗は6欄で、説明はどちらも2番目。
    let message = [6, 5]
        .into_iter()
        .find_map(|fields| p50_record_field(record, 1, fields))
        .and_then(|message| unsafe { net_string_from_value(message) })
        .unwrap_or_else(|| "入出力に失敗しました".into());
    unsafe { dec_ref(error) };
    message
}

pub(crate) struct NativeReader(Value);

impl NativeReader {
    /// 呼び出しから譲渡されたReaderの参照を引き取る。
    pub(crate) unsafe fn adopt(reader: Value) -> Self {
        Self(reader)
    }
}

// ABIから移動されたReaderの参照を一つ保持する。readは所有先の
// 排他ロックの内側で実行し、最後の参照がReaderを解放する。
unsafe impl Send for NativeReader {}

impl Drop for NativeReader {
    fn drop(&mut self) {
        unsafe { dec_ref(self.0) };
    }
}

impl Read for NativeReader {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        let mut count = 0;
        let error =
            unsafe { reml_io_read_chunk_v1(self.0, bytes.as_mut_ptr(), bytes.len(), &mut count) };
        if error.is_null() {
            return Ok(count);
        }
        Err(io::Error::other(unsafe { take_error_message(error) }))
    }
}
