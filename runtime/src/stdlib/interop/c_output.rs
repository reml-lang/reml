//! Scoped output storage for a single C call.

use std::ffi::{c_void, CStr};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::{self, ThreadId};

use super::c_string;
use crate::native_value_codec::net_box_bytes;
use crate::runtime::unsafe_ops::{
    raise_ffi_borrow_panic, register_raw_handle, reml_raw_memory_release_transient_handle_v1,
};
use crate::{
    dec_ref, reml_adt_new, reml_adt_payload, reml_box_u64, reml_call_propagating,
    reml_foreign_owner_new, reml_foreign_owner_payload_for, reml_get_type_tag, reml_is_ctor_tag,
    reml_panic_generation, reml_result_err_payload, reml_result_ok_payload, reml_unbox_i64,
    REML_TAG_INT, RESULT_TAG_ERR, RESULT_TAG_OK,
};

type Value = *mut c_void;

struct OutputScope {
    handle: usize,
    thread: ThreadId,
    dispatched: AtomicBool,
    limit: AtomicUsize,
}

#[repr(i32)]
#[derive(Clone, Copy)]
enum OutputError {
    Capacity = 0,
    InvalidLength = 1,
    CallFailed = 2,
    InvalidTerminator = 3,
    InvalidUtf8 = 4,
}

fn failed(error: OutputError) -> Value {
    unsafe { reml_result_err_payload(reml_adt_new(error as i32, ptr::null_mut())) }
}

unsafe extern "C" fn drop_scope(scope: Value) {
    drop(unsafe { Box::from_raw(scope.cast::<OutputScope>()) });
}

/// Claims the output region for one C call. The registry checks the actual address and capacity.
#[no_mangle]
pub extern "C" fn reml_c_output_buffer_claim_v1(owner: Value, limit: usize) -> Value {
    let scope = unsafe { reml_foreign_owner_payload_for(owner, drop_scope as *mut c_void) };
    if let Some(scope) = unsafe { scope.cast::<OutputScope>().as_ref() } {
        if scope.thread == thread::current().id() && !scope.dispatched.swap(true, Ordering::Relaxed)
        {
            scope.limit.store(limit, Ordering::Relaxed);
            return scope.handle as Value;
        }
    }
    raise_ffi_borrow_panic("E7201: C 出力バッファの貸し出しは同じスレッドで一回だけ有効です");
    ptr::null_mut()
}

fn with_output(
    initial: &[u8],
    capacity: usize,
    fill: u8,
    callback: Value,
    finish: impl FnOnce(&[u8], usize) -> Result<Value, OutputError>,
) -> Value {
    let mut scratch = Vec::<u8>::new();
    if initial.len() > capacity || scratch.try_reserve_exact(capacity.max(1)).is_err() {
        return failed(OutputError::Capacity);
    }
    scratch.resize(capacity, fill);
    scratch[..initial.len()].copy_from_slice(initial);

    // Physical initialization keeps the buffer safe even if foreign code lies about what it wrote.
    // Reml publishes only the prefix that the callback reports on success.
    let mut handle = ptr::null_mut();
    let mut registration_owner = ptr::null_mut();
    let registration = unsafe {
        register_raw_handle(
            scratch.as_mut_ptr() as usize as u64,
            capacity as u64,
            capacity as u64,
            true,
            true,
            None,
            &mut handle,
            &mut registration_owner,
        )
    };
    unsafe { dec_ref(registration) };
    if handle.is_null() {
        return failed(OutputError::Capacity);
    }
    let scope = Box::new(OutputScope {
        handle: handle as usize,
        thread: thread::current().id(),
        dispatched: AtomicBool::new(false),
        limit: AtomicUsize::new(0),
    });
    let scope = Box::into_raw(scope);
    let buffer = unsafe { reml_foreign_owner_new(scope.cast(), drop_scope as *mut c_void) };
    if buffer.is_null() {
        unsafe {
            drop_scope(scope.cast());
            reml_raw_memory_release_transient_handle_v1(handle, registration_owner);
        }
        return failed(OutputError::Capacity);
    }
    let boxed_capacity = unsafe { reml_box_u64(capacity as u64) };
    let generation = unsafe { reml_panic_generation() };
    let result =
        unsafe { reml_call_propagating(callback, 2, [buffer, boxed_capacity].as_mut_ptr()) };
    let dispatched = unsafe { (*scope).dispatched.swap(true, Ordering::Relaxed) };
    let limit = unsafe { (*scope).limit.load(Ordering::Relaxed) };
    unsafe {
        reml_raw_memory_release_transient_handle_v1(handle, registration_owner);
        dec_ref(buffer);
        dec_ref(boxed_capacity);
    }

    if unsafe { reml_panic_generation() } != generation {
        unsafe { dec_ref(result) };
        return ptr::null_mut();
    }
    if unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) } {
        return result;
    }
    let written = if dispatched && unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) } {
        let count = unsafe { reml_adt_payload(result) };
        (!count.is_null() && unsafe { reml_get_type_tag(count) } == REML_TAG_INT)
            .then(|| unsafe { reml_unbox_i64(count) } as u64)
            .and_then(|count| usize::try_from(count).ok())
            .filter(|count| *count <= limit && limit <= capacity)
    } else {
        None
    };
    unsafe { dec_ref(result) };
    written
        .ok_or(OutputError::InvalidLength)
        .and_then(|count| finish(&scratch[..limit], count))
        .map_or_else(failed, |value| unsafe { reml_result_ok_payload(value) })
}

fn finish_string(scratch: &[u8], written: usize) -> Result<Value, OutputError> {
    let terminated = scratch.get(..=written).ok_or(OutputError::Capacity)?;
    let string =
        CStr::from_bytes_with_nul(terminated).map_err(|_| OutputError::InvalidTerminator)?;
    string.to_str().map_err(|_| OutputError::InvalidUtf8)?;
    Ok(c_string::own_string(terminated.into()))
}

#[no_mangle]
pub extern "C" fn reml_std_interop_c_memory_with_output_v1(
    capacity: usize,
    callback: Value,
) -> Value {
    with_output(&[], capacity, 0, callback, |scratch, count| {
        Ok(unsafe { net_box_bytes(&scratch[..count]) })
    })
}

#[no_mangle]
pub extern "C" fn reml_std_interop_c_string_with_output_v1(
    capacity: usize,
    callback: Value,
) -> Value {
    with_output(&[], capacity, u8::MAX, callback, finish_string)
}

#[no_mangle]
pub extern "C" fn reml_std_interop_c_string_with_edit_v1(
    value: Value,
    capacity: usize,
    callback: Value,
) -> Value {
    c_string::string_bytes(value).map_or_else(
        || failed(OutputError::CallFailed),
        |initial| with_output(&initial, capacity, u8::MAX, callback, finish_string),
    )
}
