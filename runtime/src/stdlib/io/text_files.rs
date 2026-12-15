//! ファイル全体の書き込みとスコープ付きの行読み取り。

use crate::{dec_ref, RuntimeAbiString};
use std::{ffi::c_void, ptr::null_mut};

type Value = *mut c_void;

extern "C" {
    fn reml_box_bool(value: u8) -> Value;
    fn reml_record_from(count: i64, values: *mut Value) -> Value;
    fn reml_std_io_write_text(path: Value, text: RuntimeAbiString, options: Value) -> Value;
}

fn write_text(path: Value, text: RuntimeAbiString, append: bool) -> Value {
    unsafe {
        let truncate = reml_box_bool(u8::from(!append));
        let append = reml_box_bool(u8::from(append));
        let options = reml_record_from(3, [append, truncate, null_mut()].as_mut_ptr());
        dec_ref(append);
        dec_ref(truncate);
        let result = reml_std_io_write_text(path, text, options);
        dec_ref(options);
        result
    }
}

#[no_mangle]
pub extern "C" fn reml_std_io_write_text_default_v1(path: Value, text: RuntimeAbiString) -> Value {
    write_text(path, text, false)
}

#[no_mangle]
pub extern "C" fn reml_std_io_append_text_v1(path: Value, text: RuntimeAbiString) -> Value {
    write_text(path, text, true)
}

#[cfg(feature = "iter_ffi_exports")]
mod lines {
    use super::*;
    use crate::prelude::iter::ffi::result_iter_from_pull;
    use crate::{
        inc_ref, reml_adt_payload, reml_box_i64, reml_call_propagating, reml_effect_defer_pop,
        reml_effect_defer_push, reml_is_ctor_tag, reml_panic_generation, reml_result_err_payload,
        reml_result_ok_payload, reml_unbox_i64, RESULT_TAG_ERR,
    };
    use std::{
        ffi::{c_char, CStr},
        mem::MaybeUninit,
        sync::atomic::{AtomicI64, Ordering},
    };

    static STDIN_SCOPE: AtomicI64 = AtomicI64::new(0);
    const MAX_LINE_BYTES: usize = 1024 * 1024;

    extern "C" {
        fn reml_closure_new(environment: Value, entry: *mut c_void) -> Value;
        fn reml_std_io_with_reader(path: Value, callback: Value) -> Value;
        fn reml_io_with_reader_propagating(path: Value, callback: Value) -> Value;
        fn reml_std_io_buffered_with_reader_v3(reader: Value, capacity: i64, read: Value) -> Value;
        fn reml_closure__reml_std_io_file_reader_read_buffer_v2(
            environment: Value,
            argc: i64,
            argv: *mut Value,
        ) -> Value;
        fn reml_std_io_read_line_v2(buffered: Value) -> Value;
        fn reml_record_get(record: Value, index: i64) -> Value;
        fn reml_option_payload(option: Value) -> Value;
        fn reml_io_read_stdin_byte() -> i32;
        fn reml_io_stdin_error(
            code: *const c_char,
            message: *const c_char,
            operation: *const c_char,
        ) -> Value;
    }

    unsafe fn source_error(result: Value) -> Value {
        let payload = reml_adt_payload(result);
        // Iter の要素は Reml の構造順で IoError のフィールドを参照する。
        let mut fields = [4, 0, 1, 3, 2, 5].map(|index| reml_record_get(payload, index));
        let error = reml_result_err_payload(reml_record_from(6, fields.as_mut_ptr()));
        dec_ref(result);
        error
    }

    unsafe fn pull_line(buffered: Value) -> Option<Value> {
        let before = reml_panic_generation();
        let result = reml_std_io_read_line_v2(buffered);
        if result.is_null() || reml_panic_generation() != before {
            dec_ref(result);
            return None;
        }
        let payload = reml_adt_payload(result);
        let item = if reml_is_ctor_tag(result, RESULT_TAG_ERR) {
            return Some(source_error(result));
        } else if payload.is_null() {
            None
        } else {
            let line = reml_option_payload(payload);
            inc_ref(line);
            Some(reml_result_ok_payload(line))
        };
        dec_ref(result);
        item
    }

    unsafe extern "C" fn visit_lines(callback: Value, _argc: i64, argv: *mut Value) -> Value {
        let read = reml_closure_new(
            null_mut(),
            reml_closure__reml_std_io_file_reader_read_buffer_v2 as *mut c_void,
        );
        let buffered_result = reml_std_io_buffered_with_reader_v3(*argv, 4096, read);
        dec_ref(read);
        let iter = result_iter_from_pull(reml_adt_payload(buffered_result), pull_line);
        dec_ref(buffered_result);
        let mut release = MaybeUninit::uninit();
        reml_effect_defer_push(release.as_mut_ptr(), dec_ref, iter);
        let result = reml_call_propagating(callback, 1, [iter].as_mut_ptr());
        reml_effect_defer_pop(release.as_mut_ptr());
        dec_ref(iter);
        result
    }

