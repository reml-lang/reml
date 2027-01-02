//! Builds HTTP requests and sends them for `std.net.http`.
//!
//! A builder borrows its input and returns a new request. `send` checks the finished request.

use crate::net_http_abi::{http_cancelled_before_write, send_http_exchange};
use crate::net_http_audit::{with_http_call_audit, HttpCallAudit};
use crate::net_http_stream::CANCELLED_KEY;
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};

unsafe fn request_record(
    method: *mut c_void,
    url: *mut c_void,
    headers: *mut c_void,
    body: *mut c_void,
) -> *mut c_void {
    if [method, url, headers, body]
        .into_iter()
        .any(|value| value.is_null())
    {
        return std::ptr::null_mut();
    }
    let mut fields = [method, url, headers, body];
    unsafe { crate::reml_record_from(fields.len() as i64, fields.as_mut_ptr()) }
}

unsafe fn clone_request_with(
    request: *mut c_void,
    replacement_url: Option<*mut c_void>,
    replacement_headers: Option<*mut c_void>,
    replacement_body: Option<*mut c_void>,
) -> *mut c_void {
    if request.is_null() || unsafe { crate::reml_get_type_tag(request) } != crate::REML_TAG_RECORD {
        return std::ptr::null_mut();
    }
    let method = crate::net_field_ptr(request, 0);
    let url = replacement_url.unwrap_or_else(|| crate::net_field_ptr(request, 1));
    let headers = replacement_headers.unwrap_or_else(|| crate::net_field_ptr(request, 2));
    let body = replacement_body.unwrap_or_else(|| crate::net_field_ptr(request, 3));
    unsafe { request_record(method, url, headers, body) }
}

