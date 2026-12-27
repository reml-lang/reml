//! Wasmゲスト内で構造化ログの値を作る。I/Oやホストのインポートは使わない。

#![no_std]

use core::ffi::c_void;
use core::panic::PanicInfo;
use core::{mem, ptr, slice, str};

#[cfg(feature = "builder-values")]
#[path = "../../libraries/std/observability/src/logging_value.rs"]
#[allow(dead_code)]
mod logging_value;
#[cfg(feature = "builder-values")]
#[path = "portable_observe_values.rs"]
mod values;

type Value = *mut c_void;

const TAG_STRING: u32 = 4;
const TAG_MAP: u32 = 18;
#[cfg(feature = "builder-values")]
use logging_value::MAX_MESSAGE_BYTES;
#[cfg(not(feature = "builder-values"))]
const MAX_MESSAGE_BYTES: usize = 4_096;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GuestString {
    bytes: *const u8,
    len: i32,
}

unsafe extern "C" {
    fn mem_alloc(size: usize) -> Value;
    fn dec_ref(value: Value);
    fn reml_set_type_tag(value: Value, tag: u32);
    fn reml_array_from(count: i32, items: *const Value) -> Value;
    fn reml_record_from(count: i32, fields: *const Value) -> Value;
    fn reml_adt_new(tag: i32, payload: Value) -> Value;
    fn reml_is_ctor_tag(value: Value, tag: i32) -> i32;
}

#[panic_handler]
fn trap(_: &PanicInfo<'_>) -> ! {
    core::arch::wasm32::unreachable()
}

impl GuestString {
    fn literal(value: &'static str) -> Self {
        Self {
            bytes: value.as_ptr(),
            len: value.len() as i32,
        }
    }

    unsafe fn box_string(self) -> Value {
        // バイト列はゲストの生文字列と同じ寿命を持つ。boxのみを参照カウントする。
        let boxed = mem_alloc(mem::size_of::<Self>());
        boxed.cast::<Self>().write(self);
        reml_set_type_tag(boxed, TAG_STRING);
        boxed
    }
}

#[derive(Clone, Copy)]
enum LogError {
    InvalidEvent(&'static str),
    LimitExceeded(&'static str),
    SinkFailed(&'static str),
    #[cfg(feature = "builder-values")]
    InvalidField(&'static str),
    #[cfg(feature = "builder-values")]
    SerializationFailed(&'static str),
    #[cfg(feature = "builder-values")]
    Internal(&'static str),
}

unsafe fn result(result: Result<Value, LogError>) -> Value {
    let (tag, payload) = match result {
        Ok(value) => (0, value),
        Err(error) => {
            let (tag, message) = match error {
                LogError::InvalidEvent(message) => (0, message),
                LogError::LimitExceeded(message) => (2, message),
                LogError::SinkFailed(message) => (5, message),
                #[cfg(feature = "builder-values")]
                LogError::InvalidField(message) => (1, message),
                #[cfg(feature = "builder-values")]
                LogError::SerializationFailed(message) => (3, message),
                #[cfg(feature = "builder-values")]
                LogError::Internal(message) => (7, message),
            };
            let message = GuestString::literal(message).box_string();
            let error = reml_adt_new(tag, message);
            dec_ref(message);
            (1, error)
        }
    };
    let result = reml_adt_new(tag, payload);
    dec_ref(payload);
    result
}

unsafe fn checked_message(message: *const GuestString) -> Result<GuestString, LogError> {
    let invalid = LogError::InvalidEvent("observe.message.type");
    let message = message.as_ref().copied().ok_or(invalid)?;
    if message.text().ok_or(invalid)?.len() > MAX_MESSAGE_BYTES {
        return Err(LogError::LimitExceeded("observe.message.bytes"));
    }
    Ok(message)
}

impl GuestString {
    /// 戻り値は元のゲスト文字列boxが参照する領域を借りる。
    unsafe fn text(&self) -> Option<&str> {
        let len = usize::try_from(self.len).ok()?;
        if len == 0 {
            return Some("");
        }
        if self.bytes.is_null() {
            return None;
        }
        str::from_utf8(slice::from_raw_parts(self.bytes, len)).ok()
    }
}

#[no_mangle]
pub unsafe extern "C" fn reml_wasm_log_event_v1(
    level: Value,
    message: *const GuestString,
) -> Value {
    result((|| {
        if !(0..4).any(|tag| reml_is_ctor_tag(level, tag) != 0) {
            return Err(LogError::InvalidEvent("observe.level.type"));
        }
        let message = checked_message(message)?.box_string();
        let fields = reml_array_from(0, ptr::null());
        reml_set_type_tag(fields, TAG_MAP);
        // フィールドはdiagnostic、fields、level、messageの名前順で保持する。
        let values = [ptr::null_mut(), fields, level, message];
        let event = reml_record_from(values.len() as i32, values.as_ptr());
        dec_ref(fields);
        dec_ref(message);
        Ok(event)
    })())
}

#[no_mangle]
pub unsafe extern "C" fn reml_wasm_log_convenience_v1(message: *const GuestString) -> Value {
    result(
        checked_message(message)
            .and_then(|_| Err(LogError::SinkFailed("observe.host.unavailable"))),
    )
}
