//! `std.errors` option and result ABI, callback evaluation, and ownership transfer.
use super::{
    dec_ref, inc_ref, reml_adt_new, reml_adt_payload, reml_box_bool, reml_call, reml_get_type_tag,
    reml_is_ctor_tag, reml_unbox_bool, REML_TAG_BOOL, RESULT_TAG_ERR, RESULT_TAG_OK,
};
use std::ffi::c_void;

extern "C" {
    fn reml_option_some(payload: *mut c_void) -> *mut c_void;
    fn reml_option_payload(option: *mut c_void) -> *mut c_void;
    fn reml_take_ctor_payload_Some(option: *mut c_void) -> *mut c_void;
}

#[export_name = "reml_std_errors_option_none_v1"]
pub extern "C" fn reml_std_errors_option_none_v1() -> *mut c_void {
    std::ptr::null_mut()
}

#[export_name = "reml_std_errors_option_some_v1"]
pub extern "C" fn reml_std_errors_option_some_v1(value: *mut c_void) -> *mut c_void {
    unsafe { reml_option_some(value) }
}

#[export_name = "reml_std_errors_option_map_v1"]
pub extern "C" fn reml_std_errors_option_map_v1(
    option: *mut c_void,
    closure: *mut c_void,
) -> *mut c_void {
    call_option_callback(option, closure)
        .map(|value| unsafe { reml_option_some(value) })
        .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_std_errors_option_and_then_v1"]
pub extern "C" fn reml_std_errors_option_and_then_v1(
    option: *mut c_void,
    closure: *mut c_void,
) -> *mut c_void {
    call_option_callback(option, closure).unwrap_or(std::ptr::null_mut())
}

fn call_option_callback(option: *mut c_void, closure: *mut c_void) -> Option<*mut c_void> {
    if option.is_null() {
        return None;
    }
    if closure.is_null() {
        unsafe { dec_ref(option) };
        return None;
    }
    Some(unsafe { call_with_owned_argument(closure, reml_option_payload(option), option) })
}

#[export_name = "reml_std_errors_option_ok_or_v1"]
pub extern "C" fn reml_std_errors_option_ok_or_v1(
    option: *mut c_void,
    error: *mut c_void,
) -> *mut c_void {
    if !option.is_null() {
        return unsafe {
            result_with_owned_payload(RESULT_TAG_OK, reml_take_ctor_payload_Some(option))
        };
    }
    unsafe { error_thunk_result(error, NullErrorOutcome::Reject) }
}

#[export_name = "reml_std_errors_ensure_v1"]
pub extern "C" fn reml_std_errors_ensure_v1(
    condition: *mut c_void,
    error: *mut c_void,
) -> *mut c_void {
    if condition.is_null() || unsafe { reml_get_type_tag(condition) } != REML_TAG_BOOL {
        return std::ptr::null_mut();
    }
    if unsafe { reml_unbox_bool(condition) } {
        return unsafe { reml_adt_new(RESULT_TAG_OK, std::ptr::null_mut()) };
    }
    unsafe { error_thunk_result(error, NullErrorOutcome::Preserve) }
}

#[export_name = "reml_std_errors_ensure_not_null_v1"]
pub extern "C" fn reml_std_errors_ensure_not_null_v1(
    value: *mut c_void,
    error: *mut c_void,
) -> *mut c_void {
    if !value.is_null() {
        return unsafe { result_with_owned_payload(RESULT_TAG_OK, value) };
    }
    unsafe { error_thunk_result(error, NullErrorOutcome::Preserve) }
}

#[export_name = "reml_std_errors_result_err_v1"]
pub extern "C" fn reml_std_errors_result_err_v1(error: *mut c_void) -> *mut c_void {
    unsafe { result_with_owned_payload(RESULT_TAG_ERR, error) }
}

#[export_name = "reml_std_errors_result_and_then_v1"]
pub extern "C" fn reml_std_errors_result_and_then_v1(
    result: *mut c_void,
    closure: *mut c_void,
) -> *mut c_void {
    match result_callback_input(result, RESULT_TAG_ERR, RESULT_TAG_OK) {
        ResultCallbackInput::PassThrough => result,
        ResultCallbackInput::Invalid => {
            unsafe { dec_ref(result) };
            std::ptr::null_mut()
        }
        ResultCallbackInput::Invoke(payload) => unsafe {
            call_with_owned_argument(closure, payload, result)
        },
    }
}

#[export_name = "reml_std_errors_result_is_err_v1"]
pub extern "C" fn reml_std_errors_result_is_err_v1(result: *mut c_void) -> *mut c_void {
    unsafe { reml_box_bool(reml_is_ctor_tag(result, RESULT_TAG_ERR) as u8) }
}

#[export_name = "reml_std_errors_result_is_ok_v1"]
pub extern "C" fn reml_std_errors_result_is_ok_v1(result: *mut c_void) -> *mut c_void {
    unsafe { reml_box_bool(reml_is_ctor_tag(result, RESULT_TAG_OK) as u8) }
}

#[export_name = "reml_std_errors_result_ok_v1"]
pub extern "C" fn reml_std_errors_result_ok_v1(value: *mut c_void) -> *mut c_void {
    unsafe { result_with_owned_payload(RESULT_TAG_OK, value) }
}

#[export_name = "reml_std_errors_result_map_v1"]
pub extern "C" fn reml_std_errors_result_map_v1(
    result: *mut c_void,
    closure: *mut c_void,
) -> *mut c_void {
    unsafe { map_result_owned(result, closure, RESULT_TAG_ERR, RESULT_TAG_OK) }
}

#[export_name = "reml_std_errors_result_map_error_v1"]
pub extern "C" fn reml_std_errors_result_map_error_v1(
    result: *mut c_void,
    closure: *mut c_void,
) -> *mut c_void {
    unsafe { map_result_owned(result, closure, RESULT_TAG_OK, RESULT_TAG_ERR) }
}

#[export_name = "reml_std_errors_result_unwrap_or_v1"]
pub extern "C" fn reml_std_errors_result_unwrap_or_v1(
    result: *mut c_void,
    fallback: *mut c_void,
) -> *mut c_void {
    if unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) } {
        let payload = unsafe { reml_adt_payload(result) };
        unsafe {
            inc_ref(payload);
            dec_ref(result);
            dec_ref(fallback);
        }
        return payload;
    }
    if unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) } {
        unsafe { dec_ref(result) };
        return fallback;
    }
    unsafe {
        dec_ref(result);
        dec_ref(fallback);
    }
    std::ptr::null_mut()
}

