//! C ABI bridge for `std.text.unicode.casefold`.
//!
//! The native runtime calls through `std_text_unicode_exports.c` and gets
//! the same behavior as the Rust `text::to_casefold` implementation.

use std::ffi::{c_char, c_void};
use std::ptr;

use crate::abi::{catch_abi_unwind, AbiStrInput};
use crate::parse_ffi::reml_string_t;
use crate::text::{to_casefold, String as TextString};

unsafe extern "C" {
    fn mem_alloc(size: usize) -> *mut c_void;
    fn reml_string_register_owned_data(data: *const c_char);
}

fn fold_utf8(value: reml_string_t) -> Option<reml_string_t> {
    let input = AbiStrInput::new(value.data, value.length);
    let input_str = unsafe { input.decode_utf8() }.ok()?;
    let input = input_str.as_bytes();
    if input.is_empty() {
        return Some(reml_string_t {
            data: ptr::null(),
            length: 0,
        });
    }
    let folded = to_casefold(TextString::from_slice(input_str)).ok()?;
    let folded_bytes = folded.as_str().as_bytes();
    if folded_bytes == input {
        return Some(value);
    }
    if folded_bytes.is_empty() {
        return Some(reml_string_t {
            data: ptr::null(),
            length: 0,
        });
    }

    let alloc_len = folded_bytes.len().checked_add(1)?;
    let buffer = unsafe { mem_alloc(alloc_len) as *mut u8 };
    if buffer.is_null() {
        return None;
    }
    unsafe {
        ptr::copy_nonoverlapping(folded_bytes.as_ptr(), buffer, folded_bytes.len());
        *buffer.add(folded_bytes.len()) = 0;
        reml_string_register_owned_data(buffer as *const c_char);
    }
    Some(reml_string_t {
        data: buffer,
        length: i64::try_from(folded_bytes.len()).ok()?,
    })
}

fn copy_reml_string(value: &reml_string_t) -> reml_string_t {
    reml_string_t {
        data: value.data,
        length: value.length,
    }
}

#[no_mangle]
pub extern "C" fn reml_runtime_unicode_to_casefold(value: reml_string_t) -> reml_string_t {
    let closure_input = copy_reml_string(&value);
    let closure_fallback = copy_reml_string(&value);
    let panic_fallback = copy_reml_string(&value);
    catch_abi_unwind(move || {
        fold_utf8(closure_input).unwrap_or(copy_reml_string(&closure_fallback))
    })
    .unwrap_or(panic_fallback)
}