fn percent_encode_query(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(byte as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

unsafe fn request_options(
    options: *mut c_void,
) -> Result<(usize, usize, *mut c_void), *mut c_void> {
    if options.is_null() || unsafe { crate::reml_get_type_tag(options) } != crate::REML_TAG_RECORD {
        return Err(crate::net_error_abi::http_not_sent_error_result(
            crate::net_error_abi::HttpErrorKindTag::ProtocolViolation,
            "RequestOptions must be a record",
            "net.http.invalid_options",
            None,
            std::ptr::null_mut(),
        ));
    }
    let max_body = unsafe { crate::net_option_i64(crate::net_field_ptr(options, 0)) }
        .and_then(|value| usize::try_from(value).ok())
        .filter(|value| *value > 0)
        .ok_or_else(|| {
            crate::net_error_abi::http_not_sent_error_result(
                crate::net_error_abi::HttpErrorKindTag::BodyTooLarge,
                "max_body_bytes must be positive",
                "net.http.invalid_body_limit",
                None,
                std::ptr::null_mut(),
            )
        })?;
    let max_depth = unsafe { crate::net_option_i64(crate::net_field_ptr(options, 1)) }
        .and_then(|value| usize::try_from(value).ok())
        .filter(|value| *value > 0)
        .ok_or_else(|| {
            crate::net_error_abi::http_not_sent_error_result(
                crate::net_error_abi::HttpErrorKindTag::InvalidResponse,
                "max_json_depth must be positive",
                "net.http.invalid_json_limit",
                None,
                std::ptr::null_mut(),
            )
        })?;
    Ok((max_body, max_depth, crate::net_field_ptr(options, 2)))
}

unsafe fn get_response(
    client: *mut c_void,
    url: *mut c_void,
    max_body: usize,
    cancellation: *mut c_void,
    audit: &mut HttpCallAudit,
) -> *mut c_void {
    if crate::p50_cancellation_requested(cancellation) {
        return http_cancelled_before_write();
    }
    let method = unsafe {
        crate::reml_adt_new(
            crate::net_http_abi::HttpMethodTag::Get as i32,
            std::ptr::null_mut(),
        )
    };
    let headers = unsafe { crate::Map_u002Eempty_map() };
    let body = unsafe { crate::net_box_bytes(&[]) };
    let request = unsafe { request_record(method, url, headers, body) };
    unsafe {
        crate::dec_ref(method);
        crate::dec_ref(headers);
        crate::dec_ref(body);
    }
    if request.is_null() {
        return crate::net_error_abi::http_not_sent_error_result(
            crate::net_error_abi::HttpErrorKindTag::ProtocolViolation,
            "GET request could not be constructed",
            "net.http.invalid_request",
            None,
            std::ptr::null_mut(),
        );
    }
    let result = send_http_exchange(client, request, cancellation, audit);
    unsafe { crate::dec_ref(request) };
    finish_http_response(result, max_body, cancellation)
}

fn finish_http_response(
    result: *mut c_void,
    limit: usize,
    cancellation: *mut c_void,
) -> *mut c_void {
    if result.is_null() || !unsafe { crate::reml_is_ctor_tag(result, crate::RESULT_TAG_OK) } {
        return result;
    }
    let response = unsafe { crate::reml_adt_payload(result) };
    if crate::p50_cancellation_requested(cancellation) {
        let error = http_cancelled_after_response(response);
        unsafe { crate::dec_ref(result) };
        return error;
    }
    let body = unsafe { crate::net_bytes_from_value(crate::net_field_ptr(response, 2)) };
    if body.is_ok_and(|body| body.len() <= limit) {
        return result;
    }
    let error = http_error_from_response(
        response,
        crate::net_error_abi::HttpErrorKindTag::BodyTooLarge,
        "response body exceeds max_body_bytes",
        "net.http.body_too_large",
    );
    unsafe { crate::dec_ref(result) };
    error
}

fn http_cancelled_after_response(response: *mut c_void) -> *mut c_void {
    http_error_from_response(
        response,
        crate::net_error_abi::HttpErrorKindTag::Timeout,
        "request was cancelled after response receipt",
        CANCELLED_KEY,
    )
}

fn http_error_from_response(
    response: *mut c_void,
    kind: crate::net_error_abi::HttpErrorKindTag,
    message: &str,
    diagnostic_key: &str,
) -> *mut c_void {
    crate::net_error_abi::http_exchange_error(
        kind,
        message,
        diagnostic_key,
        unsafe { crate::net_option_i64(crate::net_field_ptr(response, 0)) },
        std::ptr::null_mut(),
        crate::net_error_abi::HttpRequestProgressTag::ResponseStarted,
        crate::net_field_ptr(response, 1),
    )
}

fn json_depth(value: &serde_json::Value) -> usize {
    match value {
        serde_json::Value::Array(values) => {
            1 + values.iter().map(json_depth).max().unwrap_or_default()
        }
        serde_json::Value::Object(values) => {
            1 + values.values().map(json_depth).max().unwrap_or_default()
        }
        _ => 1,
    }
}

#[export_name = "reml_std_net_http_body_v1"]
pub extern "C" fn http_body_v1(request: *mut c_void, body: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        clone_request_with(request, None, None, Some(body))
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_std_net_http_header_v1"]
pub extern "C" fn http_header_v1(
    request: *mut c_void,
    name: crate::parse::ffi::reml_string_t,
    value: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let name = crate::runtime_string_from_abi(name);
        let value = crate::runtime_string_from_abi(value);
        let mut entries =
            match crate::net_http_abi::decode_string_map(crate::net_field_ptr(request, 2)) {
                Ok(entries) => entries,
                Err(_) => return std::ptr::null_mut(),
            };
        entries.insert(name, value);
        let headers = crate::build_string_map_value(&entries);
        let result = clone_request_with(request, None, Some(headers), None);
        crate::dec_ref(headers);
        result
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_std_net_http_query_v1"]
pub extern "C" fn http_query_v1(
    request: *mut c_void,
    name: crate::parse::ffi::reml_string_t,
    value: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let name = crate::runtime_string_from_abi(name);
        let value = crate::runtime_string_from_abi(value);
        let original_url = crate::net_field_ptr(request, 1);
        let Some(url_id) = crate::net_url_abi::url_id_from_boxed_value(original_url) else {
            return std::ptr::null_mut();
        };
        let Some(mut url) = crate::net_url_abi::load_url_handle(url_id) else {
            return std::ptr::null_mut();
        };
        let pair = format!(
            "{}={}",
            percent_encode_query(&name),
            percent_encode_query(&value)
        );
        url.append_query_pair(pair);
        let new_url = crate::net_url_abi::make_url_handle_owner(url);
        let result = clone_request_with(request, Some(new_url), None, None);
        crate::dec_ref(new_url);
        result
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_std_net_http_request_v1"]
pub extern "C" fn http_request_v1(method: *mut c_void, url: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        if method.is_null()
            || crate::reml_get_type_tag(method) != crate::REML_TAG_ADT
            || crate::net_url_abi::url_id_from_boxed_value(url).is_none()
        {
            return std::ptr::null_mut();
        }
        let headers = crate::Map_u002Eempty_map();
        let body = crate::net_box_bytes(&[]);
        let request = request_record(method, url, headers, body);
        crate::dec_ref(headers);
        crate::dec_ref(body);
        request
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_std_net_http_send_v1"]
pub extern "C" fn http_send_v1(
    client: *mut c_void,
    request: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    with_http_call_audit(|audit| {
        catch_unwind(AssertUnwindSafe(|| {
            send_response(client, request, options, audit)
        }))
        .unwrap_or(std::ptr::null_mut())
    })
}

fn send_response(
    client: *mut c_void,
    request: *mut c_void,
    options: *mut c_void,
    audit: &mut HttpCallAudit,
) -> *mut c_void {
    let (max_body, _, cancellation) = match unsafe { request_options(options) } {
        Ok(options) => options,
        Err(error) => return error,
    };
    if crate::p50_cancellation_requested(cancellation) {
        return http_cancelled_before_write();
    }
    finish_http_response(
        send_http_exchange(client, request, cancellation, audit),
        max_body,
        cancellation,
    )
}

#[export_name = "reml_std_net_http_get_v1"]
pub extern "C" fn http_get_v1(
    client: *mut c_void,
    url: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    with_http_call_audit(|audit| {
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let (max_body, _, cancellation) = match request_options(options) {
                Ok(options) => options,
                Err(error) => return error,
            };
            get_response(client, url, max_body, cancellation, audit)
        }))
        .unwrap_or(std::ptr::null_mut())
    })
}

#[export_name = "reml_std_net_http_get_json_v1"]
pub extern "C" fn http_get_json_v1(
    client: *mut c_void,
    url: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    with_http_call_audit(|audit| {
        catch_unwind(AssertUnwindSafe(|| unsafe {
            get_json(client, url, options, audit)
        }))
        .unwrap_or(std::ptr::null_mut())
    })
}

unsafe fn get_json(
    client: *mut c_void,
    url: *mut c_void,
    options: *mut c_void,
    audit: &mut HttpCallAudit,
) -> *mut c_void {
    let (max_body, max_depth, cancellation) = match request_options(options) {
        Ok(options) => options,
        Err(error) => return error,
    };
    let response_result = get_response(client, url, max_body, cancellation, audit);
    if response_result.is_null() || !crate::reml_is_ctor_tag(response_result, crate::RESULT_TAG_OK)
    {
        return response_result;
    }
    let response = crate::reml_adt_payload(response_result);
    let bytes = match crate::net_bytes_from_value(crate::net_field_ptr(response, 2)) {
        Ok(bytes) => bytes,
        Err(_) => {
            let error = http_error_from_response(
                response,
                crate::net_error_abi::HttpErrorKindTag::InvalidResponse,
                "response body is not Bytes",
                "net.http.invalid_body",
            );
            crate::dec_ref(response_result);
            return error;
        }
    };
    let parsed = serde_json::from_slice::<serde_json::Value>(&bytes);
    let result = match parsed {
        Ok(value) if json_depth(&value) <= max_depth => crate::ok_result(
            crate::runtime_json_value(crate::data::json::Json::from_serde(value)),
        ),
        Ok(_) => http_error_from_response(
            response,
            crate::net_error_abi::HttpErrorKindTag::InvalidResponse,
            "JSON exceeds max_json_depth",
            "net.http.json_depth_exceeded",
        ),
        Err(_) => http_error_from_response(
            response,
            crate::net_error_abi::HttpErrorKindTag::InvalidResponse,
            "response body is not valid JSON",
            "net.http.invalid_json",
        ),
    };
    let result = if crate::p50_cancellation_requested(cancellation) {
        crate::dec_ref(result);
        http_cancelled_after_response(response)
    } else {
        result
    };
    crate::dec_ref(response_result);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_client_options_return_errors_before_io() {
        unsafe {
            let timeout = crate::net_box_i64(0);
            let redirects = crate::net_box_i64(2);
            let headers = crate::build_string_map_value(&std::collections::BTreeMap::new());
            let mut fields = [timeout, redirects, headers];
            let options = crate::reml_record_from(3, fields.as_mut_ptr());
            crate::dec_ref(timeout);
            crate::dec_ref(redirects);
            crate::dec_ref(headers);
            let result = crate::net_http_abi::http_client(options);
            assert!(crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR));
            crate::dec_ref(result);
            crate::dec_ref(options);
        }
    }

    #[test]
    fn body_builder_leaves_input_request_intact_and_returns_a_new_owner() {
        unsafe {
            let method = crate::net_box_i64(0);
            let url = crate::net_box_i64(1);
            let headers = crate::build_string_map_value(&std::collections::BTreeMap::new());
            let old_body = crate::net_box_bytes(b"old");
            let request = request_record(method, url, headers, old_body);
            crate::dec_ref(method);
            crate::dec_ref(url);
            crate::dec_ref(headers);
            crate::dec_ref(old_body);
            let new_body = crate::net_box_bytes(b"new");
            let updated = http_body_v1(request, new_body);
            crate::dec_ref(new_body);
            assert_ne!(request, updated);
            assert_eq!(
                crate::net_bytes_from_value(crate::net_field_ptr(request, 3)).unwrap(),
                b"old"
            );
            assert_eq!(
                crate::net_bytes_from_value(crate::net_field_ptr(updated, 3)).unwrap(),
                b"new"
            );
            crate::dec_ref(request);
            crate::dec_ref(updated);
        }
    }

    #[test]
    fn cancelled_get_returns_an_error_before_transport() {
        unsafe {
            let max_body = crate::net_box_i64(1024);
            let max_depth = crate::net_box_i64(8);
            let cancellation = crate::p50_cancellation_owner(std::sync::Arc::new(
                std::sync::atomic::AtomicBool::new(true),
            ));
            let mut fields = [max_body, max_depth, cancellation];
            let options = crate::reml_record_from(3, fields.as_mut_ptr());
            crate::dec_ref(max_body);
            crate::dec_ref(max_depth);
            crate::dec_ref(cancellation);
            let result = http_get_v1(std::ptr::null_mut(), std::ptr::null_mut(), options);
            assert!(crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR));
            crate::dec_ref(result);
            crate::dec_ref(options);
        }
    }

    #[test]
    fn send_borrows_requests_on_preflight_errors() {
        unsafe {
            let cancellation = crate::p50_cancellation_owner(std::sync::Arc::new(
                std::sync::atomic::AtomicBool::new(true),
            ));
            let options = crate::runtime_owned_record(vec![
                crate::net_box_i64(1024),
                crate::net_box_i64(8),
                cancellation,
            ]);
            for (options, expected_key) in [
                (options, "net.http.cancelled"),
                (std::ptr::null_mut(), "net.http.invalid_options"),
            ] {
                let text = "http://127.0.0.1:1/never-dispatched";
                let parsed = crate::Url_u002Eparse(crate::RuntimeAbiString {
                    data: text.as_ptr().cast(),
                    length: text.len() as i64,
                });
                assert!(crate::reml_is_ctor_tag(parsed, crate::RESULT_TAG_OK));
                let url = crate::reml_adt_payload(parsed);
                let url_id = crate::net_url_abi::url_id_from_boxed_value(url).unwrap();
                let method = crate::reml_adt_new(
                    crate::net_http_abi::HttpMethodTag::Post as i32,
                    std::ptr::null_mut(),
                );
                let request = http_request_v1(method, url);
                crate::dec_ref(method);
                crate::dec_ref(parsed);
                assert!(crate::net_url_abi::load_url_handle(url_id).is_some());

                let result = http_send_v1(std::ptr::null_mut(), request, options);
                assert!(crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR));
                let error = crate::reml_adt_payload(result);
                let key = crate::net_string_from_value(crate::net_field_ptr(error, 1));
                assert_eq!(key.as_deref(), Some(expected_key));
                assert!(crate::net_url_abi::load_url_handle(url_id).is_some());
                crate::dec_ref(result);
                crate::dec_ref(request);
                assert!(crate::net_url_abi::load_url_handle(url_id).is_none());
            }
            crate::dec_ref(options);
        }
    }

    #[test]
    fn request_returns_persistent_value_with_empty_body_and_headers() {
        unsafe {
            let method = crate::reml_adt_new(
                crate::net_http_abi::HttpMethodTag::Post as i32,
                std::ptr::null_mut(),
            );
            let url_text = "http://example.test/";
            let parsed = crate::Url_u002Eparse(crate::RuntimeAbiString {
                data: url_text.as_ptr().cast(),
                length: url_text.len() as i64,
            });
            let url = crate::reml_adt_payload(parsed);
            let request = http_request_v1(method, url);
            assert!(!request.is_null());
            assert_eq!(
                crate::net_bytes_from_value(crate::net_field_ptr(request, 3)).unwrap(),
                b""
            );
            crate::dec_ref(request);
            crate::dec_ref(method);
            crate::dec_ref(parsed);
        }
    }

    #[test]
    fn query_update_preserves_original_url_and_request() {
        unsafe {
            let text = "http://example.test/path?old=1#fragment";
            let parsed = crate::Url_u002Eparse(crate::RuntimeAbiString {
                data: text.as_ptr().cast(),
                length: text.len() as i64,
            });
            let original = crate::reml_adt_payload(parsed);
            crate::inc_ref(original);
            let original_id = crate::net_url_abi::url_id_from_boxed_value(original).unwrap();
            let method = crate::reml_adt_new(
                crate::net_http_abi::HttpMethodTag::Get as i32,
                std::ptr::null_mut(),
            );
            let request = http_request_v1(method, original);
            let name = crate::native_value_codec::runtime_string_to_abi("a b");
            let value = crate::native_value_codec::runtime_string_to_abi("x&y");
            let updated = http_query_v1(request, name, value);
            let updated_url = crate::net_field_ptr(updated, 1);
            let updated_id = crate::net_url_abi::url_id_from_boxed_value(updated_url).unwrap();
            assert_ne!(updated_id, original_id);
            assert_eq!(
                crate::net_url_abi::load_url_handle(original_id)
                    .unwrap()
                    .canonical_raw(),
                text
            );
            assert_eq!(
                crate::net_url_abi::load_url_handle(updated_id)
                    .unwrap()
                    .canonical_raw(),
                "http://example.test/path?old=1&a%20b=x%26y#fragment"
            );
            assert_eq!(
                crate::net_url_abi::url_id_from_boxed_value(crate::net_field_ptr(request, 1)),
                Some(original_id)
            );
            crate::native_value_codec::runtime_release_string_abi(name);
            crate::native_value_codec::runtime_release_string_abi(value);
            for owner in [request, method, original, parsed] {
                crate::dec_ref(owner)
            }
            assert!(crate::net_url_abi::load_url_handle(original_id).is_none());
            assert!(crate::net_url_abi::load_url_handle(updated_id).is_some());
            crate::dec_ref(updated);
            assert!(crate::net_url_abi::load_url_handle(updated_id).is_none());
        }
    }
}
