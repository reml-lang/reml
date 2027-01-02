//! `std.os.signal` ABI: boxed errors, process signals, and subscription handles.
use super::{
    config_i64_from_value, dec_ref, ok_result, p50_cancellation_from_value, p50_cancellation_owner,
    p50_wait_cancelled, reml_adt_new, reml_box_i64, reml_foreign_owner_new,
    reml_foreign_owner_payload_for, reml_record_from, reml_result_err_payload, runtime_box_string,
    runtime_set_values,
};
use crate::runtime::{SignalError, SignalErrorKind};
use crate::system::signal::{raise, send, subscribe, SignalSubscription, TERMINATION_SIGNALS};
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::null_mut;

type Value = *mut c_void;

fn signal_error_kind_tag(kind: SignalErrorKind) -> i32 {
    match kind {
        SignalErrorKind::Unsupported => 0,
        SignalErrorKind::PermissionDenied => 1,
        SignalErrorKind::TimedOut => 2,
        SignalErrorKind::InvalidSignal => 3,
        SignalErrorKind::RuntimeFailure => 4,
    }
}

unsafe fn runtime_box_signal_error(error: &SignalError) -> Value {
    let kind = unsafe { reml_adt_new(signal_error_kind_tag(error.kind), null_mut()) };
    let message = unsafe { runtime_box_string(&error.message) };
    let mut fields = [kind, message];
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(kind);
        dec_ref(message);
    }
    record
}

fn guarded(operation: impl FnOnce() -> Result<Value, SignalError>) -> Value {
    let result = catch_unwind(AssertUnwindSafe(operation)).unwrap_or_else(|_| {
        Err(SignalError::new(
            SignalErrorKind::RuntimeFailure,
            "signal provider panicked",
        ))
    });
    match result {
        Ok(value) => ok_result(value),
        Err(error) => unsafe { reml_result_err_payload(runtime_box_signal_error(&error)) },
    }
}

fn unit(result: Result<(), SignalError>) -> Result<Value, SignalError> {
    result.map(|()| null_mut())
}

#[export_name = "reml_std_platform_system_signal_raise_v1"]
pub extern "C" fn reml_platform_system_signal_raise_v1(signal: i64) -> *mut c_void {
    guarded(|| unit(raise(signal)))
}

#[export_name = "reml_std_platform_system_signal_send_v1"]
pub extern "C" fn reml_platform_system_signal_send_v1(
    pid: *mut c_void,
    signal: i64,
) -> *mut c_void {
    let pid = unsafe { crate::native_value_access::process_id_from_value(pid) };
    guarded(|| unit(send(pid, signal)))
}

extern "C" fn release_subscription(payload: *mut c_void) {
    drop(unsafe { Box::from_raw(payload.cast::<SignalSubscription>()) });
}

fn subscription_owner(subscription: SignalSubscription) -> Value {
    let payload = Box::into_raw(Box::new(subscription)).cast();
    unsafe { reml_foreign_owner_new(payload, release_subscription as *mut c_void) }
}

fn subscription(value: Value) -> Result<&'static SignalSubscription, SignalError> {
    let payload =
        unsafe { reml_foreign_owner_payload_for(value, release_subscription as *mut c_void) };
    unsafe { payload.cast::<SignalSubscription>().as_ref() }.ok_or_else(|| {
        SignalError::new(
            SignalErrorKind::RuntimeFailure,
            "subscription handle is invalid",
        )
    })
}

#[no_mangle]
pub extern "C" fn reml_std_platform_system_signal_subscribe_v1(signals: Value) -> Value {
    guarded(|| {
        let invalid = |message| SignalError::new(SignalErrorKind::InvalidSignal, message);
        let signals = unsafe { runtime_set_values(signals) }
            .ok_or_else(|| invalid("signals is not a Set<Signal>"))?
            .iter()
            .map(|value| unsafe { config_i64_from_value(*value) })
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| invalid("signal set contains a non-Signal value"))?;
        subscribe(signals).map(subscription_owner)
    })
}

#[no_mangle]
pub extern "C" fn reml_std_platform_system_signal_termination_v1() -> Value {
    guarded(|| subscribe(TERMINATION_SIGNALS.to_vec()).map(subscription_owner))
}

#[no_mangle]
pub extern "C" fn reml_std_platform_system_signal_cancellation_v1(value: Value) -> Value {
    subscription(value).map_or(null_mut(), |subscription| {
        p50_cancellation_owner(subscription.closed())
    })
}

#[no_mangle]
pub extern "C" fn reml_std_platform_system_signal_receive_v1(
    value: Value,
    cancellation: Value,
) -> Value {
    guarded(|| {
        let subscription = subscription(value)?;
        if p50_cancellation_from_value(cancellation).is_none() {
            return Err(SignalError::new(
                SignalErrorKind::RuntimeFailure,
                "cancellation handle is invalid",
            ));
        }
        subscription
            .receive(|| p50_wait_cancelled(cancellation))
            .map(|signal| unsafe { reml_box_i64(signal) })
    })
}