enum NullErrorOutcome {
    Reject,
    Preserve,
}

unsafe fn result_with_owned_payload(tag: i32, payload: *mut c_void) -> *mut c_void {
    let result = unsafe { reml_adt_new(tag, payload) };
    unsafe { dec_ref(payload) };
    result
}

unsafe fn error_thunk_result(error: *mut c_void, null_outcome: NullErrorOutcome) -> *mut c_void {
    let error = unsafe { reml_call(error, 0, std::ptr::null_mut()) };
    if error.is_null() && matches!(null_outcome, NullErrorOutcome::Reject) {
        return std::ptr::null_mut();
    }
    let result = unsafe { reml_adt_new(RESULT_TAG_ERR, error) };
    if !error.is_null() {
        unsafe { dec_ref(error) };
    }
    result
}

unsafe fn call_with_owned_argument(
    closure: *mut c_void,
    argument: *mut c_void,
    owner: *mut c_void,
) -> *mut c_void {
    let mut arguments = [argument];
    let mapped = unsafe { reml_call(closure, 1, arguments.as_mut_ptr()) };
    unsafe { dec_ref(owner) };
    mapped
}

enum ResultCallbackInput {
    PassThrough,
    Invalid,
    Invoke(*mut c_void),
}

fn result_callback_input(
    result: *mut c_void,
    pass_tag: i32,
    mapped_tag: i32,
) -> ResultCallbackInput {
    if unsafe { reml_is_ctor_tag(result, pass_tag) } {
        return ResultCallbackInput::PassThrough;
    }
    if !unsafe { reml_is_ctor_tag(result, mapped_tag) } {
        return ResultCallbackInput::Invalid;
    }
    ResultCallbackInput::Invoke(unsafe { reml_adt_payload(result) })
}

unsafe fn map_result_owned(
    result: *mut c_void,
    closure: *mut c_void,
    pass_tag: i32,
    mapped_tag: i32,
) -> *mut c_void {
    match result_callback_input(result, pass_tag, mapped_tag) {
        ResultCallbackInput::PassThrough => result,
        ResultCallbackInput::Invalid => {
            unsafe { dec_ref(result) };
            std::ptr::null_mut()
        }
        ResultCallbackInput::Invoke(payload) => {
            let mapped = unsafe { call_with_owned_argument(closure, payload, result) };
            if mapped.is_null() {
                return std::ptr::null_mut();
            }
            unsafe { result_with_owned_payload(mapped_tag, mapped) }
        }
    }
}

