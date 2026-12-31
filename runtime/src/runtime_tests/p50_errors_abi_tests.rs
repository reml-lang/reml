use super::*;

static ENSURE_ERROR_CALLS: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" {
    fn reml_closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
}

unsafe extern "C" fn ensure_error(
    _environment: *mut c_void,
    argument_count: i64,
    _arguments: *mut *mut c_void,
) -> *mut c_void {
    assert_eq!(argument_count, 0);
    ENSURE_ERROR_CALLS.fetch_add(1, Ordering::SeqCst);
    unsafe { reml_box_i64(99) }
}

unsafe fn boxed(text: &str) -> *mut c_void {
    unsafe { runtime_box_string(text) }
}

fn abi(text: &'static str) -> crate::parse::ffi::reml_string_t {
    crate::parse::ffi::reml_string_t {
        data: text.as_ptr(),
        length: text.len() as i64,
    }
}

unsafe fn field(record: *mut c_void, index: usize, count: usize) -> *mut c_void {
    unsafe { p50_errors_record_fields(record, count) }.expect("record shape")[index]
}

#[test]
fn p50_errors_diagnostic_abi_preserves_dictionary_ownership_and_policy() {
    unsafe {
        let source = boxed("secret detail");
        let diagnostic = reml_std_errors_diagnostic_from_error_v1(source, 0);
        assert_eq!(
            crate::capability_abi_decode::capability_abi_string_from_ptr(field(
                diagnostic,
                2,
                crate::diagnostic_payload_abi::PUBLIC_DIAGNOSTIC_FIELDS
            ))
            .as_deref(),
            Some("secret detail")
        );

        let compact_style = reml_adt_new(1, std::ptr::null_mut());
        let compact = reml_std_errors_diagnostic_render_v1(diagnostic, compact_style);
        assert_eq!(
            runtime_string_from_abi(compact),
            "errors.from_str: secret detail"
        );
        reml_string_release(compact);
        dec_ref(compact_style);

        let strict_policy = reml_adt_new(2, std::ptr::null_mut());
        let redacted = reml_std_errors_diagnostic_redact_v1(diagnostic, strict_policy);
        assert_eq!(
            crate::capability_abi_decode::capability_abi_string_from_ptr(field(
                redacted,
                2,
                crate::diagnostic_payload_abi::PUBLIC_DIAGNOSTIC_FIELDS
            ))
            .as_deref(),
            Some("[redacted]")
        );
        dec_ref(strict_policy);

        let cause = reml_std_errors_diagnostic_from_error_v1(boxed("root cause"), 0);
        let combined = reml_std_errors_diagnostic_with_cause_v1(redacted, cause);
        assert_eq!(
            crate::capability_abi_decode::capability_abi_string_from_ptr(field(
                combined,
                2,
                crate::diagnostic_payload_abi::PUBLIC_DIAGNOSTIC_FIELDS
            ))
            .as_deref(),
            Some("[redacted]")
        );
        dec_ref(combined);
    }
}

#[test]
fn p50_errors_collect_error_diagnostic_keeps_the_message() {
    unsafe {
        let failure = crate::collections_error_abi::runtime_collect_error(2, "duplicate");
        let error = reml_adt_payload(failure);
        let diagnostic = crate::errors_diagnostic_abi::reml_diagnostic_from_collect_error(error);
        dec_ref(failure);
        assert_eq!(
            crate::capability_abi_decode::capability_abi_string_from_ptr(field(
                diagnostic,
                2,
                crate::diagnostic_payload_abi::PUBLIC_DIAGNOSTIC_FIELDS
            ))
            .as_deref(),
            Some("duplicate")
        );
        dec_ref(diagnostic);
    }
}

#[test]
fn p50_errors_second_diagnostic_abi_preserves_every_field() {
    unsafe {
        let diagnostic = reml_std_errors_diagnostic_from_error_v1(boxed("context source"), 0);
        let json = boxed("request-42");
        let contextual =
            reml_std_errors_diagnostic_with_context_v1(diagnostic, abi("request_id"), json);
        assert_eq!(
            crate::capability_abi_decode::capability_abi_string_from_ptr(field(
                contextual,
                2,
                crate::diagnostic_payload_abi::PUBLIC_DIAGNOSTIC_FIELDS
            ))
            .as_deref(),
            Some("context source")
        );
        assert!(!field(
            contextual,
            19,
            crate::diagnostic_payload_abi::PUBLIC_DIAGNOSTIC_FIELDS
        )
        .is_null());
        dec_ref(json);

        let span = reml_adt_new(7, std::ptr::null_mut());
        let sourced = reml_std_errors_diagnostic_with_source_v1(contextual, span);
        assert_eq!(
            field(
                sourced,
                9,
                crate::diagnostic_payload_abi::PUBLIC_DIAGNOSTIC_FIELDS
            ),
            span
        );
        assert_eq!(
            crate::capability_abi_decode::capability_abi_string_from_ptr(field(
                sourced,
                2,
                crate::diagnostic_payload_abi::PUBLIC_DIAGNOSTIC_FIELDS
            ))
            .as_deref(),
            Some("context source")
        );
        dec_ref(span);
        dec_ref(sourced);
    }
}

