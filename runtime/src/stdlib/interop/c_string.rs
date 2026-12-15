//! Owners and scoped views for UTF-8 C strings.

use std::ffi::{c_void, CStr};
use std::ptr;
use std::sync::{Arc, Mutex};
use std::thread::{self, ThreadId};

use crate::parse::ffi::reml_string_t;
use crate::runtime::unsafe_ops::{raise_ffi_borrow_panic, raw_call_borrow, require_c_borrow_grant};
use crate::{
    dec_ref, reml_adt_new, reml_call_propagating, reml_foreign_owner_new,
    reml_foreign_owner_payload_for, reml_panic_generation, reml_result_err_payload,
    reml_result_ok_payload, runtime_box_string,
};

type Value = *mut c_void;
type Bytes = Arc<[u8]>;
type Scope = Arc<ViewScope>;

struct ViewScope {
    owner: Option<ThreadId>,
    bytes: Mutex<Option<Bytes>>,
}

extern "C" {
    fn reml_array_get(array: Value, index: i64) -> Value;
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Error {
    InteriorNul = 0,
    InvalidUtf8 = 1,
    MissingTerminator = 2,
    ExpiredView = 3,
    Capacity = 4,
    InvalidRange = 5,
}

fn failed(error: Error) -> Value {
    unsafe { reml_result_err_payload(reml_adt_new(error as i32, ptr::null_mut())) }
}

fn completed(value: Value) -> Value {
    unsafe { reml_result_ok_payload(value) }
}

unsafe extern "C" fn release_string(payload: Value) {
    drop(unsafe { Box::from_raw(payload.cast::<Bytes>()) });
}

unsafe extern "C" fn release_view(payload: Value) {
    drop(unsafe { Box::from_raw(payload.cast::<Scope>()) });
}

pub(super) fn own_string(bytes: Bytes) -> Value {
    let payload = Box::into_raw(Box::new(bytes)).cast();
    unsafe { reml_foreign_owner_new(payload, release_string as *mut c_void) }
}

pub(super) fn string_bytes(value: Value) -> Option<Bytes> {
    let payload = unsafe { reml_foreign_owner_payload_for(value, release_string as *mut c_void) };
    unsafe { payload.cast::<Bytes>().as_ref() }.cloned()
}

fn view_bytes(value: Value) -> Option<Bytes> {
    let payload = unsafe { reml_foreign_owner_payload_for(value, release_view as *mut c_void) };
    let scope = unsafe { payload.cast::<Scope>().as_ref() }?;
    if scope
        .owner
        .is_some_and(|owner| owner != thread::current().id())
    {
        return None;
    }
    scope
        .bytes
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

fn with_utf8<R>(
    value: reml_string_t,
    read: impl FnOnce(&[u8]) -> Result<R, Error>,
) -> Result<R, Error> {
    let input = crate::abi::AbiStrInput::new(value.data, value.length);
    let text = unsafe { input.decode_utf8() }.map_err(|_| Error::InvalidUtf8)?;
    if text.as_bytes().contains(&0) {
        return Err(Error::InteriorNul);
    }
    read(text.as_bytes())
}

fn utf8_c_string(value: reml_string_t) -> Result<Bytes, Error> {
    with_utf8(value, |text| concatenate(&[], text))
}

fn concatenate(prefix: &[u8], suffix: &[u8]) -> Result<Bytes, Error> {
    let length = prefix
        .len()
        .checked_add(suffix.len())
        .and_then(|len| len.checked_add(1))
        .ok_or(Error::Capacity)?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(length)
        .map_err(|_| Error::Capacity)?;
    bytes.extend_from_slice(prefix);
    bytes.extend_from_slice(suffix);
    bytes.push(0);
    Ok(Arc::from(bytes))
}

fn with_bytes(bytes: Bytes, callback: Value) -> Value {
    let scope = Scope::new(ViewScope {
        owner: Some(thread::current().id()),
        bytes: Mutex::new(Some(bytes)),
    });
    let payload = Box::into_raw(Box::new(scope.clone())).cast();
    let view = unsafe { reml_foreign_owner_new(payload, release_view as *mut c_void) };
    let generation = unsafe { reml_panic_generation() };
    let result = unsafe { reml_call_propagating(callback, 1, [view].as_mut_ptr()) };
    scope
        .bytes
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .take();
    unsafe { dec_ref(view) };
    if unsafe { reml_panic_generation() } != generation {
        unsafe { dec_ref(result) };
        ptr::null_mut()
    } else {
        completed(result)
    }
}

#[no_mangle]
pub extern "C" fn reml_std_interop_c_string_to_c_string_v1(value: reml_string_t) -> Value {
    utf8_c_string(value).map_or_else(failed, |bytes| completed(own_string(bytes)))
}

#[no_mangle]
pub extern "C" fn reml_std_interop_c_string_append_v1(
    value: Value,
    suffix: reml_string_t,
) -> Value {
    let append = || {
        let prefix = string_bytes(value).ok_or(Error::ExpiredView)?;
        let prefix = CStr::from_bytes_with_nul(&prefix).map_err(|_| Error::MissingTerminator)?;
        with_utf8(suffix, |suffix| concatenate(prefix.to_bytes(), suffix)).map(own_string)
    };
    append().map_or_else(failed, completed)
}

#[no_mangle]
pub extern "C" fn reml_std_interop_c_string_with_view_v1(value: Value, callback: Value) -> Value {
    string_bytes(value).map_or_else(
        || failed(Error::ExpiredView),
        |bytes| with_bytes(bytes, callback),
    )
}

#[no_mangle]
pub extern "C" fn reml_std_interop_c_string_with_c_string_v1(
    value: reml_string_t,
    callback: Value,
) -> Value {
    utf8_c_string(value).map_or_else(failed, |bytes| with_bytes(bytes, callback))
}

#[no_mangle]
pub extern "C" fn reml_std_interop_c_string_from_c_string_v1(value: Value) -> Value {
    let decode = || {
        let bytes = view_bytes(value).ok_or(Error::ExpiredView)?;
        let string = CStr::from_bytes_with_nul(&bytes).map_err(|_| Error::MissingTerminator)?;
        let text = string.to_str().map_err(|_| Error::InvalidUtf8)?;
        Ok(unsafe { runtime_box_string(text) })
    };
    decode().map_or_else(failed, completed)
}

#[no_mangle]
pub extern "C" fn reml_std_interop_c_string_validate_nul_terminated_v1(value: Value) -> Value {
    let validate = || {
        let bytes = view_bytes(value).ok_or(Error::ExpiredView)?;
        CStr::from_bytes_with_nul(&bytes).map_err(|_| Error::MissingTerminator)?;
        Ok(ptr::null_mut())
    };
    validate().map_or_else(failed, completed)
}

#[no_mangle]
pub extern "C" fn reml_std_interop_c_string_with_chars_v1(
    value: Value,
    initialized: usize,
    callback: Value,
) -> Value {
    let checked = || {
        let length = i64::try_from(initialized).map_err(|_| Error::InvalidRange)?;
        if value.is_null()
            || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_ARRAY
            || length > unsafe { crate::reml_array_length(value) }
        {
            return Err(Error::InvalidRange);
        }
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(initialized)
            .map_err(|_| Error::Capacity)?;
        for index in 0..length {
            let element = unsafe { reml_array_get(value, index) };
            if element.is_null()
                || unsafe { crate::reml_get_type_tag(element) } != crate::REML_TAG_INT
            {
                return Err(Error::InvalidRange);
            }
            let raw = unsafe { crate::reml_unbox_i64(element) };
            let byte = std::ffi::c_char::try_from(raw).map_err(|_| Error::InvalidRange)? as u8;
            bytes.push(byte);
            if byte == 0 {
                return Ok(Arc::from(bytes));
            }
        }
        Err(Error::MissingTerminator)
    };
    checked().map_or_else(failed, |bytes| with_bytes(bytes, callback))
}

#[no_mangle]
pub extern "C" fn reml_std_interop_c_string_with_raw_view_v1(
    value: Value,
    initialized: usize,
    callback: Value,
) -> Value {
    let checked = || {
        if initialized == 0 {
            return Err(Error::MissingTerminator);
        }
        if initialized > isize::MAX as usize {
            return Err(Error::InvalidRange);
        }
        let address =
            raw_call_borrow(value, initialized as u64, 1).map_err(|_| Error::InvalidRange)?;
        let bytes = unsafe { std::slice::from_raw_parts(address as *const u8, initialized) };
        let terminated = CStr::from_bytes_until_nul(bytes).map_err(|_| Error::MissingTerminator)?;
        Ok(Arc::from(terminated.to_bytes_with_nul()))
    };
    checked().map_or_else(failed, |bytes| with_bytes(bytes, callback))
}

/// The callback scope keeps the address live on this thread until the C call returns.
#[no_mangle]
pub extern "C" fn reml_c_string_borrow_v1(value: Value) -> *const u8 {
    if !require_c_borrow_grant() {
        return ptr::null();
    }
    if let Some(bytes) = view_bytes(value) {
        bytes.as_ptr()
    } else {
        raise_ffi_borrow_panic("E7201: C 文字列ビューが失効しているか、別のスレッドに属します");
        ptr::null()
    }
}

/// # Safety
/// The compiler must supply the literal's static address and byte length, excluding the NUL.
#[no_mangle]
pub unsafe extern "C" fn reml_c_string_literal_v1(data: *const u8, length: usize) -> Value {
    let valid_bytes = length
        .checked_add(1)
        .filter(|len| *len <= isize::MAX as usize)
        .filter(|_| !data.is_null())
        .map(|length| unsafe { std::slice::from_raw_parts(data, length) })
        .and_then(|bytes| CStr::from_bytes_with_nul(bytes).ok());
    let Some(string) = valid_bytes else {
        raise_ffi_borrow_panic("E7201: C 文字列リテラルの終端が無効です");
        return ptr::null_mut();
    };
    let scope = Scope::new(ViewScope {
        owner: None,
        bytes: Mutex::new(Some(Arc::from(string.to_bytes_with_nul()))),
    });
    let payload = Box::into_raw(Box::new(scope)).cast();
    unsafe { reml_foreign_owner_new(payload, release_view as *mut c_void) }
}