#[cfg(test)]
mod adt_callback_boundary_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "C" {
        fn reml_closure_new(env: *mut c_void, code: *mut c_void) -> *mut c_void;
    }
    unsafe extern "C" fn identity(
        _env: *mut c_void,
        count: i64,
        arguments: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(count, 1);
        CALLS.fetch_add(1, Ordering::SeqCst);
        let value = unsafe { *arguments };
        unsafe { inc_ref(value) };
        value
    }
    unsafe extern "C" fn null_callback(
        _env: *mut c_void,
        _count: i64,
        _arguments: *mut *mut c_void,
    ) -> *mut c_void {
        CALLS.fetch_add(1, Ordering::SeqCst);
        std::ptr::null_mut()
    }

    #[test]
    fn option_callbacks_distinguish_wrapping_from_chaining() {
        unsafe extern "C" fn return_none(
            _env: *mut c_void,
            count: i64,
            arguments: *mut *mut c_void,
        ) -> *mut c_void {
            assert_eq!(count, 1);
            assert!((unsafe { *arguments }).is_null());
            std::ptr::null_mut()
        }

        unsafe {
            let none = reml_std_errors_option_none_v1();
            let some_none = reml_std_errors_option_some_v1(none);
            assert!(!some_none.is_null());
            let closure = reml_closure_new(none, return_none as *mut c_void);
            let mapped = reml_std_errors_option_map_v1(some_none, closure);
            assert!(!mapped.is_null());
            assert!(reml_option_payload(mapped).is_null());
            let result = reml_std_errors_option_ok_or_v1(mapped, none);
            assert!(reml_is_ctor_tag(result, RESULT_TAG_OK));
            assert!(reml_adt_payload(result).is_null());
            dec_ref(result);
            let some_none = reml_std_errors_option_some_v1(none);
            assert!(!some_none.is_null());
            let chained = reml_std_errors_option_and_then_v1(some_none, closure);
            assert!(chained.is_null());
            dec_ref(closure);
        }
    }

    #[test]
    fn adt_preserves_callback_counts_null_results_type_checks_and_ownership_transfer() {
        unsafe {
            CALLS.store(0, Ordering::SeqCst);
            let closure = reml_closure_new(std::ptr::null_mut(), identity as *mut c_void);
            let null = reml_closure_new(std::ptr::null_mut(), null_callback as *mut c_void);
            assert!(reml_std_errors_option_map_v1(std::ptr::null_mut(), closure).is_null());
            assert!(reml_std_errors_option_and_then_v1(std::ptr::null_mut(), closure).is_null());
            assert_eq!(CALLS.load(Ordering::SeqCst), 0);
            let mapped = reml_std_errors_option_map_v1(crate::reml_box_i64(11), closure);
            assert_eq!(crate::reml_unbox_i64(mapped), 11);
            dec_ref(mapped);
            let ok = reml_std_errors_option_ok_or_v1(crate::reml_box_i64(12), null);
            assert!(reml_is_ctor_tag(ok, RESULT_TAG_OK));
            assert_eq!(CALLS.load(Ordering::SeqCst), 1);
            dec_ref(ok);
            assert!(reml_std_errors_option_ok_or_v1(std::ptr::null_mut(), null).is_null());
            assert_eq!(CALLS.load(Ordering::SeqCst), 2);
            let false_value = crate::reml_box_bool(0);
            let ensured = reml_std_errors_ensure_v1(false_value, null);
            assert!(reml_is_ctor_tag(ensured, RESULT_TAG_ERR));
            assert!(reml_adt_payload(ensured).is_null());
            dec_ref(ensured);
            dec_ref(false_value);
            let absent = reml_std_errors_ensure_not_null_v1(std::ptr::null_mut(), null);
            assert!(reml_is_ctor_tag(absent, RESULT_TAG_ERR));
            assert!(reml_adt_payload(absent).is_null());
            dec_ref(absent);
            assert_eq!(CALLS.load(Ordering::SeqCst), 4);
            let wrong = crate::reml_box_i64(1);
            assert!(reml_std_errors_ensure_v1(wrong, null).is_null());
            dec_ref(wrong);
            let err = reml_std_errors_result_err_v1(crate::reml_box_i64(13));
            assert_eq!(reml_std_errors_result_map_v1(err, closure), err);
            assert_eq!(reml_std_errors_result_and_then_v1(err, closure), err);
            dec_ref(err);
            assert_eq!(CALLS.load(Ordering::SeqCst), 4);
            let ok = reml_std_errors_result_ok_v1(crate::reml_box_i64(14));
            let mapped = reml_std_errors_result_map_v1(ok, closure);
            assert_eq!(crate::reml_unbox_i64(reml_adt_payload(mapped)), 14);
            let chained = reml_std_errors_result_and_then_v1(mapped, closure);
            assert_eq!(crate::reml_unbox_i64(chained), 14);
            dec_ref(chained);
            let err = reml_std_errors_result_err_v1(crate::reml_box_i64(15));
            let mapped = reml_std_errors_result_map_error_v1(err, closure);
            assert!(reml_is_ctor_tag(mapped, RESULT_TAG_ERR));
            assert_eq!(crate::reml_unbox_i64(reml_adt_payload(mapped)), 15);
            dec_ref(mapped);
            let ok = reml_std_errors_result_ok_v1(crate::reml_box_i64(16));
            assert_eq!(reml_std_errors_result_map_error_v1(ok, closure), ok);
            dec_ref(ok);
            assert_eq!(CALLS.load(Ordering::SeqCst), 7);
            for function in [
                reml_std_errors_result_map_v1,
                reml_std_errors_result_map_error_v1,
                reml_std_errors_result_and_then_v1,
            ] {
                assert!(function(crate::reml_adt_new(99, std::ptr::null_mut()), closure).is_null());
            }
            assert_eq!(CALLS.load(Ordering::SeqCst), 7);
            assert!(reml_std_errors_result_map_v1(
                reml_std_errors_result_ok_v1(crate::reml_box_i64(17)),
                null
            )
            .is_null());
            assert_eq!(CALLS.load(Ordering::SeqCst), 8);
            dec_ref(closure);
            dec_ref(null);
        }
    }
}
