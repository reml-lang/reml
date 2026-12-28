//! Thin Rust wrappers for `std.errors` Option/Result ABI implemented in `std_errors_adt_exports.c`.
use std::ffi::c_void;

unsafe extern "C" {
    #[link_name = "reml_std_errors_option_none_v1"]
    fn c_reml_std_errors_option_none_v1() -> *mut c_void;
    #[link_name = "reml_std_errors_option_some_v1"]
    fn c_reml_std_errors_option_some_v1(value: *mut c_void) -> *mut c_void;
    #[link_name = "reml_std_errors_option_map_v1"]
    fn c_reml_std_errors_option_map_v1(option: *mut c_void, closure: *mut c_void) -> *mut c_void;
    #[link_name = "reml_std_errors_option_and_then_v1"]
    fn c_reml_std_errors_option_and_then_v1(
        option: *mut c_void,
        closure: *mut c_void,
    ) -> *mut c_void;
    #[link_name = "reml_std_errors_option_ok_or_v1"]
    fn c_reml_std_errors_option_ok_or_v1(option: *mut c_void, error: *mut c_void) -> *mut c_void;
    #[link_name = "reml_std_errors_ensure_v1"]
    fn c_reml_std_errors_ensure_v1(condition: *mut c_void, error: *mut c_void) -> *mut c_void;
    #[link_name = "reml_std_errors_ensure_not_null_v1"]
    fn c_reml_std_errors_ensure_not_null_v1(value: *mut c_void, error: *mut c_void)
        -> *mut c_void;
    #[link_name = "reml_std_errors_result_err_v1"]
    fn c_reml_std_errors_result_err_v1(error: *mut c_void) -> *mut c_void;
    #[link_name = "reml_std_errors_result_and_then_v1"]
    fn c_reml_std_errors_result_and_then_v1(
        result: *mut c_void,
        closure: *mut c_void,
    ) -> *mut c_void;
    #[link_name = "reml_std_errors_result_is_err_v1"]
    fn c_reml_std_errors_result_is_err_v1(result: *mut c_void) -> *mut c_void;
    #[link_name = "reml_std_errors_result_is_ok_v1"]
    fn c_reml_std_errors_result_is_ok_v1(result: *mut c_void) -> *mut c_void;
    #[link_name = "reml_std_errors_result_ok_v1"]
    fn c_reml_std_errors_result_ok_v1(value: *mut c_void) -> *mut c_void;
    #[link_name = "reml_std_errors_result_map_v1"]
    fn c_reml_std_errors_result_map_v1(result: *mut c_void, closure: *mut c_void) -> *mut c_void;
    #[link_name = "reml_std_errors_result_map_error_v1"]
    fn c_reml_std_errors_result_map_error_v1(
        result: *mut c_void,
        closure: *mut c_void,
    ) -> *mut c_void;
    #[link_name = "reml_std_errors_result_unwrap_or_v1"]
    fn c_reml_std_errors_result_unwrap_or_v1(
        result: *mut c_void,
        fallback: *mut c_void,
    ) -> *mut c_void;
}

pub extern "C" fn reml_std_errors_option_none_v1() -> *mut c_void {
    unsafe { c_reml_std_errors_option_none_v1() }
}

pub extern "C" fn reml_std_errors_option_some_v1(value: *mut c_void) -> *mut c_void {
    unsafe { c_reml_std_errors_option_some_v1(value) }
}

pub extern "C" fn reml_std_errors_option_map_v1(
    option: *mut c_void,
    closure: *mut c_void,
) -> *mut c_void {
    unsafe { c_reml_std_errors_option_map_v1(option, closure) }
}

pub extern "C" fn reml_std_errors_option_and_then_v1(
    option: *mut c_void,
    closure: *mut c_void,
) -> *mut c_void {
    unsafe { c_reml_std_errors_option_and_then_v1(option, closure) }
}

pub extern "C" fn reml_std_errors_option_ok_or_v1(
    option: *mut c_void,
    error: *mut c_void,
) -> *mut c_void {
    unsafe { c_reml_std_errors_option_ok_or_v1(option, error) }
}

pub extern "C" fn reml_std_errors_ensure_v1(
    condition: *mut c_void,
    error: *mut c_void,
) -> *mut c_void {
    unsafe { c_reml_std_errors_ensure_v1(condition, error) }
}

pub extern "C" fn reml_std_errors_ensure_not_null_v1(
    value: *mut c_void,
    error: *mut c_void,
) -> *mut c_void {
    unsafe { c_reml_std_errors_ensure_not_null_v1(value, error) }
}

pub extern "C" fn reml_std_errors_result_err_v1(error: *mut c_void) -> *mut c_void {
    unsafe { c_reml_std_errors_result_err_v1(error) }
}

pub extern "C" fn reml_std_errors_result_and_then_v1(
    result: *mut c_void,
    closure: *mut c_void,
) -> *mut c_void {
    unsafe { c_reml_std_errors_result_and_then_v1(result, closure) }
}

pub extern "C" fn reml_std_errors_result_is_err_v1(result: *mut c_void) -> *mut c_void {
    unsafe { c_reml_std_errors_result_is_err_v1(result) }
}

pub extern "C" fn reml_std_errors_result_is_ok_v1(result: *mut c_void) -> *mut c_void {
    unsafe { c_reml_std_errors_result_is_ok_v1(result) }
}

pub extern "C" fn reml_std_errors_result_ok_v1(value: *mut c_void) -> *mut c_void {
    unsafe { c_reml_std_errors_result_ok_v1(value) }
}

pub extern "C" fn reml_std_errors_result_map_v1(
    result: *mut c_void,
    closure: *mut c_void,
) -> *mut c_void {
    unsafe { c_reml_std_errors_result_map_v1(result, closure) }
}

pub extern "C" fn reml_std_errors_result_map_error_v1(
    result: *mut c_void,
    closure: *mut c_void,
) -> *mut c_void {
    unsafe { c_reml_std_errors_result_map_error_v1(result, closure) }
}

pub extern "C" fn reml_std_errors_result_unwrap_or_v1(
    result: *mut c_void,
    fallback: *mut c_void,
) -> *mut c_void {
    unsafe { c_reml_std_errors_result_unwrap_or_v1(result, fallback) }
}

#[cfg(test)]
mod adt_callback_boundary_tests {
    use super::*;
    use crate::{
        dec_ref, inc_ref, reml_adt_payload, reml_is_ctor_tag, RESULT_TAG_ERR, RESULT_TAG_OK,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "C" {
        fn reml_closure_new(env: *mut c_void, code: *mut c_void) -> *mut c_void;
        fn reml_option_payload(option: *mut c_void) -> *mut c_void;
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
            // 関数が返した NULL は `None` か `()` を表すので、値として `Err` に入れる。
            let absent = reml_std_errors_option_ok_or_v1(std::ptr::null_mut(), null);
            assert!(reml_is_ctor_tag(absent, RESULT_TAG_ERR));
            assert!(reml_adt_payload(absent).is_null());
            dec_ref(absent);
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
            let mapped = reml_std_errors_result_map_v1(
                reml_std_errors_result_ok_v1(crate::reml_box_i64(17)),
                null,
            );
            assert!(reml_is_ctor_tag(mapped, RESULT_TAG_OK));
            assert!(reml_adt_payload(mapped).is_null());
            dec_ref(mapped);
            assert_eq!(CALLS.load(Ordering::SeqCst), 8);
            dec_ref(closure);
            dec_ref(null);
        }
    }
}
