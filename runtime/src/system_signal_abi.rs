//! System signal inputs, feature-specific time types, native detail and error values, and host integration.
use super::{
    config_i64_from_value, dec_ref, p50_errors_record_fields, reml_adt_new, reml_box_i64,
    reml_record_from, reml_result_err_payload, reml_result_ok_payload, runtime_box_string,
    runtime_json_value, runtime_set_values, runtime_timestamp_value,
};
use crate::concurrency_duration_abi::actor_duration_from_value;
use std::ffi::c_void;
fn signal_error_kind_tag(kind: crate::runtime::SignalErrorKind) -> i32 {
    match kind {
        crate::runtime::SignalErrorKind::Unsupported => 0,
        crate::runtime::SignalErrorKind::PermissionDenied => 1,
        crate::runtime::SignalErrorKind::TimedOut => 2,
        crate::runtime::SignalErrorKind::InvalidSignal => 3,
        crate::runtime::SignalErrorKind::RuntimeFailure => 4,
    }
}

pub(super) unsafe fn runtime_box_signal_error(error: &crate::runtime::SignalError) -> *mut c_void {
    let kind = unsafe { reml_adt_new(signal_error_kind_tag(error.kind), std::ptr::null_mut()) };
    let message = unsafe { runtime_box_string(&error.message) };
    let mut fields = [kind, message];
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(kind);
        dec_ref(message);
    }
    record
}

unsafe fn platform_signal_info_from_value(
    value: *mut c_void,
) -> Option<crate::runtime::SignalInfo> {
    let fields = unsafe { p50_errors_record_fields(value, 2) }?;
    let signal = unsafe { config_i64_from_value(fields[0]) }.ok()?;
    let sender = if fields[1].is_null() {
        None
    } else {
        Some(unsafe { config_i64_from_value(fields[1]) }.ok()?)
    };
    Some(crate::runtime::SignalInfo::new(signal, sender))
}

unsafe fn runtime_box_signal_info(info: crate::runtime::SignalInfo) -> *mut c_void {
    let signal = unsafe { reml_box_i64(info.signal) };
    let sender = info
        .sender
        .map_or(std::ptr::null_mut(), |pid| unsafe { reml_box_i64(pid) });
    let mut fields = [signal, sender];
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(signal);
        dec_ref(sender);
    }
    record
}

unsafe fn runtime_box_signal_detail(detail: crate::system::signal::SignalDetail) -> *mut c_void {
    let info = unsafe { runtime_box_signal_info(detail.info) };
    let timestamp = detail
        .timestamp
        .map_or(std::ptr::null_mut(), |_| runtime_timestamp_value());
    let payload = detail.payload.map_or(std::ptr::null_mut(), |value| {
        runtime_json_value(crate::data::json::Json::from_serde(value))
    });
    let source_pid = detail
        .source_pid
        .map_or(std::ptr::null_mut(), |pid| unsafe { reml_box_i64(pid) });
    let raw_code = detail
        .raw_code
        .map_or(std::ptr::null_mut(), |code| unsafe { reml_box_i64(code) });
    let mut fields = [info, timestamp, payload, source_pid, raw_code];
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    for field in fields {
        unsafe { dec_ref(field) };
    }
    record
}

#[export_name = "reml_std_platform_system_signal_from_runtime_info_v1"]
pub extern "C" fn reml_platform_system_signal_from_runtime_info_v1(
    info: *mut c_void,
) -> *mut c_void {
    let Some(info) = (unsafe { platform_signal_info_from_value(info) }) else {
        return std::ptr::null_mut();
    };
    unsafe { runtime_box_signal_detail(crate::system::signal::from_runtime_info(info)) }
}

fn platform_signal_result(result: Result<(), crate::runtime::SignalError>) -> *mut c_void {
    match result {
        Ok(()) => unsafe { reml_result_ok_payload(std::ptr::null_mut()) },
        Err(error) => unsafe { reml_result_err_payload(runtime_box_signal_error(&error)) },
    }
}

#[export_name = "reml_std_platform_system_signal_raise_v1"]
pub extern "C" fn reml_platform_system_signal_raise_v1(signal: i64) -> *mut c_void {
    platform_signal_result(crate::system::signal::raise(signal))
}

#[export_name = "reml_std_platform_system_signal_send_v1"]
pub extern "C" fn reml_platform_system_signal_send_v1(
    pid: *mut c_void,
    signal: i64,
) -> *mut c_void {
    let pid = unsafe { crate::native_value_access::process_id_from_value(pid) };
    platform_signal_result(crate::system::signal::send(pid, signal))
}

