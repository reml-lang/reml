//! Fixed native network and HTTP error payloads, ownership consumption, and tag contracts.
use super::{
    dec_ref, net_box_i64, net_box_string, reml_box_bool, reml_box_i64, reml_record_from,
    reml_result_err_payload,
};
use std::ffi::c_void;
#[derive(Clone, Copy, Debug)]
#[allow(dead_code)] // reserved stable HTTP error tags
pub(super) enum HttpErrorKindTag {
    Timeout = 0,
    ConnectionFailed = 1,
    InvalidResponse = 2,
    RedirectLoop = 3,
    BodyTooLarge = 4,
    TlsUnavailable = 5,
    ProtocolViolation = 6,
    InvalidUrl = 7,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub(super) enum HttpRequestProgressTag {
    Unknown = 0,
    NotSent = 1,
    PossiblySent = 2,
    ResponseStarted = 3,
}

#[derive(Clone, Copy)]
#[allow(dead_code)] // reserved stable network error tags
pub(super) enum NetErrorKindTag {
    DnsFailure = 0,
    ConnectionRefused = 1,
    ConnectionReset = 2,
    Timeout = 3,
    NetworkUnreachable = 4,
    InvalidAddress = 5,
    PermissionDenied = 6,
    ProtocolViolation = 7,
    Unsupported = 8,
    CapabilityDenied = 9,
}

pub(super) fn net_error_value(
    kind: NetErrorKindTag,
    message: &str,
    diagnostic_key: &str,
    retryable: bool,
    url: *mut c_void,
) -> *mut c_void {
    unsafe {
        net_error_record(
            reml_box_i64(kind as i64),
            message,
            diagnostic_key,
            retryable,
            url,
        )
    }
}

unsafe fn net_error_record(
    kind: *mut c_void,
    message: &str,
    diagnostic_key: &str,
    retryable: bool,
    url: *mut c_void,
) -> *mut c_void {
    unsafe {
        let diagnostic_key = net_box_string(diagnostic_key);
        let message = net_box_string(message);
        let retryable = reml_box_bool(if retryable { 1 } else { 0 });
        let mut fields = [diagnostic_key, kind, message, retryable, url];
        let record = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        dec_ref(diagnostic_key);
        dec_ref(kind);
        dec_ref(message);
        dec_ref(retryable);
        record
    }
}

/// `CapabilityDenied` は事前照会と同じ型の失敗を保持する。
pub(super) fn net_capability_denial_result(reason: *mut c_void, key: &str) -> *mut c_void {
    unsafe {
        let kind = crate::reml_adt_new(NetErrorKindTag::CapabilityDenied as i32, reason);
        dec_ref(reason);
        reml_result_err_payload(net_error_record(
            kind,
            "TCP connection capability check failed",
            key,
            false,
            std::ptr::null_mut(),
        ))
    }
}

/// 共有のネットワーク処理が返す旧形式の列挙値を、Remlの和型に変換する。
pub(super) fn into_source_net_result(result: *mut c_void) -> *mut c_void {
    unsafe {
        if !crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR) {
            return result;
        }
        let error = crate::reml_adt_payload(result);
        let Some(mut fields) = crate::native_value_access::p50_errors_record_fields(error, 5)
        else {
            return result;
        };
        if fields[1].is_null() || crate::reml_get_type_tag(fields[1]) != crate::REML_TAG_INT {
            return result;
        }
        let kind = crate::reml_adt_new(
            crate::reml_unbox_i64(fields[1]) as i32,
            std::ptr::null_mut(),
        );
        fields[1] = kind;
        let error = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        dec_ref(kind);
        dec_ref(result);
        reml_result_err_payload(error)
    }
}
pub(super) fn net_error_result(
    kind: NetErrorKindTag,
    message: &str,
    diagnostic_key: &str,
    retryable: bool,
    url: *mut c_void,
) -> *mut c_void {
    unsafe {
        reml_result_err_payload(net_error_value(
            kind,
            message,
            diagnostic_key,
            retryable,
            url,
        ))
    }
}
pub(super) fn http_error_result(
    kind: HttpErrorKindTag,
    message: &str,
    diagnostic_key: &str,
    status: Option<i64>,
    cause: *mut c_void,
) -> *mut c_void {
    http_exchange_error(
        kind,
        message,
        diagnostic_key,
        status,
        cause,
        HttpRequestProgressTag::Unknown,
        std::ptr::null_mut(),
    )
}