#[no_mangle]
pub extern "C" fn reml_std_platform_system_signal_restore_v1(value: Value, signal: i64) -> Value {
    guarded(|| unit(subscription(value)?.restore(signal)))
}

#[no_mangle]
pub extern "C" fn reml_std_platform_system_signal_close_v1(value: Value) -> Value {
    guarded(|| unit(subscription(value)?.close()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config_string_from_value, p50_errors_record_fields, reml_adt_payload, reml_is_ctor_tag,
        reml_unbox_i64, RESULT_TAG_ERR, RESULT_TAG_OK,
    };

    fn expect_error(result: Value, kind: SignalErrorKind, message: &str) {
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
        let fields =
            unsafe { p50_errors_record_fields(reml_adt_payload(result), 2) }.expect("SignalError");
        assert!(unsafe { reml_is_ctor_tag(fields[0], signal_error_kind_tag(kind)) });
        assert_eq!(
            unsafe { config_string_from_value(fields[1]) }
                .unwrap()
                .as_deref(),
            Some(message)
        );
        unsafe { dec_ref(result) };
    }

    fn expect_ok(result: Value) -> Value {
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
        unsafe { reml_adt_payload(result) }
    }

    #[test]
    fn signal_error_preserves_kind_tags_and_message_fields() {
        for (tag, kind) in [
            SignalErrorKind::Unsupported,
            SignalErrorKind::PermissionDenied,
            SignalErrorKind::TimedOut,
            SignalErrorKind::InvalidSignal,
            SignalErrorKind::RuntimeFailure,
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(signal_error_kind_tag(kind), tag as i32);
            expect_error(guarded(|| Err(SignalError::new(kind, "msg"))), kind, "msg");
        }
    }

    #[test]
    fn raise_and_send_reject_unusable_input() {
        let _guard = crate::test_support::lock();
        let unsupported = "unsupported signal number: 999";
        expect_error(
            reml_platform_system_signal_raise_v1(999),
            SignalErrorKind::InvalidSignal,
            unsupported,
        );
        let pid = unsafe { reml_box_i64(i64::from(std::process::id())) };
        expect_error(
            reml_platform_system_signal_send_v1(pid, 999),
            SignalErrorKind::InvalidSignal,
            unsupported,
        );
        let without_pid = reml_platform_system_signal_send_v1(null_mut(), 15);
        assert!(unsafe { reml_is_ctor_tag(without_pid, RESULT_TAG_ERR) });
        unsafe {
            dec_ref(pid);
            dec_ref(without_pid);
        }
    }

    #[cfg(unix)]
    #[test]
    fn subscription_receives_a_raised_signal_and_rejects_use_after_close() {
        let _guard = crate::test_support::lock();
        let token = p50_cancellation_owner(Default::default());
        let result = reml_std_platform_system_signal_termination_v1();
        let handle = expect_ok(result);
        let closed = reml_std_platform_system_signal_cancellation_v1(handle);
        assert!(!crate::p50_cancellation_requested(closed));

        let raised = reml_platform_system_signal_raise_v1(15);
        expect_ok(raised);
        let received = reml_std_platform_system_signal_receive_v1(handle, token);
        assert_eq!(unsafe { reml_unbox_i64(expect_ok(received)) }, 15);
        expect_error(
            reml_std_platform_system_signal_receive_v1(handle, null_mut()),
            SignalErrorKind::RuntimeFailure,
            "cancellation handle is invalid",
        );
        let restored = reml_std_platform_system_signal_restore_v1(handle, 2);
        expect_ok(restored);

        let close = reml_std_platform_system_signal_close_v1(handle);
        expect_ok(close);
        assert!(crate::p50_cancellation_requested(closed));
        for result in [
            reml_std_platform_system_signal_close_v1(handle),
            reml_std_platform_system_signal_receive_v1(handle, token),
            reml_std_platform_system_signal_restore_v1(handle, 15),
        ] {
            expect_error(
                result,
                SignalErrorKind::RuntimeFailure,
                "subscription is closed",
            );
        }
        for value in [token, result, closed, raised, received, restored, close] {
            unsafe { dec_ref(value) };
        }
    }

    #[test]
    fn subscribe_rejects_values_that_are_not_signal_sets_or_handles() {
        expect_error(
            reml_std_platform_system_signal_subscribe_v1(null_mut()),
            SignalErrorKind::InvalidSignal,
            "signals is not a Set<Signal>",
        );
        let invalid = crate::collections_set_abi::collections_set_into_ptr(
            vec![unsafe { runtime_box_string("bad") }],
            false,
        );
        expect_error(
            reml_std_platform_system_signal_subscribe_v1(invalid),
            SignalErrorKind::InvalidSignal,
            "signal set contains a non-Signal value",
        );
        expect_error(
            reml_std_platform_system_signal_close_v1(invalid),
            SignalErrorKind::RuntimeFailure,
            "subscription handle is invalid",
        );
        unsafe { dec_ref(invalid) };
    }
}
