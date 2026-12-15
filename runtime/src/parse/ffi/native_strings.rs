//! Strict and lossy decoding of native strings, with owned buffer registration and release.
use super::{
    mem_alloc, reml_box_string, reml_get_type_tag, reml_string_register_owned_data,
    reml_string_release_checked, reml_string_t, reml_unbox_string, ParseValue, REML_TAG_STRING,
};
use crate::abi::AbiStrInput;
use std::ffi::c_void;
fn allocate_owned_bytes(value: &str) -> Option<*mut u8> {
    let ptr = unsafe { mem_alloc(value.len()) as *mut u8 };
    if ptr.is_null() {
        return None;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(value.as_ptr(), ptr, value.len());
        reml_string_register_owned_data(ptr.cast());
    }
    Some(ptr)
}
/// Converts a `reml_string_t` to a Rust `String`.
pub(super) fn string_from_ptr(ptr: *const reml_string_t) -> String {
    if ptr.is_null() {
        return String::new();
    }
    // MIR and LLVM may pass an unaligned pointer.
    // Read the value unaligned without creating a reference.
    let value = unsafe { std::ptr::read_unaligned(ptr) };
    let input = AbiStrInput::new(value.data, value.length);
    unsafe { input.decode_utf8_lossy() }
        .map(|text| text.into_owned())
        .unwrap_or_default()
}

pub(super) fn string_from_ptr_checked(ptr: *const reml_string_t) -> Result<String, ()> {
    if ptr.is_null() {
        return Err(());
    }
    let value = unsafe { std::ptr::read_unaligned(ptr) };
    let input = AbiStrInput::new(value.data, value.length);
    unsafe { input.decode_utf8() }
        .map(str::to_owned)
        .map_err(|_| ())
}

/// Allocates and boxes an FFI string from a Rust string.
pub(super) fn box_string_from_str(value: &str) -> ParseValue {
    if value.is_empty() {
        let empty = reml_string_t {
            data: std::ptr::null(),
            length: 0,
        };
        return ParseValue(unsafe { reml_box_string(empty) });
    }
    let Some(ptr) = allocate_owned_bytes(value) else {
        return ParseValue(std::ptr::null_mut());
    };
    let raw = reml_string_t {
        data: ptr as *const u8,
        length: value.len() as i64,
    };
    ParseValue(unsafe { reml_box_string(raw) })
}

/// Constructs a `reml_string_t` from a Rust string.
pub(super) fn string_value_from_str(value: &str) -> reml_string_t {
    if value.is_empty() {
        return reml_string_t {
            data: std::ptr::null(),
            length: 0,
        };
    }
    let Some(ptr) = allocate_owned_bytes(value) else {
        return reml_string_t {
            data: std::ptr::null(),
            length: -1,
        };
    };
    reml_string_t {
        data: ptr,
        length: value.len() as i64,
    }
}

/// Releases an owned string buffer returned by the parse API.
#[no_mangle]
pub extern "C" fn reml_parse_string_release(value: reml_string_t) -> bool {
    unsafe { reml_string_release_checked(value) }
}

/// Converts an FFI string value to a Rust string.
pub(super) fn string_from_value(value: *mut c_void) -> Option<String> {
    if value.is_null() {
        return None;
    }
    let tag = unsafe { reml_get_type_tag(value) };
    if tag != REML_TAG_STRING {
        return None;
    }
    let raw = unsafe { reml_unbox_string(value) };
    let input = AbiStrInput::new(raw.data, raw.length);
    unsafe { input.decode_utf8_lossy() }
        .ok()
        .map(|text| text.into_owned())
}

#[cfg(test)]
#[path = "native_strings_tests.rs"]
mod tests;