pub(super) fn http_not_sent_error_result(
    kind: HttpErrorKindTag,
    message: &str,
    diagnostic_key: &str,
    status: Option<i64>,
    cause: *mut c_void,
) -> *mut c_void {
    http_exchange_error(
        kind,
        message,
        diagnostic_key,
        status,
        cause,
        HttpRequestProgressTag::NotSent,
        std::ptr::null_mut(),
    )
}

/// `cause` の所有参照を受け取り、`response_headers` は借用してレコードに保持する。
pub(super) fn http_exchange_error(
    kind: HttpErrorKindTag,
    message: &str,
    diagnostic_key: &str,
    status: Option<i64>,
    cause: *mut c_void,
    progress: HttpRequestProgressTag,
    response_headers: *mut c_void,
) -> *mut c_void {
    unsafe {
        let diagnostic_key = net_box_string(diagnostic_key);
        let kind = reml_box_i64(kind as i64);
        let message = net_box_string(message);
        let status = status.map_or(std::ptr::null_mut(), |value| net_box_i64(value));
        let progress = crate::reml_adt_new(progress as i32, std::ptr::null_mut());
        // 既存ネイティブ成果物で使う先頭5フィールドの位置を保つ。
        let mut fields = [
            cause,
            diagnostic_key,
            kind,
            message,
            status,
            progress,
            response_headers,
        ];
        let record = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        if !cause.is_null() {
            dec_ref(cause);
        }
        dec_ref(diagnostic_key);
        dec_ref(kind);
        dec_ref(message);
        dec_ref(progress);
        if !status.is_null() {
            dec_ref(status);
        }
        reml_result_err_payload(record)
    }
}

#[cfg(test)]
mod error_boundary_tests {
    use super::*;
    use crate::{
        net_field_ptr, net_string_from_value, reml_adt_payload, reml_foreign_owner_new,
        reml_unbox_i64,
    };
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    extern "C" fn release(payload: *mut c_void) {
        let counter = unsafe { Box::from_raw(payload as *mut Arc<AtomicUsize>) };
        counter.fetch_add(1, Ordering::Relaxed);
    }