#[export_name = "reml_std_platform_system_signal_wait_v1"]
pub extern "C" fn reml_platform_system_signal_wait_v1(
    signals: *mut c_void,
    timeout: *mut c_void,
) -> *mut c_void {
    let values = match unsafe { signal_wait_values(signals) } {
        Ok(values) => values,
        Err(error) => return error,
    };
    let mut decoded = Vec::with_capacity(values.len());
    if let Err(error) = decode_wait_signals(values, &mut decoded) {
        return error;
    }
    let timeout = match decode_signal_wait_timeout(timeout) {
        Ok(timeout) => timeout,
        Err(error) => return error,
    };
    match crate::system::signal::wait(&decoded, timeout) {
        Ok(detail) => unsafe { reml_result_ok_payload(runtime_box_signal_detail(detail)) },
        Err(error) => unsafe { reml_result_err_payload(runtime_box_signal_error(&error)) },
    }
}

unsafe fn signal_wait_values<'a>(signals: *mut c_void) -> Result<&'a [*mut c_void], *mut c_void> {
    let Some(values) = (unsafe { runtime_set_values(signals) }) else {
        let error = crate::runtime::SignalError::new(
            crate::runtime::SignalErrorKind::InvalidSignal,
            "signals is not a Set<Signal>",
        );
        return Err(unsafe { reml_result_err_payload(runtime_box_signal_error(&error)) });
    };
    Ok(values)
}

fn decode_wait_signals(values: &[*mut c_void], decoded: &mut Vec<i64>) -> Result<(), *mut c_void> {
    for value in values {
        let Ok(signal) = (unsafe { config_i64_from_value(*value) }) else {
            let error = crate::runtime::SignalError::new(
                crate::runtime::SignalErrorKind::InvalidSignal,
                "signal set contains a non-Signal value",
            );
            return Err(unsafe { reml_result_err_payload(runtime_box_signal_error(&error)) });
        };
        decoded.push(signal);
    }
    Ok(())
}

#[cfg(any(feature = "time", feature = "metrics"))]
type SignalWaitTimeout = crate::time::Duration;
#[cfg(not(any(feature = "time", feature = "metrics")))]
type SignalWaitTimeout = std::time::Duration;
fn decode_signal_wait_timeout(
    timeout: *mut c_void,
) -> Result<Option<SignalWaitTimeout>, *mut c_void> {
    let timeout = if timeout.is_null() {
        None
    } else {
        let Some(timeout) = actor_duration_from_value(timeout) else {
            let error = crate::runtime::SignalError::new(
                crate::runtime::SignalErrorKind::TimedOut,
                "timeout is not a valid Duration",
            );
            return Err(unsafe { reml_result_err_payload(runtime_box_signal_error(&error)) });
        };
        #[cfg(any(feature = "time", feature = "metrics"))]
        {
            Some(crate::time::Duration::from_parts(
                i64::try_from(timeout.as_secs()).unwrap_or(i64::MAX),
                timeout.subsec_nanos() as i32,
            ))
        }
        #[cfg(not(any(feature = "time", feature = "metrics")))]
        {
            Some(timeout)
        }
    };
    Ok(timeout)
}

#[cfg(all(test, not(feature = "metrics")))]
mod signal_runtime_tests {
    use crate::runtime_abi_tests::decode_err_payload;
    #[test]
    fn platform_signal_v1_converts_records_and_rejects_invalid_input() {
        let signal = unsafe { super::reml_box_i64(15) };
        let sender = unsafe { super::reml_box_i64(4242) };
        let mut fields = [signal, sender];
        let info = unsafe { super::reml_record_from(2, fields.as_mut_ptr()) };
        let detail = super::reml_platform_system_signal_from_runtime_info_v1(info);
        let detail_fields =
            unsafe { super::p50_errors_record_fields(detail, 5) }.expect("SignalDetail record");
        let nested = unsafe { super::p50_errors_record_fields(detail_fields[0], 2) }
            .expect("nested SignalInfo record");
        assert_eq!(unsafe { crate::reml_unbox_i64(nested[0]) }, 15);
        assert_eq!(unsafe { crate::reml_unbox_i64(detail_fields[3]) }, 4242);
        unsafe {
            super::dec_ref(signal);
            super::dec_ref(sender);
            super::dec_ref(info);
            super::dec_ref(detail);
        }

        let waited =
            super::reml_platform_system_signal_wait_v1(std::ptr::null_mut(), std::ptr::null_mut());
        assert!(!decode_err_payload(waited).is_null());
        let raised = super::reml_platform_system_signal_raise_v1(999);
        assert!(!decode_err_payload(raised).is_null());
        let pid = unsafe { super::reml_box_i64(i64::from(std::process::id())) };
        let sent = super::reml_platform_system_signal_send_v1(pid, 999);
        assert!(!decode_err_payload(sent).is_null());
        let without_pid = super::reml_platform_system_signal_send_v1(std::ptr::null_mut(), 15);
        assert!(!decode_err_payload(without_pid).is_null());
        unsafe {
            super::dec_ref(pid);
            super::dec_ref(without_pid);
            super::dec_ref(waited);
            super::dec_ref(raised);
            super::dec_ref(sent);
        }
    }
}