    unsafe fn with_lines(path: Value, callback: Value, propagating: bool) -> Value {
        let visit = reml_closure_new(callback, visit_lines as *mut c_void);
        let mut release = MaybeUninit::uninit();
        reml_effect_defer_push(release.as_mut_ptr(), dec_ref, visit);
        let result = if propagating {
            reml_io_with_reader_propagating(path, visit)
        } else {
            reml_std_io_with_reader(path, visit)
        };
        reml_effect_defer_pop(release.as_mut_ptr());
        dec_ref(visit);
        result
    }

    #[no_mangle]
    pub extern "C" fn reml_std_io_with_lines_v1(path: Value, callback: Value) -> Value {
        unsafe { with_lines(path, callback, false) }
    }

    #[no_mangle]
    pub extern "C" fn reml_io_with_lines_propagating_v1(path: Value, callback: Value) -> Value {
        unsafe { with_lines(path, callback, true) }
    }

    unsafe fn stdin_line_error(code: &CStr, message: &CStr) -> Option<Value> {
        Some(source_error(reml_io_stdin_error(
            code.as_ptr(),
            message.as_ptr(),
            c"read_line".as_ptr(),
        )))
    }

    unsafe fn pull_stdin_line(scope: Value) -> Option<Value> {
        if STDIN_SCOPE.load(Ordering::Acquire) != reml_unbox_i64(scope) {
            return stdin_line_error(c"io.closed", c"標準入力の借用が終了しました");
        }
        let mut line = Vec::new();
        loop {
            match reml_io_read_stdin_byte() {
                -2 => {
                    return stdin_line_error(c"io.read_error", c"標準入力の読み取りに失敗しました")
                }
                -1 if line.is_empty() => return None,
                -1 => break,
                10 => {
                    if line.last() == Some(&b'\r') {
                        line.pop();
                    }
                    break;
                }
                _ if line.len() == MAX_LINE_BYTES => {
                    return stdin_line_error(
                        c"io.limit_exceeded",
                        c"read_line line byte limit exceeded",
                    );
                }
                byte => {
                    if line.try_reserve(1).is_err() {
                        return stdin_line_error(
                            c"io.out_of_memory",
                            c"read_line could not grow its buffer",
                        );
                    }
                    line.push(byte as u8);
                }
            }
        }
        match std::str::from_utf8(&line) {
            Ok(text) => Some(reml_result_ok_payload(
                crate::native_value_codec::runtime_box_string(text),
            )),
            Err(_) => stdin_line_error(c"io.invalid_input", c"read_line input is not valid UTF-8"),
        }
    }

    unsafe extern "C" fn release_stdin_scope(_unused: Value) {
        STDIN_SCOPE.fetch_add(1, Ordering::Release);
    }

    #[no_mangle]
    pub extern "C" fn reml_std_io_with_stdin_lines_v1(callback: Value) -> Value {
        let previous = STDIN_SCOPE.load(Ordering::Acquire);
        let scope = previous.wrapping_add(1);
        if callback.is_null()
            || previous & 1 != 0
            || STDIN_SCOPE
                .compare_exchange(previous, scope, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
        {
            return unsafe {
                reml_io_stdin_error(
                    c"io.invalid_input".as_ptr(),
                    c"標準入力は既に借用されています".as_ptr(),
                    c"with_stdin_lines".as_ptr(),
                )
            };
        }
        // 世代を保持し、スコープが異なる反復子からの読み取りを拒否する。
        unsafe {
            let mut release_scope = MaybeUninit::uninit();
            reml_effect_defer_push(release_scope.as_mut_ptr(), release_stdin_scope, null_mut());
            let token = reml_box_i64(scope);
            let iter = result_iter_from_pull(token, pull_stdin_line);
            dec_ref(token);
            let mut release_iter = MaybeUninit::uninit();
            reml_effect_defer_push(release_iter.as_mut_ptr(), dec_ref, iter);
            let result = reml_call_propagating(callback, 1, [iter].as_mut_ptr());
            reml_effect_defer_pop(release_iter.as_mut_ptr());
            dec_ref(iter);
            reml_effect_defer_pop(release_scope.as_mut_ptr());
            release_stdin_scope(null_mut());
            result
        }
    }
}
