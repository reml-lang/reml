//! ネイティブABIの状態、応答長、終了を照合する独立したプラグイン。

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

#[path = "../../../compiler/contracts/src/native_plugin.rs"]
mod abi;

#[derive(Default)]
struct State {
    calls: AtomicU8,
    fail_close: AtomicBool,
}

#[no_mangle]
unsafe extern "C" fn reml_native_plugin_open_v1(context: *mut *mut c_void) -> u32 {
    unsafe { context.write(Box::into_raw(Box::new(State::default())).cast()) };
    abi::STATUS_OK
}

#[no_mangle]
unsafe extern "C" fn reml_native_plugin_invoke_v1(
    context: *mut c_void,
    entrypoint: *const u8,
    entrypoint_len: usize,
    input: *const u8,
    input_len: usize,
    output: *mut u8,
    output_len: usize,
    written: *mut usize,
) -> u32 {
    std::panic::catch_unwind(|| unsafe {
        let state = &*context.cast::<State>();
        let entrypoint = std::slice::from_raw_parts(entrypoint, entrypoint_len);
        let input = std::slice::from_raw_parts(input, input_len);
        let response = match entrypoint {
            b"fixture.count" => {
                let value = state
                    .calls
                    .fetch_add(1, Ordering::AcqRel)
                    .wrapping_add(b'1');
                if output_len == 0 {
                    return abi::STATUS_RESPONSE_TOO_LARGE;
                }
                output.write(value);
                written.write(1);
                return abi::STATUS_OK;
            }
            b"fixture.echo" => input,
            b"fixture.invalid_length" => {
                written.write(output_len + 1);
                return abi::STATUS_OK;
            }
            b"fixture.close_failure" => {
                state.fail_close.store(true, Ordering::Release);
                &[]
            }
            _ => return abi::STATUS_FAILED,
        };
        if response.len() > output_len {
            return abi::STATUS_RESPONSE_TOO_LARGE;
        }
        std::ptr::copy_nonoverlapping(response.as_ptr(), output, response.len());
        written.write(response.len());
        abi::STATUS_OK
    })
    .unwrap_or(abi::STATUS_FAILED)
}

#[no_mangle]
unsafe extern "C" fn reml_native_plugin_close_v1(context: *mut c_void) -> u32 {
    let state = unsafe { Box::from_raw(context.cast::<State>()) };
    if state.fail_close.load(Ordering::Acquire) {
        abi::STATUS_FAILED
    } else {
        abi::STATUS_OK
    }
}

const _: abi::Open = reml_native_plugin_open_v1;
const _: abi::Invoke = reml_native_plugin_invoke_v1;
const _: abi::Close = reml_native_plugin_close_v1;