#[cfg(test)]
mod signal_boundary_tests {
    use super::*;
    use crate::{
        config_string_from_value, reml_adt_payload, reml_is_ctor_tag, reml_unbox_i64,
        RESULT_TAG_ERR,
    };
    fn record(mut fields: Vec<*mut c_void>) -> *mut c_void {
        let value = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
        for field in fields {
            unsafe { dec_ref(field) }
        }
        value
    }
    fn error(result: *mut c_void, tag: i32, message: &str) {
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
        let error = unsafe { reml_adt_payload(result) };
        let fields = unsafe { p50_errors_record_fields(error, 2) }.unwrap();
        assert!(unsafe { reml_is_ctor_tag(fields[0], tag) });
        assert_eq!(
            unsafe { config_string_from_value(fields[1]) }
                .unwrap()
                .as_deref(),
            Some(message)
        );
        unsafe { dec_ref(result) };
    }
    #[test]
    fn signal_wait_checks_set_values_duration_and_host_support_in_order() {
        let timeout = unsafe { reml_box_i64(1) };
        error(
            reml_platform_system_signal_wait_v1(std::ptr::null_mut(), timeout),
            3,
            "signals is not a Set<Signal>",
        );
        let invalid = crate::collections_set_abi::collections_set_into_ptr(
            vec![unsafe { runtime_box_string("bad") }],
            false,
        );
        error(
            reml_platform_system_signal_wait_v1(invalid, timeout),
            3,
            "signal set contains a non-Signal value",
        );
        let empty = crate::collections_set_abi::collections_set_into_ptr(vec![], false);
        error(
            reml_platform_system_signal_wait_v1(empty, timeout),
            2,
            "timeout is not a valid Duration",
        );
        let signals = crate::collections_set_abi::collections_set_into_ptr(
            vec![unsafe { reml_box_i64(15) }],
            false,
        );
        let zero = record(vec![unsafe { reml_box_i64(0) }, unsafe { reml_box_i64(0) }]);
        #[cfg(any(feature = "time", feature = "metrics"))]
        let expected =
            crate::system::signal::wait(&[15], Some(crate::time::Duration::from_parts(0, 0)))
                .unwrap_err();
        #[cfg(not(any(feature = "time", feature = "metrics")))]
        let expected =
            crate::system::signal::wait(&[15], Some(std::time::Duration::ZERO)).unwrap_err();
        error(
            reml_platform_system_signal_wait_v1(signals, zero),
            signal_error_kind_tag(expected.kind),
            &expected.message,
        );
        unsafe {
            dec_ref(invalid);
            dec_ref(empty);
            dec_ref(signals);
            dec_ref(timeout);
            dec_ref(zero)
        };
    }
    #[test]
    fn signal_info_and_detail_preserve_optional_sender_and_native_field_order() {
        let info = record(vec![unsafe { reml_box_i64(15) }, std::ptr::null_mut()]);
        let detail = reml_platform_system_signal_from_runtime_info_v1(info);
        let fields = unsafe { p50_errors_record_fields(detail, 5) }.unwrap();
        let nested = unsafe { p50_errors_record_fields(fields[0], 2) }.unwrap();
        assert_eq!(unsafe { reml_unbox_i64(nested[0]) }, 15);
        assert!(nested[1].is_null());
        assert!(!fields[1].is_null());
        assert!(fields[2].is_null());
        assert!(fields[3].is_null());
        assert!(fields[4].is_null());
        unsafe {
            dec_ref(info);
            dec_ref(detail)
        };
        let invalid = record(vec![unsafe { reml_box_i64(15) }, unsafe {
            runtime_box_string("bad")
        }]);
        assert!(reml_platform_system_signal_from_runtime_info_v1(invalid).is_null());
        unsafe { dec_ref(invalid) };
    }
    #[test]
    fn signal_error_preserves_kind_tags_and_message_fields() {
        use crate::runtime::{SignalError, SignalErrorKind};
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
            let value = unsafe { runtime_box_signal_error(&SignalError::new(kind, "msg")) };
            let fields = unsafe { p50_errors_record_fields(value, 2) }.unwrap();
            assert!(unsafe { reml_is_ctor_tag(fields[0], tag as i32) });
            assert_eq!(
                unsafe { config_string_from_value(fields[1]) }
                    .unwrap()
                    .as_deref(),
                Some("msg")
            );
            unsafe { dec_ref(value) };
        }
    }
    #[cfg(unix)]
    #[test]
    fn profile_subscription_returns_the_same_typed_error_for_invalid_input() {
        error(
            crate::profile_system::reml_profile_system_signal_close_v1(std::ptr::null_mut()),
            4,
            "subscription is closed or foreign",
        );
    }
}