    #[test]
    fn appended_http_details_keep_legacy_status_and_own_the_response_headers() {
        let released = Arc::new(AtomicUsize::new(0));
        let payload = Box::into_raw(Box::new(released.clone())).cast();
        let headers = unsafe { reml_foreign_owner_new(payload, release as *mut c_void) };
        let result = http_exchange_error(
            HttpErrorKindTag::InvalidResponse,
            "response body incomplete",
            "net.http.incomplete_response",
            Some(201),
            std::ptr::null_mut(),
            HttpRequestProgressTag::ResponseStarted,
            headers,
        );
        unsafe {
            let error = reml_adt_payload(result);
            assert_eq!(reml_unbox_i64(net_field_ptr(error, 4)), 201);
            assert!(crate::reml_is_ctor_tag(
                net_field_ptr(error, 5),
                HttpRequestProgressTag::ResponseStarted as i32
            ));
            assert_eq!(net_field_ptr(error, 6), headers);
            dec_ref(headers);
            assert_eq!(released.load(Ordering::Relaxed), 0);
            dec_ref(result);
        }
        assert_eq!(released.load(Ordering::Relaxed), 1);
    }
    #[test]
    fn native_error_field_tags_and_nested_owner_release_are_preserved() {
        for kind in [
            HttpErrorKindTag::Timeout,
            HttpErrorKindTag::ConnectionFailed,
            HttpErrorKindTag::InvalidResponse,
            HttpErrorKindTag::RedirectLoop,
            HttpErrorKindTag::BodyTooLarge,
            HttpErrorKindTag::TlsUnavailable,
            HttpErrorKindTag::ProtocolViolation,
            HttpErrorKindTag::InvalidUrl,
        ] {
            for status in [None, Some(503)] {
                let counter = Arc::new(AtomicUsize::new(0));
                let payload = Box::into_raw(Box::new(counter.clone())).cast();
                let url = unsafe { reml_foreign_owner_new(payload, release as *mut c_void) };
                let cause = net_error_value(
                    NetErrorKindTag::ConnectionRefused,
                    "cause",
                    "net.key",
                    false,
                    url,
                );
                unsafe { dec_ref(url) };
                let result = http_error_result(kind, "message", "http.key", status, cause);
                let error = unsafe { reml_adt_payload(result) };
                unsafe { crate::inc_ref(error) };
                assert_eq!(
                    unsafe { net_string_from_value(net_field_ptr(error, 1)) }.as_deref(),
                    Some("http.key")
                );
                assert_eq!(
                    unsafe { reml_unbox_i64(net_field_ptr(error, 2)) },
                    kind as i64
                );
                assert_eq!(
                    unsafe { net_string_from_value(net_field_ptr(error, 3)) }.as_deref(),
                    Some("message")
                );
                let status_value = net_field_ptr(error, 4);
                match status {
                    None => assert!(status_value.is_null()),
                    Some(status) => assert_eq!(unsafe { reml_unbox_i64(status_value) }, status),
                }
                unsafe { dec_ref(result) };
                assert_eq!(counter.load(Ordering::Relaxed), 0);
                unsafe { dec_ref(error) };
                assert_eq!(counter.load(Ordering::Relaxed), 1);
            }
        }
        for kind in [
            NetErrorKindTag::DnsFailure,
            NetErrorKindTag::ConnectionRefused,
            NetErrorKindTag::ConnectionReset,
            NetErrorKindTag::Timeout,
            NetErrorKindTag::NetworkUnreachable,
            NetErrorKindTag::InvalidAddress,
            NetErrorKindTag::PermissionDenied,
            NetErrorKindTag::ProtocolViolation,
            NetErrorKindTag::Unsupported,
        ] {
            let result = net_error_result(kind, "message", "net.key", true, std::ptr::null_mut());
            let value = unsafe { reml_adt_payload(result) };
            assert_eq!(
                unsafe { net_string_from_value(net_field_ptr(value, 0)) }.as_deref(),
                Some("net.key")
            );
            assert_eq!(
                unsafe { reml_unbox_i64(net_field_ptr(value, 1)) },
                kind as i64
            );
            assert_eq!(
                unsafe { net_string_from_value(net_field_ptr(value, 2)) }.as_deref(),
                Some("message")
            );
            assert!(net_field_ptr(value, 4).is_null());
            unsafe { dec_ref(result) };
        }
    }
}

pub(crate) fn stable_io_error_message(error: &std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::ConnectionRefused => "connection refused".into(),
        std::io::ErrorKind::AddrInUse => "address already in use".into(),
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => {
            "connection timed out".into()
        }
        _ => error.to_string(),
    }
}
#[cfg(test)]
mod net_io_message_boundary_tests {
    use super::*;

    #[test]
    fn fixed_io_kinds_and_other_messages_keep_legacy_projection() {
        for (kind, expected) in [
            (std::io::ErrorKind::ConnectionRefused, "connection refused"),
            (std::io::ErrorKind::AddrInUse, "address already in use"),
            (std::io::ErrorKind::TimedOut, "connection timed out"),
            (std::io::ErrorKind::WouldBlock, "connection timed out"),
            (std::io::ErrorKind::Other, "a\0界"),
        ] {
            let error = std::io::Error::new(kind, "a\0界");
            assert_eq!(stable_io_error_message(&error), expected);
            assert_eq!(error.kind(), kind);
            assert_eq!(error.to_string(), "a\0界");
        }
    }
}