#[test]
fn p50_errors_second_core_adt_abi_preserves_option_and_result_representations() {
    unsafe {
        assert!(reml_std_errors_option_none_v1().is_null());

        let some_payload = boxed("some");
        let some = reml_std_errors_option_some_v1(some_payload);
        assert_eq!(
            crate::capability_abi_decode::capability_abi_string_from_ptr(some).as_deref(),
            Some("some")
        );
        dec_ref(some);

        let error = boxed("error");
        let result = reml_std_errors_result_err_v1(error);
        assert!(reml_is_ctor_tag(result, RESULT_TAG_ERR));
        assert_eq!(
            crate::capability_abi_decode::capability_abi_string_from_ptr(reml_adt_payload(result))
                .as_deref(),
            Some("error")
        );
        dec_ref(result);
    }
}

#[test]
fn p50_errors_third_result_tag_and_unwrap_or_preserve_ownership() {
    unsafe {
        let ok = reml_std_errors_result_ok_v1(boxed("value"));
        let is_ok = reml_std_errors_result_is_ok_v1(ok);
        let is_err = reml_std_errors_result_is_err_v1(ok);
        assert!(reml_unbox_bool(is_ok));
        assert!(!reml_unbox_bool(is_err));
        dec_ref(is_ok);
        dec_ref(is_err);

        let selected = reml_std_errors_result_unwrap_or_v1(ok, boxed("fallback"));
        assert_eq!(
            crate::capability_abi_decode::capability_abi_string_from_ptr(selected).as_deref(),
            Some("value")
        );
        dec_ref(selected);

        let err = reml_std_errors_result_err_v1(boxed("failure"));
        let fallback = reml_std_errors_result_unwrap_or_v1(err, boxed("fallback"));
        assert_eq!(
            crate::capability_abi_decode::capability_abi_string_from_ptr(fallback).as_deref(),
            Some("fallback")
        );
        dec_ref(fallback);
    }
}

#[test]
fn p50_errors_ensure_evaluates_error_thunk_once_only_on_failure() {
    unsafe {
        ENSURE_ERROR_CALLS.store(0, Ordering::SeqCst);
        let closure = reml_closure_new(std::ptr::null_mut(), ensure_error as *mut c_void);

        let condition = reml_box_bool(1);
        let success = reml_std_errors_ensure_v1(condition, closure);
        assert!(reml_is_ctor_tag(success, RESULT_TAG_OK));
        assert_eq!(ENSURE_ERROR_CALLS.load(Ordering::SeqCst), 0);
        dec_ref(condition);
        dec_ref(success);

        let some = boxed("value");
        let present = reml_std_errors_ensure_not_null_v1(some, closure);
        assert!(reml_is_ctor_tag(present, RESULT_TAG_OK));
        assert_eq!(ENSURE_ERROR_CALLS.load(Ordering::SeqCst), 0);
        dec_ref(present);

        let condition = reml_box_bool(0);
        let failure = reml_std_errors_ensure_v1(condition, closure);
        assert!(reml_is_ctor_tag(failure, RESULT_TAG_ERR));
        assert_eq!(reml_unbox_i64(reml_adt_payload(failure)), 99);
        assert_eq!(ENSURE_ERROR_CALLS.load(Ordering::SeqCst), 1);
        dec_ref(condition);
        dec_ref(failure);

        let missing = reml_std_errors_ensure_not_null_v1(std::ptr::null_mut(), closure);
        assert!(reml_is_ctor_tag(missing, RESULT_TAG_ERR));
        assert_eq!(reml_unbox_i64(reml_adt_payload(missing)), 99);
        assert_eq!(ENSURE_ERROR_CALLS.load(Ordering::SeqCst), 2);
        dec_ref(missing);
        dec_ref(closure);
    }
}
