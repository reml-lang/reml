//! Private HTTP client snapshots, registry, requests and responses, and transport controls.
use super::{
    dec_ref, net_box_bytes, net_box_i64, net_bytes_from_value, net_field_ptr, net_option_i64,
    net_string_from_value, ok_result, reml_array_length, reml_get_type_tag, reml_is_ctor_tag,
    reml_record_from, runtime_map_insert_owned_local, Map_u002Eempty_map, REML_TAG_ADT,
    REML_TAG_ARRAY, REML_TAG_RECORD,
};
use crate::native_value_codec::net_box_string;
use crate::net_error_abi::stable_io_error_message;
use crate::net_error_abi::{
    http_exchange_error, http_not_sent_error_result, net_error_value, HttpErrorKindTag,
    HttpRequestProgressTag, NetErrorKindTag,
};
use crate::net_http_audit::{with_http_call_audit, HttpCallAudit};
use crate::net_http_stream::{is_cancelled, is_timeout, HttpStream, CANCELLED_KEY};
use crate::net_socket_state::{connect_until_cancelled, SocketError};
use crate::net_url_abi::{
    load_url_handle, make_url_handle_owner, url_id_from_boxed_value, RuntimeUrlHandle,
};
use once_cell::sync::Lazy;
use std::{
    collections::{BTreeMap, HashMap},
    ffi::c_void,
    io::{self, BufReader, Write},
    net::TcpStream,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
};
#[path = "net_http_response.rs"]
mod response;
struct RuntimeHttpClientHandle {
    timeout_ms: Option<u64>,
    default_headers: BTreeMap<String, String>,
    validation_error: Option<&'static str>,
}

enum RegisteredHttpClient {
    Legacy(Arc<RuntimeHttpClientHandle>),
    Managed(Option<Arc<RuntimeHttpClientHandle>>),
}

static HTTP_CLIENT_HANDLE_COUNTER: AtomicUsize = AtomicUsize::new(1);
static HTTP_CLIENT_HANDLES: Lazy<Mutex<HashMap<usize, RegisteredHttpClient>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

#[derive(Clone, Copy)]
pub(super) enum HttpMethodTag {
    Get = 0,
    Post = 1,
    Put = 2,
    Patch = 3,
    Delete = 4,
    Head = 5,
    Options = 6,
}

struct RuntimeHttpRequest {
    method: String,
    url: RuntimeUrlHandle,
    headers: *mut c_void,
    body: Vec<u8>,
}

fn register_legacy_client(client: RuntimeHttpClientHandle) -> *mut c_void {
    let id = HTTP_CLIENT_HANDLE_COUNTER.fetch_add(1, Ordering::Relaxed);
    HTTP_CLIENT_HANDLES
        .lock()
        .unwrap()
        .insert(id, RegisteredHttpClient::Legacy(Arc::new(client)));
    id as *mut c_void
}

extern "C" fn drop_managed_client(payload: *mut c_void) {
    let id = unsafe { *Box::from_raw(payload.cast::<usize>()) };
    HTTP_CLIENT_HANDLES.lock().unwrap().remove(&id);
}

fn register_managed_client(client: RuntimeHttpClientHandle) -> *mut c_void {
    let payload = Box::into_raw(Box::new(0usize));
    let owner = unsafe {
        crate::reml_foreign_owner_new(payload.cast(), drop_managed_client as *mut c_void)
    };
    if owner.is_null() {
        drop(unsafe { Box::from_raw(payload) });
        return owner;
    }
    // Resultや他のコンテナの破棄でも、その所有値の登録を解放する。
    unsafe { *payload = owner as usize };
    HTTP_CLIENT_HANDLES.lock().unwrap().insert(
        owner as usize,
        RegisteredHttpClient::Managed(Some(Arc::new(client))),
    );
    owner
}

fn http_client_handle_from_value(value: *mut c_void) -> Option<Arc<RuntimeHttpClientHandle>> {
    match HTTP_CLIENT_HANDLES.lock().unwrap().get(&(value as usize))? {
        RegisteredHttpClient::Legacy(client) => Some(Arc::clone(client)),
        RegisteredHttpClient::Managed(client) => client.clone(),
    }
}

fn release_http_client_handle(value: *mut c_void) -> bool {
    let mut clients = HTTP_CLIENT_HANDLES.lock().unwrap();
    match clients.get_mut(&(value as usize)) {
        Some(RegisteredHttpClient::Managed(client)) => client.take().is_some(),
        Some(RegisteredHttpClient::Legacy(_)) => clients.remove(&(value as usize)).is_some(),
        None => false,
    }
}

pub(super) fn build_response_record(status: i64, headers: *mut c_void, body: &[u8]) -> *mut c_void {
    unsafe {
        let body = net_box_bytes(body);
        let status = net_box_i64(status);
        // Canonical Response layoutIndex values are status=0, headers=1, and body=2.
        let mut fields = [status, headers, body];
        let record = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        dec_ref(body);
        dec_ref(headers);
        dec_ref(status);
        record
    }
}
unsafe fn decode_http_method(value: *mut c_void) -> Option<String> {
    if value.is_null() {
        return None;
    }
    if unsafe { reml_get_type_tag(value) } == REML_TAG_ADT {
        for (tag, method) in [
            (HttpMethodTag::Get as i32, "GET"),
            (HttpMethodTag::Post as i32, "POST"),
            (HttpMethodTag::Put as i32, "PUT"),
            (HttpMethodTag::Patch as i32, "PATCH"),
            (HttpMethodTag::Delete as i32, "DELETE"),
            (HttpMethodTag::Head as i32, "HEAD"),
            (HttpMethodTag::Options as i32, "OPTIONS"),
        ] {
            if unsafe { reml_is_ctor_tag(value, tag) } {
                return Some(method.into());
            }
        }
    }
    unsafe { net_string_from_value(value) }
}

unsafe fn decode_http_request(request: *mut c_void) -> Result<RuntimeHttpRequest, *mut c_void> {
    check_http_request_shape(request)?;
    debug_http_request(request);
    let body = unsafe { decode_http_request_body(net_field_ptr(request, 3)) }?;
    let headers = net_field_ptr(request, 2);
    let method = unsafe { decode_http_request_method(net_field_ptr(request, 0)) }?;
    let url = unsafe { decode_http_request_url(net_field_ptr(request, 1)) }?;
    Ok(RuntimeHttpRequest {
        method,
        url,
        headers,
        body,
    })
}

pub(super) fn decode_string_map(map: *mut c_void) -> Result<BTreeMap<String, String>, *mut c_void> {
    if map.is_null() {
        return Ok(BTreeMap::new());
    }
    let mut entries = BTreeMap::new();
    let mut cursor = unsafe { reml_map_entries(map) } as *const RuntimeExportMapEntry;
    while let Some(node) = unsafe { cursor.as_ref() } {
        let (key, value) = decode_header_entry(node)?;
        entries.entry(key).or_insert(value);
        cursor = node.next;
    }
    Ok(entries)
}

fn merge_http_headers(
    default_headers: &BTreeMap<String, String>,
    request_headers: *mut c_void,
) -> Result<BTreeMap<String, String>, *mut c_void> {
    let mut merged = default_headers.clone();
    for (key, value) in decode_string_map(request_headers)? {
        merged.insert(key, value);
    }
    Ok(merged)
}

fn is_reserved_http_header(key: &str) -> bool {
    key.eq_ignore_ascii_case("host")
        || key.eq_ignore_ascii_case("connection")
        || key.eq_ignore_ascii_case("content-length")
}

pub(super) fn valid_http_header(name: &str, value: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte))
        && !value.contains(['\r', '\n'])
}

type HttpResponseParts = (i64, BTreeMap<String, String>, Vec<u8>);
type HttpResponseDecodeError = (HttpErrorKindTag, String, &'static str);

fn decode_http_client(config: *mut c_void) -> RuntimeHttpClientHandle {
    let timeout_value = unsafe { net_option_i64(net_field_ptr(config, 0)) };
    let timeout_ms = timeout_value.and_then(|value| u64::try_from(value).ok());
    let max_redirects = unsafe { net_option_i64(net_field_ptr(config, 1)).unwrap_or(0) };
    let (default_headers, header_error) = match decode_string_map(net_field_ptr(config, 2)) {
        Ok(headers) => (headers, None),
        Err(error) => {
            unsafe { dec_ref(error) };
            (
                BTreeMap::new(),
                Some("default_headers must be Map<Str, Str>"),
            )
        }
    };
    let validation_error = if timeout_value.is_some_and(|value| value <= 0) {
        Some("timeout_ms must be positive")
    } else if !(0..=20).contains(&max_redirects) {
        Some("max_redirects must be between 0 and 20")
    } else if default_headers
        .iter()
        .any(|(name, value)| !valid_http_header(name, value))
    {
        Some("default_headers contains an invalid HTTP header")
    } else {
        header_error
    };
    RuntimeHttpClientHandle {
        timeout_ms,
        default_headers,
        validation_error,
    }
}

#[no_mangle]
pub extern "C" fn Http_u002Eclient(config: *mut c_void) -> *mut c_void {
    register_legacy_client(decode_http_client(config))
}

pub(super) fn checked_http_client_config(
    config: *mut c_void,
    diagnostic_key: &'static str,
    managed: bool,
) -> *mut c_void {
    let config = decode_http_client(config);
    if let Some(message) = config.validation_error {
        return http_not_sent_error_result(
            HttpErrorKindTag::ProtocolViolation,
            message,
            diagnostic_key,
            None,
            std::ptr::null_mut(),
        );
    }
    let owner = if managed {
        register_managed_client(config)
    } else {
        register_legacy_client(config)
    };
    if owner.is_null() {
        return http_not_sent_error_result(
            HttpErrorKindTag::ConnectionFailed,
            "http client handle could not be allocated",
            "net.http.invalid_client",
            None,
            std::ptr::null_mut(),
        );
    }
    ok_result(owner)
}

#[export_name = "reml_std_net_http_try_client_v1"]
pub extern "C" fn http_try_client(config: *mut c_void) -> *mut c_void {
    checked_http_client_config(config, "net.http.invalid_client_config", true)
}

/// Versioned lifecycle ABI that closes a unique `Client` owner.
///
/// Removes only registered tokens. Null, wrong-kind handles, and repeated closes fail without side effects.
#[export_name = "reml_std_net_http_client_release_v1"]
pub extern "C" fn reml_std_net_http_client_release(client: *mut c_void) -> bool {
    release_http_client_handle(client)
}

/// Idempotent fallback called when the backend drops a value at the end of its lexical scope.
#[export_name = "reml_std_net_http_client_drop_v1"]
pub extern "C" fn reml_std_net_http_client_drop(client: *mut c_void) {
    let managed = {
        let mut clients = HTTP_CLIENT_HANDLES.lock().unwrap();
        if matches!(
            clients.get(&(client as usize)),
            Some(RegisteredHttpClient::Managed(_))
        ) {
            true
        } else {
            clients.remove(&(client as usize));
            false
        }
    };
    if managed {
        unsafe { dec_ref(client) };
    }
}

#[no_mangle]
pub extern "C" fn Http_u002Erequest(client: *mut c_void, request: *mut c_void) -> *mut c_void {
    with_http_call_audit("std.net.http", |audit| {
        send_http_exchange(client, request, std::ptr::null_mut(), audit)
    })
}

pub(super) fn send_http_exchange(
    client: *mut c_void,
    request: *mut c_void,
    cancellation: *mut c_void,
    audit: &mut HttpCallAudit,
) -> *mut c_void {
    if let Err(error) = check_http_capability() {
        return error;
    }
    let client = match checked_http_client(client) {
        Ok(client) => client,
        Err(error) => return error,
    };
    let request = match unsafe { decode_http_request(request) } {
        Ok(request) => request,
        Err(error) => return error,
    };
    let merged_headers = match merge_http_headers(&client.default_headers, request.headers) {
        Ok(headers) => headers,
        Err(error) => return error,
    };
    if let Err(error) = check_http_transport_scheme(&request.url) {
        return error;
    }
    if crate::p50_wait_cancelled(cancellation) {
        return http_cancelled_before_write();
    }
    audit.begin_attempt(request.url.raw(), &request.method);
    let addr = format!("{}:{}", request.url.host(), request.url.effective_port());
    let timeout = client.timeout_ms.map(std::time::Duration::from_millis);
    let stream = match connect_http_stream(&addr, timeout, &request.url, cancellation, audit) {
        Ok(stream) => stream,
        Err(error) => return error,
    };
    let mut stream = HttpStream::new(stream, timeout, cancellation);
    let host_header = http_host_header(&request.url);
    let request_bytes = request.body.len();
    let request_target = request.url.request_target();
    let wire = encode_http_wire(
        &request.method,
        &request_target,
        &host_header,
        &request.body,
        merged_headers,
    );
    if let Err(error) = write_http_wire(&mut stream, &wire, request_bytes, audit) {
        let cancelled = is_cancelled(&error);
        if !cancelled && is_timeout(error.kind()) {
            audit.timed_out();
        }
        let (kind, key) = if cancelled {
            (HttpErrorKindTag::Timeout, CANCELLED_KEY)
        } else {
            (HttpErrorKindTag::ProtocolViolation, "net.http.write_failed")
        };
        return http_exchange_error(
            kind,
            &error.to_string(),
            key,
            None,
            std::ptr::null_mut(),
            HttpRequestProgressTag::PossiblySent,
            std::ptr::null_mut(),
        );
    }
    audit.request_written();
    let (status, response_headers, body) =
        match response::read_response(BufReader::new(stream), &request.method) {
            Ok(decoded) => decoded,
            Err(failure) => {
                let (kind, message, key) = failure.error;
                audit.response_observed(failure.status, failure.body_bytes);
                if matches!(kind, HttpErrorKindTag::Timeout) && key != CANCELLED_KEY {
                    audit.timed_out();
                }
                let headers = failure
                    .headers
                    .as_ref()
                    .map_or(std::ptr::null_mut(), build_string_map_value);
                let result = http_exchange_error(
                    kind,
                    &message,
                    key,
                    failure.status,
                    std::ptr::null_mut(),
                    failure.progress,
                    headers,
                );
                if !headers.is_null() {
                    unsafe { dec_ref(headers) };
                }
                return result;
            }
        };
    audit.response_complete(status, body.len());
    let headers = build_string_map_value(&response_headers);
    ok_result(build_response_record(status, headers, &body))
}

pub(super) fn http_cancelled_before_write() -> *mut c_void {
    http_not_sent_error_result(
        HttpErrorKindTag::Timeout,
        "request was cancelled before transport",
        CANCELLED_KEY,
        None,
        std::ptr::null_mut(),
    )
}

fn check_http_request_shape(request: *mut c_void) -> Result<(), *mut c_void> {
    if request.is_null() || unsafe { reml_get_type_tag(request) } != REML_TAG_RECORD {
        return Err(http_not_sent_error_result(
            HttpErrorKindTag::InvalidResponse,
            "request must be record",
            "net.http.invalid_request",
            None,
            std::ptr::null_mut(),
        ));
    }
    Ok(())
}
fn debug_http_request(request: *mut c_void) {
    if std::env::var_os("REML_DEBUG_HTTP_REQUEST").is_some() {
        let method_ptr = net_field_ptr(request, 0);
        let url_ptr = net_field_ptr(request, 1);
        let headers_ptr = net_field_ptr(request, 2);
        let body_ptr = net_field_ptr(request, 3);
        eprintln!(
            "[debug:http.request] request={request:p} body={body_ptr:p} headers={headers_ptr:p} method={method_ptr:p} url={url_ptr:p}"
        );
        for (label, value) in [
            ("request", request),
            ("body", body_ptr),
            ("headers", headers_ptr),
            ("method", method_ptr),
            ("url", url_ptr),
        ] {
            let tag = if value.is_null() {
                -1
            } else {
                unsafe { reml_get_type_tag(value) as i32 }
            };
            eprintln!("[debug:http.request] {label} tag={tag}");
        }
    }
}
pub(super) unsafe fn http_request_body_bytes(value: *mut c_void) -> Result<Vec<u8>, String> {
    if !value.is_null()
        && unsafe { reml_get_type_tag(value) == REML_TAG_ARRAY && reml_array_length(value) == 0 }
    {
        return Ok(Vec::new());
    }
    unsafe { net_bytes_from_value(value) }
}

unsafe fn decode_http_request_body(value: *mut c_void) -> Result<Vec<u8>, *mut c_void> {
    unsafe { http_request_body_bytes(value) }.map_err(|message| {
        http_not_sent_error_result(
            HttpErrorKindTag::ProtocolViolation,
            &message,
            "net.http.invalid_body",
            None,
            std::ptr::null_mut(),
        )
    })
}
unsafe fn decode_http_request_method(value: *mut c_void) -> Result<String, *mut c_void> {
    let method = unsafe { decode_http_method(value) }.ok_or_else(|| {
        http_not_sent_error_result(
            HttpErrorKindTag::ProtocolViolation,
            "request method is not recognized",
            "net.http.invalid_method",
            None,
            std::ptr::null_mut(),
        )
    })?;
    Ok(method)
}
unsafe fn decode_http_request_url(url_value: *mut c_void) -> Result<RuntimeUrlHandle, *mut c_void> {
    let url_id = unsafe { url_id_from_boxed_value(url_value) }.ok_or_else(|| {
        http_not_sent_error_result(
            HttpErrorKindTag::InvalidUrl,
            "request url handle is invalid",
            "net.http.invalid_url",
            None,
            std::ptr::null_mut(),
        )
    })?;
    let url = load_url_handle(url_id).ok_or_else(|| {
        http_not_sent_error_result(
            HttpErrorKindTag::InvalidUrl,
            "request url handle is missing",
            "net.http.invalid_url",
            None,
            std::ptr::null_mut(),
        )
    })?;
    Ok(url)
}
fn decode_http_header_string(value: *mut c_void, message: &str) -> Result<String, *mut c_void> {
    unsafe { net_string_from_value(value) }.ok_or_else(|| {
        http_not_sent_error_result(
            HttpErrorKindTag::ProtocolViolation,
            message,
            "net.http.invalid_header",
            None,
            std::ptr::null_mut(),
        )
    })
}
fn decode_http_response_status(head: &str) -> Result<i64, HttpResponseDecodeError> {
    let status_line = head.lines().next().unwrap_or_default();
    let status = status_line.split_whitespace().nth(1).ok_or((
        HttpErrorKindTag::InvalidResponse,
        "http status line is invalid".into(),
        "net.http.invalid_response",
    ))?;
    let status = status
        .parse::<i64>()
        .ok()
        .filter(|_| status.len() == 3 && status.bytes().all(|byte| byte.is_ascii_digit()))
        .filter(|status| (100..=599).contains(status))
        .filter(|_| status_line.starts_with("HTTP/1.0 ") || status_line.starts_with("HTTP/1.1 "))
        .ok_or_else(|| {
            (
                HttpErrorKindTag::InvalidResponse,
                "http status code is invalid".into(),
                "net.http.invalid_response",
            )
        })?;
    Ok(status)
}
fn decode_http_response_headers(
    head: &str,
    headers: &mut BTreeMap<String, String>,
) -> Result<(), HttpResponseDecodeError> {
    for line in head.lines().skip(1) {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            return Err((
                HttpErrorKindTag::InvalidResponse,
                "http response header line is invalid".into(),
                "net.http.invalid_response",
            ));
        };
        let key = key.trim();
        let value = value.trim();
        if key.is_empty() {
            return Err((
                HttpErrorKindTag::InvalidResponse,
                "http response header line is invalid".into(),
                "net.http.invalid_response",
            ));
        }
        if headers.contains_key(key) {
            return Err((
                HttpErrorKindTag::InvalidResponse,
                "http response header is duplicated".into(),
                "net.http.invalid_response",
            ));
        }
        headers.insert(key.to_string(), value.to_string());
    }
    Ok(())
}
fn check_http_capability() -> Result<(), *mut c_void> {
    let guard = crate::runtime::api::guard_net_capability(
        "net.http.client",
        crate::stage::StageRequirement::AtLeast(crate::stage::StageId::Beta),
        &["net"],
    );
    if let Err(error) = guard {
        return Err(http_not_sent_error_result(
            HttpErrorKindTag::ConnectionFailed,
            &error.to_string(),
            "net.http.capability_denied",
            None,
            std::ptr::null_mut(),
        ));
    }
    Ok(())
}
fn checked_http_client(client: *mut c_void) -> Result<Arc<RuntimeHttpClientHandle>, *mut c_void> {
    let Some(client) = http_client_handle_from_value(client) else {
        return Err(http_not_sent_error_result(
            HttpErrorKindTag::ConnectionFailed,
            "http client handle is invalid",
            "net.http.invalid_client",
            None,
            std::ptr::null_mut(),
        ));
    };
    if let Some(message) = client.validation_error {
        return Err(http_not_sent_error_result(
            HttpErrorKindTag::ProtocolViolation,
            message,
            "net.http.invalid_client_config",
            None,
            std::ptr::null_mut(),
        ));
    }
    Ok(client)
}
fn check_http_transport_scheme(url: &RuntimeUrlHandle) -> Result<(), *mut c_void> {
    if url.scheme() == "https" {
        return Err(http_not_sent_error_result(
            HttpErrorKindTag::TlsUnavailable,
            "https requires a TLS transport unavailable in the current bridge",
            "net.http.tls_unavailable",
            None,
            std::ptr::null_mut(),
        ));
    }
    if url.scheme() != "http" {
        return Err(http_not_sent_error_result(
            HttpErrorKindTag::InvalidUrl,
            "http.request supports only http urls in current bridge",
            "net.http.invalid_url",
            None,
            std::ptr::null_mut(),
        ));
    }
    Ok(())
}
fn http_connection_error(error: &std::io::Error, url: &RuntimeUrlHandle) -> *mut c_void {
    let kind = if is_timeout(error.kind()) {
        HttpErrorKindTag::Timeout
    } else {
        HttpErrorKindTag::ConnectionFailed
    };
    let stable_message = stable_io_error_message(error);
    let cause_url = make_url_handle_owner(url.clone());
    let cause = net_error_value(
        NetErrorKindTag::ConnectionRefused,
        &stable_message,
        "net.connection.failed",
        false,
        cause_url,
    );
    unsafe { dec_ref(cause_url) };
    http_not_sent_error_result(
        kind,
        &stable_message,
        "net.http.connection_failed",
        None,
        cause,
    )
}
fn connect_http_stream(
    addr: &str,
    timeout: Option<std::time::Duration>,
    url: &RuntimeUrlHandle,
    cancellation: *mut c_void,
    audit: &mut HttpCallAudit,
) -> Result<TcpStream, *mut c_void> {
    let connected = match timeout {
        Some(timeout) => {
            let addr = addr.parse().map_err(|_| {
                http_not_sent_error_result(
                    HttpErrorKindTag::InvalidUrl,
                    "http address is invalid",
                    "net.http.invalid_url",
                    None,
                    std::ptr::null_mut(),
                )
            })?;
            connect_until_cancelled(cancellation, move || {
                TcpStream::connect_timeout(&addr, timeout)
            })
        }
        None => {
            let addr = addr.to_owned();
            connect_until_cancelled(cancellation, move || TcpStream::connect(addr))
        }
    };
    if crate::p50_wait_cancelled(cancellation) {
        return Err(http_cancelled_before_write());
    }
    connected.map_err(|failure| match failure {
        SocketError::Io(error) => {
            if is_timeout(error.kind()) {
                audit.timed_out();
            }
            http_connection_error(&error, url)
        }
        _ => http_cancelled_before_write(),
    })
}
fn http_host_header(url: &RuntimeUrlHandle) -> String {
    let host_header = if url.effective_port() == 80 {
        url.host().to_string()
    } else {
        format!("{}:{}", url.host(), url.effective_port())
    };
    host_header
}
fn encode_http_wire(
    method: &str,
    request_target: &str,
    host_header: &str,
    body: &[u8],
    merged_headers: BTreeMap<String, String>,
) -> Vec<u8> {
    let mut wire = format!(
        "{} {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
        method,
        request_target,
        host_header,
        body.len()
    )
    .into_bytes();
    let insert_at = wire.len().saturating_sub(2);
    let custom_headers = merged_headers
        .into_iter()
        .filter(|(key, _)| !is_reserved_http_header(key))
        .map(|(key, value)| format!("{key}: {value}\r\n"))
        .collect::<String>()
        .into_bytes();
    wire.splice(insert_at..insert_at, custom_headers);
    wire.extend_from_slice(body);
    wire
}
fn write_http_wire(
    stream: &mut impl Write,
    wire: &[u8],
    body_bytes: usize,
    audit: &mut HttpCallAudit,
) -> io::Result<()> {
    let header_bytes = wire.len() - body_bytes;
    let mut written = 0;
    while written < wire.len() {
        match stream.write(&wire[written..]) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(bytes) => {
                written += bytes;
                audit.request_bytes(written.saturating_sub(header_bytes));
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
    Ok(())
}
#[cfg(all(test, not(feature = "metrics")))]
mod http_runtime_tests {
    use super::*;
    use crate::reml_unbox_i64;
    use crate::runtime_abi_tests::{
        build_client_config, build_client_config_with_headers, build_request_record,
        build_request_record_with_headers, build_request_record_with_method_and_headers,
        build_string_map, decode_err_payload, decode_ok_payload, normalize_audit_event,
        normalize_net_error, normalize_warning_event, normalized_timing_oracle, read_json_lines,
        stable_error_message, unused_loopback_port,
    };
    use crate::Map_u002Eempty_map;
    use crate::RuntimeAbiString;
    use serde_json::Value;
    use std::io::Read;
    use std::{fs, net::TcpListener, path::PathBuf, thread};
    fn http_error_kind_name(tag: i64) -> &'static str {
        match tag {
            x if x == super::HttpErrorKindTag::Timeout as i64 => "Timeout",
            x if x == super::HttpErrorKindTag::ConnectionFailed as i64 => "ConnectionFailed",
            x if x == super::HttpErrorKindTag::InvalidResponse as i64 => "InvalidResponse",
            x if x == super::HttpErrorKindTag::RedirectLoop as i64 => "RedirectLoop",
            x if x == super::HttpErrorKindTag::BodyTooLarge as i64 => "BodyTooLarge",
            x if x == super::HttpErrorKindTag::TlsUnavailable as i64 => "TlsUnavailable",
            x if x == super::HttpErrorKindTag::ProtocolViolation as i64 => "ProtocolViolation",
            x if x == super::HttpErrorKindTag::InvalidUrl as i64 => "InvalidUrl",
            _ => "Unknown",
        }
    }
    fn normalize_http_response_result(payload: *mut c_void) -> Value {
        let body = unsafe { super::net_bytes_from_value(super::net_field_ptr(payload, 2)) }
            .expect("response body");
        serde_json::json!({
            "status": unsafe { reml_unbox_i64(super::net_field_ptr(payload, 0)) },
            "body": String::from_utf8_lossy(&body).to_string(),
        })
    }
    fn normalize_http_response_headers_result(payload: *mut c_void) -> Value {
        let headers =
            super::decode_string_map(super::net_field_ptr(payload, 1)).expect("response headers");
        serde_json::json!({
            "response": {
                "status": unsafe { reml_unbox_i64(super::net_field_ptr(payload, 0)) },
                "headers": {
                    "Content-Type": headers.get("Content-Type").cloned(),
                    "X-Reml-Reply": headers.get("X-Reml-Reply").cloned(),
                },
                "body": String::from_utf8_lossy(
                    &unsafe { super::net_bytes_from_value(super::net_field_ptr(payload, 2)) }
                        .expect("response body")
                ).to_string(),
            },
        })
    }
    fn normalize_http_header_contract(request: &str, payload: *mut c_void) -> Value {
        let host = request
            .lines()
            .find_map(|line| line.strip_prefix("Host: "))
            .unwrap_or_default()
            .to_string();
        let region = request
            .lines()
            .find_map(|line| line.strip_prefix("X-Default-Region: "))
            .unwrap_or_default()
            .to_string();
        let trace = request
            .lines()
            .find_map(|line| line.strip_prefix("X-Reml-Trace: "))
            .unwrap_or_default()
            .to_string();
        serde_json::json!({
            "request": {
                "request_line": request.lines().next().unwrap_or_default(),
                "host": host,
                "x_default_region": region,
                "x_reml_trace": trace,
                "fragment_sent": request.contains("frag"),
            },
            "response": normalize_http_response_result(payload),
        })
    }
    fn normalize_http_post_contract(request: &str, payload: *mut c_void) -> Value {
        let host = request
            .lines()
            .find_map(|line| line.strip_prefix("Host: "))
            .unwrap_or_default()
            .to_string();
        let content_length = request
            .lines()
            .find_map(|line| line.strip_prefix("Content-Length: "))
            .unwrap_or_default()
            .parse::<i64>()
            .unwrap_or_default();
        let body = request
            .split("\r\n\r\n")
            .nth(1)
            .unwrap_or_default()
            .to_string();
        serde_json::json!({
            "request": {
                "request_line": request.lines().next().unwrap_or_default(),
                "host": host,
                "content_length": content_length,
                "body": body,
                "fragment_sent": request.contains("frag"),
            },
            "response": normalize_http_response_result(payload),
        })
    }
    fn normalize_http_error(payload: *mut c_void) -> Value {
        let cause = super::net_field_ptr(payload, 0);
        serde_json::json!({
            "diagnostic_key": unsafe { super::net_string_from_value(super::net_field_ptr(payload, 1)) },
            "kind": http_error_kind_name(unsafe { reml_unbox_i64(super::net_field_ptr(payload, 2)) }),
            "message": stable_error_message(unsafe { super::net_string_from_value(super::net_field_ptr(payload, 3)) }),
            "status": unsafe { super::net_option_i64(super::net_field_ptr(payload, 4)) },
            "cause": if cause.is_null() { Value::Null } else { normalize_net_error(cause) },
        })
    }
    #[test]
    fn net_bridge_practical_http_get_audit_matches_current_oracle() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let listener = TcpListener::bind("127.0.0.1:18080").expect("bind canonical http loopback");
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept canonical http loopback");
            let mut buffer = [0_u8; 1024];
            let size = stream.read(&mut buffer).expect("read canonical request");
            let request = String::from_utf8_lossy(&buffer[..size]);
            assert!(request.starts_with("GET /health?x=1 HTTP/1.1\r\n"));
            assert!(request.contains("\r\nHost: 127.0.0.1:18080\r\n"));
            assert!(!request.contains("frag"));
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                .expect("write canonical response");
        });

        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: "http://127.0.0.1:18080/health?x=1#frag".as_ptr() as *const i8,
            length: "http://127.0.0.1:18080/health?x=1#frag".len() as i64,
        });
        let url = decode_ok_payload(url);
        let client = super::Http_u002Eclient(build_client_config(Some(1500), 2));
        let request = build_request_record(url, "");
        let result = super::Http_u002Erequest(client, request);
        let payload = decode_ok_payload(result);
        let status = unsafe { reml_unbox_i64(super::net_field_ptr(payload, 0)) };
        assert_eq!(status, 200);
        server.join().expect("join canonical http server");

        let events = registry.capability_checks();
        let normalized: Vec<Value> = events[baseline..]
            .iter()
            .filter(|event| {
                matches!(
                    event.event_kind(),
                    Some("net.http.request" | "net.http.response")
                )
            })
            .map(normalize_audit_event)
            .collect();
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/expected/practical/std_net/http_get/canonical.audit.jsonl");
        let expected = read_json_lines(&expected_path);
        assert_eq!(
            normalized_timing_oracle(Value::Array(normalized)),
            normalized_timing_oracle(Value::Array(expected)),
            "std_net/http_get practical oracle drifted"
        );
        assert!(
            !events[baseline..]
                .iter()
                .any(|event| event.event_kind() == Some("net.audit.missing_metadata")),
            "success path must not emit net.audit.missing_metadata"
        );
    }
    #[test]
    fn net_bridge_practical_http_post_audit_matches_current_oracle() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let listener =
            TcpListener::bind("127.0.0.1:18080").expect("bind canonical http post loopback");
        let server = thread::spawn(move || {
            let (mut stream, _) = listener
                .accept()
                .expect("accept canonical http post loopback");
            let mut buffer = [0_u8; 1024];
            let size = stream
                .read(&mut buffer)
                .expect("read canonical post request");
            let request = String::from_utf8_lossy(&buffer[..size]);
            assert!(request.starts_with("POST /submit?x=1 HTTP/1.1\r\n"));
            assert!(request.contains("\r\nHost: 127.0.0.1:18080\r\n"));
            assert!(request.contains("\r\nContent-Length: 4\r\n"));
            assert!(!request.contains("frag"));
            assert!(request.ends_with("\r\n\r\nping"));
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                .expect("write canonical post response");
        });

        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: "http://127.0.0.1:18080/submit?x=1#frag".as_ptr() as *const i8,
            length: "http://127.0.0.1:18080/submit?x=1#frag".len() as i64,
        });
        let url = decode_ok_payload(url);
        let client = super::Http_u002Eclient(build_client_config(Some(1500), 2));
        let request = build_request_record_with_method_and_headers(
            url,
            "ping",
            super::HttpMethodTag::Post,
            unsafe { crate::Map_u002Eempty_map() },
        );
        let result = super::Http_u002Erequest(client, request);
        let payload = decode_ok_payload(result);
        let status = unsafe { reml_unbox_i64(super::net_field_ptr(payload, 0)) };
        assert_eq!(status, 200);
        server.join().expect("join canonical http post server");

        let events = registry.capability_checks();
        let normalized: Vec<Value> = events[baseline..]
            .iter()
            .filter(|event| {
                matches!(
                    event.event_kind(),
                    Some("net.http.request" | "net.http.response")
                )
            })
            .map(normalize_audit_event)
            .collect();
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/expected/practical/std_net/http_post/canonical.audit.jsonl");
        let expected = read_json_lines(&expected_path);
        assert_eq!(
            normalized_timing_oracle(Value::Array(normalized)),
            normalized_timing_oracle(Value::Array(expected)),
            "std_net/http_post practical oracle drifted"
        );
        assert!(
            !events[baseline..]
                .iter()
                .any(|event| event.event_kind() == Some("net.audit.missing_metadata")),
            "success path must not emit net.audit.missing_metadata"
        );
    }
    #[test]
    fn net_bridge_http_request_success_matches_current_oracle() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let listener = TcpListener::bind("127.0.0.1:18080").expect("bind canonical http loopback");
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept canonical http loopback");
            let mut buffer = [0_u8; 1024];
            let size = stream.read(&mut buffer).expect("read canonical request");
            let request = String::from_utf8_lossy(&buffer[..size]);
            assert!(request.starts_with("GET /health?x=1 HTTP/1.1\r\n"));
            assert!(request.contains("\r\nHost: 127.0.0.1:18080\r\n"));
            assert!(!request.contains("frag"));
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                .expect("write canonical response");
        });

        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: "http://127.0.0.1:18080/health?x=1#frag".as_ptr() as *const i8,
            length: "http://127.0.0.1:18080/health?x=1#frag".len() as i64,
        });
        let url = decode_ok_payload(url);
        let client = super::Http_u002Eclient(build_client_config(Some(1500), 2));
        let request = build_request_record(url, "");
        let result = super::Http_u002Erequest(client, request);
        let payload = decode_ok_payload(result);

        let normalized = normalize_http_response_result(payload);
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/expected/runtime_smoke/net/current/http-get-success.result.json");
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(normalized, expected, "http request success oracle drifted");

        server.join().expect("join canonical http server");

        let events = registry.capability_checks();
        let new_events: Vec<_> = events[baseline..]
            .iter()
            .filter(|event| {
                matches!(
                    event.event_kind(),
                    Some("net.http.request" | "net.http.response")
                )
            })
            .collect();
        assert_eq!(new_events.len(), 2);
        assert_eq!(new_events[0].event_kind(), Some("net.http.request"));
        assert_eq!(new_events[1].event_kind(), Some("net.http.response"));
    }
    #[test]
    fn http_response_nested_values_survive_outer_result_drop_and_inputs_are_borrowed() {
        crate::capability::registry::reset_for_tests();
        let baseline_urls = crate::net_url_abi::url_registry_len();
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind owner http loopback");
        let port = listener.local_addr().expect("owner http addr").port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept owner http loopback");
            let mut buffer = [0_u8; 1024];
            let _ = stream.read(&mut buffer).expect("read owner request");
            stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                )
                .expect("write owner response");
        });

        let url_text = format!("http://127.0.0.1:{port}/owner");
        let url_result = crate::Url_u002Eparse(RuntimeAbiString {
            data: url_text.as_ptr() as *const i8,
            length: url_text.len() as i64,
        });
        let url = decode_ok_payload(url_result);
        let url_id = unsafe { super::url_id_from_boxed_value(url) }.expect("request url id");
        let config = build_client_config(Some(1500), 2);
        let client = super::Http_u002Eclient(config);
        unsafe { crate::dec_ref(config) };
        let request = build_request_record(url, "");
        let result = super::Http_u002Erequest(client, request);
        let response = decode_ok_payload(result);
        let body = super::net_field_ptr(response, 2);
        let headers = super::net_field_ptr(response, 1);
        let status = super::net_field_ptr(response, 0);
        unsafe {
            crate::inc_ref(body);
            crate::inc_ref(headers);
            crate::inc_ref(status);
            crate::dec_ref(result);
        }

        assert_eq!(unsafe { super::net_bytes_from_value(body) }.unwrap(), b"ok");
        assert_eq!(unsafe { reml_unbox_i64(status) }, 200);
        assert_eq!(
            super::decode_string_map(headers)
                .unwrap()
                .get("Content-Type")
                .map(String::as_str),
            Some("text/plain")
        );
        assert!(super::http_client_handle_from_value(client).is_some());
        assert!(crate::net_url_abi::url_registry_contains(url_id));

        unsafe {
            crate::dec_ref(status);
            crate::dec_ref(headers);
            crate::dec_ref(body);
            crate::dec_ref(request);
            crate::dec_ref(url_result);
        }
        assert!(!crate::net_url_abi::url_registry_contains(url_id));
        assert_eq!(crate::net_url_abi::url_registry_len(), baseline_urls);
        assert!(super::reml_std_net_http_client_release(client));
        server.join().expect("join owner http server");
    }
    #[test]
    fn http_client_rejects_double_close_and_requests_after_close() {
        crate::capability::registry::reset_for_tests();
        let client = super::Http_u002Eclient(build_client_config(Some(1500), 2));

        assert!(super::reml_std_net_http_client_release(client));
        assert!(!super::reml_std_net_http_client_release(client));
        super::reml_std_net_http_client_drop(client);

        let result = super::Http_u002Erequest(client, std::ptr::null_mut());
        let payload = decode_err_payload(result);
        let normalized = normalize_http_error(payload);
        assert_eq!(
            normalized.get("diagnostic_key").and_then(Value::as_str),
            Some("net.http.invalid_client")
        );

        let foreign = usize::MAX as *mut c_void;
        assert!(!super::reml_std_net_http_client_release(foreign));
        let result = super::Http_u002Erequest(foreign, std::ptr::null_mut());
        let payload = decode_err_payload(result);
        let normalized = normalize_http_error(payload);
        assert_eq!(
            normalized.get("diagnostic_key").and_then(Value::as_str),
            Some("net.http.invalid_client")
        );
    }
    #[test]
    fn http_client_owns_default_headers_after_config_drop() {
        let config = build_client_config_with_headers(
            Some(1500),
            2,
            build_string_map(&[("X-Owner", "client-copy")]),
        );
        let client = super::Http_u002Eclient(config);
        unsafe { crate::dec_ref(config) };

        let handle = super::http_client_handle_from_value(client).expect("registered Client");
        assert_eq!(handle.timeout_ms, Some(1500));
        assert_eq!(
            handle.default_headers.get("X-Owner").map(String::as_str),
            Some("client-copy")
        );
        assert!(super::reml_std_net_http_client_release(client));
    }

    #[test]
    fn checked_client_is_validated_and_released_with_its_result() {
        let invalid = build_client_config(Some(1500), -1);
        let result = super::http_try_client(invalid);
        let error = normalize_http_error(decode_err_payload(result));
        assert_eq!(error["diagnostic_key"], "net.http.invalid_client_config");
        unsafe {
            crate::dec_ref(result);
            crate::dec_ref(invalid);
        }

        let valid = build_client_config(Some(1500), 0);
        let result = super::http_try_client(valid);
        let client = decode_ok_payload(result);
        unsafe { crate::dec_ref(valid) };
        assert!(super::http_client_handle_from_value(client).is_some());
        unsafe { crate::dec_ref(result) };
        assert!(super::http_client_handle_from_value(client).is_none());
    }
    #[test]
    fn rndpech_http_client_config_rejects_invalid_values_before_network_io() {
        crate::capability::registry::reset_for_tests();
        for config in [
            build_client_config(Some(-1), 0),
            build_client_config(Some(1000), 21),
        ] {
            let client = super::Http_u002Eclient(config);
            let result = super::Http_u002Erequest(client, std::ptr::null_mut());
            let payload = decode_err_payload(result);
            let normalized = normalize_http_error(payload);
            assert_eq!(
                normalized.get("diagnostic_key").and_then(Value::as_str),
                Some("net.http.invalid_client_config")
            );
            assert_eq!(
                normalized.get("kind").and_then(Value::as_str),
                Some("ProtocolViolation")
            );
        }
    }
    #[test]
    fn net_bridge_http_request_records_loopback_audit_and_returns_response() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind http loopback");
        let port = listener.local_addr().expect("http addr").port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept http loopback");
            let mut buffer = [0_u8; 1024];
            let size = stream.read(&mut buffer).expect("read request");
            let request = String::from_utf8_lossy(&buffer[..size]);
            assert!(request.starts_with("GET /search?q=ok HTTP/1.1\r\n"));
            assert!(request.contains(&format!("\r\nHost: 127.0.0.1:{port}\r\n")));
            assert!(!request.contains("frag"));
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                .expect("write response");
        });

        let url_text = format!("http://127.0.0.1:{port}/search?q=ok#frag");
        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: url_text.as_ptr() as *const i8,
            length: url_text.len() as i64,
        });
        let url = decode_ok_payload(url);
        let client = super::Http_u002Eclient(build_client_config(Some(1500), 2));
        let request = build_request_record(url, "");
        let result = super::Http_u002Erequest(client, request);
        let payload = decode_ok_payload(result);
        let status = unsafe { reml_unbox_i64(super::net_field_ptr(payload, 0)) };
        let body = unsafe { super::net_bytes_from_value(super::net_field_ptr(payload, 2)) }
            .expect("response body");
        assert_eq!(status, 200);
        assert_eq!(body, b"ok");

        server.join().expect("http thread");

        let events = registry.capability_checks();
        let new_events: Vec<_> = events[baseline..]
            .iter()
            .filter(|event| {
                matches!(
                    event.event_kind(),
                    Some("net.http.request" | "net.http.response")
                )
            })
            .collect();
        assert_eq!(new_events.len(), 2);
        assert_eq!(new_events[0].event_kind(), Some("net.http.request"));
        assert_eq!(new_events[1].event_kind(), Some("net.http.response"));
        assert_eq!(
            new_events[0].envelope.metadata.get("net.url"),
            Some(&Value::String(url_text.clone()))
        );
        assert_eq!(
            new_events[1].envelope.metadata.get("net.status"),
            Some(&Value::from(200))
        );
    }
    #[test]
    fn net_bridge_http_request_headers_match_current_oracle() {
        crate::capability::registry::reset_for_tests();

        let listener =
            TcpListener::bind("127.0.0.1:18080").expect("bind canonical http header loopback");
        let server = thread::spawn(move || {
            let (mut stream, _) = listener
                .accept()
                .expect("accept canonical http header loopback");
            let mut buffer = [0_u8; 2048];
            let size = stream
                .read(&mut buffer)
                .expect("read canonical header request");
            let request = String::from_utf8_lossy(&buffer[..size]).to_string();
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                .expect("write canonical header response");
            request
        });

        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: "http://127.0.0.1:18080/health?x=1#frag".as_ptr() as *const i8,
            length: "http://127.0.0.1:18080/health?x=1#frag".len() as i64,
        });
        let url = decode_ok_payload(url);
        let client = super::Http_u002Eclient(build_client_config_with_headers(
            Some(1500),
            2,
            build_string_map(&[
                ("X-Default-Region", "local"),
                ("X-Reml-Trace", "client-default"),
            ]),
        ));
        let request = build_request_record_with_headers(
            url,
            "",
            build_string_map(&[
                ("X-Reml-Trace", "runtime_abi4"),
                ("Host", "ignored.example"),
                ("Connection", "keep-alive"),
                ("Content-Length", "999"),
            ]),
        );
        let result = super::Http_u002Erequest(client, request);
        let payload = decode_ok_payload(result);
        let request = server.join().expect("join canonical header server");
        assert!(request.starts_with("GET /health?x=1 HTTP/1.1\r\n"));
        assert!(request.contains("\r\nHost: 127.0.0.1:18080\r\n"));
        assert!(request.contains("\r\nX-Default-Region: local\r\n"));
        assert!(request.contains("\r\nX-Reml-Trace: runtime_abi4\r\n"));
        assert!(!request.contains("client-default"));
        assert!(!request.contains("ignored.example"));
        assert!(!request.contains("keep-alive"));
        assert!(!request.contains("999"));
        assert!(!request.contains("frag"));

        let normalized = normalize_http_header_contract(&request, payload);
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/expected/runtime_smoke/net/current/http-header-success.result.json");
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(normalized, expected, "http header success oracle drifted");
    }
    #[test]
    fn net_bridge_http_post_request_matches_current_oracle() {
        crate::capability::registry::reset_for_tests();

        let listener =
            TcpListener::bind("127.0.0.1:18080").expect("bind canonical http post loopback");
        let server = thread::spawn(move || {
            let (mut stream, _) = listener
                .accept()
                .expect("accept canonical http post loopback");
            let mut buffer = [0_u8; 2048];
            let size = stream
                .read(&mut buffer)
                .expect("read canonical post request");
            let request = String::from_utf8_lossy(&buffer[..size]).to_string();
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                .expect("write canonical post response");
            request
        });

        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: "http://127.0.0.1:18080/submit?x=1#frag".as_ptr() as *const i8,
            length: "http://127.0.0.1:18080/submit?x=1#frag".len() as i64,
        });
        let url = decode_ok_payload(url);
        let client = super::Http_u002Eclient(build_client_config(Some(1500), 2));
        let request = build_request_record_with_method_and_headers(
            url,
            "ping",
            super::HttpMethodTag::Post,
            unsafe { Map_u002Eempty_map() },
        );
        let result = super::Http_u002Erequest(client, request);
        let payload = decode_ok_payload(result);
        let request = server.join().expect("join canonical post server");
        assert!(request.starts_with("POST /submit?x=1 HTTP/1.1\r\n"));
        assert!(request.contains("\r\nHost: 127.0.0.1:18080\r\n"));
        assert!(request.contains("\r\nContent-Length: 4\r\n"));
        assert!(request.ends_with("\r\n\r\nping"));
        assert!(!request.contains("frag"));

        let normalized = normalize_http_post_contract(&request, payload);
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/expected/runtime_smoke/net/current/http-post-success.result.json");
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(normalized, expected, "http post success oracle drifted");
    }
    #[test]
    fn net_bridge_http_response_headers_match_current_oracle() {
        crate::capability::registry::reset_for_tests();

        let listener = TcpListener::bind("127.0.0.1:18080")
            .expect("bind canonical http response header loopback");
        let server = thread::spawn(move || {
            let (mut stream, _) = listener
                .accept()
                .expect("accept canonical http response header loopback");
            let mut buffer = [0_u8; 2048];
            let _size = stream
                .read(&mut buffer)
                .expect("read canonical response header request");
            stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nX-Reml-Reply: runtime_abi6\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                )
                .expect("write canonical response headers");
        });

        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: "http://127.0.0.1:18080/health?x=1#frag".as_ptr() as *const i8,
            length: "http://127.0.0.1:18080/health?x=1#frag".len() as i64,
        });
        let url = decode_ok_payload(url);
        let client = super::Http_u002Eclient(build_client_config(Some(1500), 2));
        let request = build_request_record(url, "");
        let result = super::Http_u002Erequest(client, request);
        let payload = decode_ok_payload(result);

        let normalized = normalize_http_response_headers_result(payload);
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/current/http-response-headers-success.result.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized, expected,
            "http response headers success oracle drifted"
        );

        server
            .join()
            .expect("join canonical response header server");
    }
    #[test]
    fn net_bridge_http_response_missing_terminator_matches_failure_oracle() {
        crate::capability::registry::reset_for_tests();

        let listener =
            TcpListener::bind("127.0.0.1:18080").expect("bind missing terminator http loopback");
        let server = thread::spawn(move || {
            let (mut stream, _) = listener
                .accept()
                .expect("accept missing terminator http loopback");
            let mut buffer = [0_u8; 2048];
            let _size = stream
                .read(&mut buffer)
                .expect("read missing terminator request");
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain")
                .expect("write missing terminator response");
        });

        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: "http://127.0.0.1:18080/health?x=1#frag".as_ptr() as *const i8,
            length: "http://127.0.0.1:18080/health?x=1#frag".len() as i64,
        });
        let url = decode_ok_payload(url);
        let client = super::Http_u002Eclient(build_client_config(Some(1500), 2));
        let request = build_request_record(url, "");
        let result = super::Http_u002Erequest(client, request);
        let payload = decode_err_payload(result);

        let normalized = normalize_http_error(payload);
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/http-response-missing-terminator.error.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized, expected,
            "http response missing terminator failure oracle drifted"
        );

        server.join().expect("join missing terminator http server");
    }
    #[test]
    fn net_bridge_http_response_invalid_status_line_matches_failure_oracle() {
        crate::capability::registry::reset_for_tests();

        let listener =
            TcpListener::bind("127.0.0.1:18080").expect("bind invalid status line http loopback");
        let server = thread::spawn(move || {
            let (mut stream, _) = listener
                .accept()
                .expect("accept invalid status line http loopback");
            let mut buffer = [0_u8; 2048];
            let _size = stream
                .read(&mut buffer)
                .expect("read invalid status line request");
            stream
                .write_all(
                    b"HTTP/1.1 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                )
                .expect("write invalid status line response");
        });

        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: "http://127.0.0.1:18080/health?x=1#frag".as_ptr() as *const i8,
            length: "http://127.0.0.1:18080/health?x=1#frag".len() as i64,
        });
        let url = decode_ok_payload(url);
        let client = super::Http_u002Eclient(build_client_config(Some(1500), 2));
        let request = build_request_record(url, "");
        let result = super::Http_u002Erequest(client, request);
        let payload = decode_err_payload(result);

        let normalized = normalize_http_error(payload);
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/http-response-invalid-status-line.error.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized, expected,
            "http response invalid status line failure oracle drifted"
        );

        server.join().expect("join invalid status line http server");
    }
    #[test]
    fn net_bridge_http_response_malformed_header_matches_failure_oracle() {
        crate::capability::registry::reset_for_tests();

        let listener =
            TcpListener::bind("127.0.0.1:18080").expect("bind malformed header http loopback");
        let server = thread::spawn(move || {
            let (mut stream, _) = listener
                .accept()
                .expect("accept malformed header http loopback");
            let mut buffer = [0_u8; 2048];
            let _size = stream
                .read(&mut buffer)
                .expect("read malformed header request");
            stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nBroken-Header\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                )
                .expect("write malformed header response");
        });

        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: "http://127.0.0.1:18080/health?x=1#frag".as_ptr() as *const i8,
            length: "http://127.0.0.1:18080/health?x=1#frag".len() as i64,
        });
        let url = decode_ok_payload(url);
        let client = super::Http_u002Eclient(build_client_config(Some(1500), 2));
        let request = build_request_record(url, "");
        let result = super::Http_u002Erequest(client, request);
        let payload = decode_err_payload(result);

        let normalized = normalize_http_error(payload);
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/http-response-malformed-header.error.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized, expected,
            "http response malformed header failure oracle drifted"
        );

        server.join().expect("join malformed header http server");
    }
    #[test]
    fn net_bridge_http_response_duplicate_header_matches_failure_oracle() {
        crate::capability::registry::reset_for_tests();

        let listener =
            TcpListener::bind("127.0.0.1:18080").expect("bind duplicate header http loopback");
        let server = thread::spawn(move || {
            let (mut stream, _) = listener
                .accept()
                .expect("accept duplicate header http loopback");
            let mut buffer = [0_u8; 2048];
            let _size = stream
                .read(&mut buffer)
                .expect("read duplicate header request");
            stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Type: text/html\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                )
                .expect("write duplicate header response");
        });

        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: "http://127.0.0.1:18080/health?x=1#frag".as_ptr() as *const i8,
            length: "http://127.0.0.1:18080/health?x=1#frag".len() as i64,
        });
        let url = decode_ok_payload(url);
        let client = super::Http_u002Eclient(build_client_config(Some(1500), 2));
        let request = build_request_record(url, "");
        let result = super::Http_u002Erequest(client, request);
        let payload = decode_err_payload(result);

        let normalized = normalize_http_error(payload);
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/http-response-duplicate-header.error.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized, expected,
            "http response duplicate header failure oracle drifted"
        );

        server.join().expect("join duplicate header http server");
    }
    #[test]
    fn net_bridge_http_request_refused_matches_failure_oracle() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let url_text = format!("http://127.0.0.1:{}/health", unused_loopback_port());
        let url = crate::Url_u002Eparse(RuntimeAbiString {
            data: url_text.as_ptr() as *const i8,
            length: url_text.len() as i64,
        });
        let url = decode_ok_payload(url);
        // A loopback port that has just been released fails immediately.
        // Avoid connect_timeout here because Windows may translate the same
        // refusal into TimedOut while completing the nonblocking connect.
        let client = super::Http_u002Eclient(build_client_config(None, 2));
        let request = build_request_record(url, "");
        let result = super::Http_u002Erequest(client, request);
        let payload = decode_err_payload(result);

        let normalized = normalize_http_error(payload);
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/expected/runtime_smoke/net/failure/current/http-request-connect-refused.error.json");
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let mut expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        expected["cause"]["url"] = Value::String(url_text);
        assert_eq!(normalized, expected, "http request failure oracle drifted");

        let events = registry.capability_checks();
        assert!(
            !events[baseline..].iter().any(|event| {
                matches!(
                    event.event_kind(),
                    Some("net.http.request" | "net.http.response" | "net.udp.send")
                )
            }),
            "http connect failure should not emit success audit events"
        );
        assert!(
            !events[baseline..]
                .iter()
                .any(|event| event.event_kind() == Some("net.audit.missing_metadata")),
            "failure path must not emit net.audit.missing_metadata"
        );
    }
    #[test]
    fn http_connection_error_owns_and_releases_nested_cause_url() {
        crate::capability::registry::reset_for_tests();
        let baseline_urls = crate::net_url_abi::url_registry_len();
        let url_text = format!("http://127.0.0.1:{}/owner", unused_loopback_port());
        let url_result = crate::Url_u002Eparse(RuntimeAbiString {
            data: url_text.as_ptr() as *const i8,
            length: url_text.len() as i64,
        });
        let url = decode_ok_payload(url_result);
        let original_id = unsafe { super::url_id_from_boxed_value(url) }.expect("original url id");
        let config = build_client_config(None, 2);
        let client = super::Http_u002Eclient(config);
        unsafe { crate::dec_ref(config) };
        let request = build_request_record(url, "");
        let result = super::Http_u002Erequest(client, request);
        let error = decode_err_payload(result);
        let cause = super::net_field_ptr(error, 0);
        let cause_url = super::net_field_ptr(cause, 4);
        assert_eq!(
            unsafe { crate::reml_get_type_tag(cause_url) },
            crate::REML_TAG_FOREIGN_OWNER
        );
        let cause_id = unsafe { super::url_id_from_boxed_value(cause_url) }.expect("cause url id");
        assert_ne!(cause_id, original_id);
        assert_eq!(crate::net_url_abi::url_registry_len(), baseline_urls + 2);

        unsafe { crate::dec_ref(result) };
        assert!(!crate::net_url_abi::url_registry_contains(cause_id));
        assert!(crate::net_url_abi::url_registry_contains(original_id));
        assert!(super::http_client_handle_from_value(client).is_some());

        unsafe {
            crate::dec_ref(request);
            crate::dec_ref(url_result);
        }
        assert!(!crate::net_url_abi::url_registry_contains(original_id));
        assert_eq!(crate::net_url_abi::url_registry_len(), baseline_urls);
        assert!(super::reml_std_net_http_client_release(client));
    }
    #[test]
    fn two_explicit_http_attempts_share_one_call_and_one_finish() {
        use reml_contracts::net_http_audit::{ATTEMPT, FINISH, REQUEST, RESPONSE, START};
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/retry", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            for code in ["503 Service Unavailable", "204 No Content"] {
                let (mut stream, _) = listener.accept().unwrap();
                use std::io::BufRead;
                let mut header = String::new();
                let mut reader = BufReader::new(&stream);
                loop {
                    header.clear();
                    assert_ne!(reader.read_line(&mut header).unwrap(), 0);
                    if header == "\r\n" {
                        break;
                    }
                }
                write!(stream, "HTTP/1.1 {code}\r\nContent-Length: 0\r\n\r\n").unwrap();
            }
        });
        let url_result = crate::Url_u002Eparse(RuntimeAbiString {
            data: endpoint.as_ptr().cast(),
            length: endpoint.len() as i64,
        });
        let config = build_client_config(Some(1500), 0);
        let client = super::Http_u002Eclient(config);
        let request = build_request_record(decode_ok_payload(url_result), "");
        let result = with_http_call_audit("std.net.http", |audit| {
            let first = send_http_exchange(client, request, std::ptr::null_mut(), audit);
            let response = decode_ok_payload(first);
            assert_eq!(unsafe { reml_unbox_i64(net_field_ptr(response, 0)) }, 503);
            unsafe { dec_ref(first) };
            send_http_exchange(client, request, std::ptr::null_mut(), audit)
        });
        let response = decode_ok_payload(result);
        assert_eq!(unsafe { reml_unbox_i64(net_field_ptr(response, 0)) }, 204);
        server.join().unwrap();

        let events = registry.capability_checks();
        let http: Vec<_> = events[baseline..]
            .iter()
            .filter(|event| {
                matches!(
                    event.event_kind(),
                    Some(START | REQUEST | RESPONSE | FINISH)
                )
            })
            .collect();
        assert_eq!(
            http.iter()
                .map(|event| event.event_kind().unwrap())
                .collect::<Vec<_>>(),
            [START, REQUEST, RESPONSE, REQUEST, RESPONSE, FINISH],
        );
        let id = http[0].envelope.audit_id.as_ref().expect("audit ID");
        assert!(http
            .iter()
            .all(|event| event.envelope.audit_id.as_ref() == Some(id)));
        assert_eq!(
            http.iter()
                .map(|event| event.envelope.metadata[ATTEMPT].as_u64())
                .collect::<Vec<_>>(),
            [None, Some(1), Some(1), Some(2), Some(2), Some(2)],
        );
        let finished = &http.last().unwrap().envelope.metadata;
        assert_eq!(finished["net.outcome"], "response_complete");
        assert_eq!(finished["net.request_bytes"], 0);
        assert_eq!(finished["net.response_bytes"], 0);
        assert_eq!(finished["net.status"], 204);
        unsafe {
            dec_ref(result);
            dec_ref(request);
            dec_ref(config);
            dec_ref(url_result);
        }
        assert!(super::reml_std_net_http_client_release(client));
    }

    #[test]
    fn net_bridge_http_missing_metadata_warning_matches_current_oracle() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let mut envelope = crate::audit::AuditEnvelope::new();
        crate::audit::insert_net_http_audit_metadata(
            &mut envelope,
            &crate::audit::NetHttpAuditInfo {
                event: crate::audit::NetHttpAuditEvent::Request,
                url: Some("http://127.0.0.1:18080/health"),
                method: Some("GET"),
                status: None,
                request_bytes: Some(0),
                response_bytes: None,
                elapsed_ms: Some(0),
            },
        );
        envelope.metadata.remove("net.url");
        envelope.metadata.remove("net.method");
        let warning = crate::audit::build_net_missing_metadata_warning(&envelope, "std.net.http")
            .expect("http warning should exist");

        let _ = crate::net_audit_abi::record_net_audit_event(envelope, "net.http.client");
        let _ = crate::net_audit_abi::record_net_audit_event(warning, "net.http.client");

        let events = registry.capability_checks();
        let new_events = &events[baseline..];
        assert_eq!(new_events.len(), 2);
        assert_eq!(new_events[0].event_kind(), Some("net.http.request"));
        assert_eq!(
            new_events[1].event_kind(),
            Some("net.audit.missing_metadata")
        );
        let normalized = normalize_warning_event(&new_events[1]);
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/expected/runtime_smoke/net/warning/current/http-request-missing-metadata.audit.json");
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(normalized, expected, "http warning oracle drifted");
    }
}

#[cfg(test)]
mod http_boundary_tests {
    use super::*;
    use crate::{
        net_box_string, reml_adt_payload, reml_box_bool, reml_is_ctor_tag, RESULT_TAG_ERR,
    };
    fn record(mut fields: Vec<*mut c_void>) -> *mut c_void {
        unsafe {
            let value = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
            for field in fields {
                dec_ref(field)
            }
            value
        }
    }
    fn error_key(result: *mut c_void, key: &str) {
        unsafe {
            assert!(reml_is_ctor_tag(result, RESULT_TAG_ERR));
            let error = reml_adt_payload(result);
            assert_eq!(
                net_string_from_value(net_field_ptr(error, 1)).as_deref(),
                Some(key)
            );
            dec_ref(result)
        }
    }
    #[test]
    fn request_decoder_rejects_shape_body_method_and_url_in_original_order() {
        error_key(
            unsafe { decode_http_request(std::ptr::null_mut()) }
                .err()
                .unwrap(),
            "net.http.invalid_request",
        );
        let bad = record(vec![
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            unsafe { reml_box_bool(0) },
        ]);
        error_key(
            unsafe { decode_http_request(bad) }.err().unwrap(),
            "net.http.invalid_body",
        );
        unsafe { dec_ref(bad) };
        let bad = record(vec![
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            unsafe { crate::bytes_array_abi::runtime_box_bytes_array(&[]) },
        ]);
        error_key(
            unsafe { decode_http_request(bad) }.err().unwrap(),
            "net.http.invalid_method",
        );
        unsafe { dec_ref(bad) };
        let bad = record(vec![
            unsafe { net_box_string("GET") },
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            unsafe { net_box_string("") },
        ]);
        error_key(
            unsafe { decode_http_request(bad) }.err().unwrap(),
            "net.http.invalid_url",
        );
        unsafe { dec_ref(bad) };
    }
    #[test]
    fn response_terminator_status_headers_and_case_sensitive_duplicates_keep_priority() {
        for (bytes, message) in [
            (
                b"bad\ninvalid".as_slice(),
                "http response header terminator not found",
            ),
            (
                b"bad\ninvalid\n\nbody".as_slice(),
                "http status line is invalid",
            ),
            (
                b"HTTP/1.1 bad\ninvalid\n\nbody".as_slice(),
                "http status code is invalid",
            ),
            (
                b"HTTP/1.1 200\ninvalid\n\nbody".as_slice(),
                "http response header line is invalid",
            ),
            (
                b"HTTP/1.1 200\nA: 1\nA: 2\n\nbody".as_slice(),
                "http response header is duplicated",
            ),
        ] {
            let (kind, actual, key) = response::read_response(bytes, "GET").err().unwrap().error;
            assert_eq!(kind as i32, HttpErrorKindTag::InvalidResponse as i32);
            assert_eq!(actual, message);
            assert_eq!(key, "net.http.invalid_response");
        }
        let (status, headers, body) = response::read_response(
            b"HTTP/1.1 209\r\nA: 1\r\na: 2\r\n\r\n\xffraw".as_slice(),
            "GET",
        )
        .ok()
        .unwrap();
        assert_eq!(status, 209);
        assert_eq!(headers.get("A").map(String::as_str), Some("1"));
        assert_eq!(headers.get("a").map(String::as_str), Some("2"));
        assert_eq!(body, b"\xffraw");
    }
    #[test]
    fn client_validation_precedes_request_and_arc_snapshot_survives_close() {
        let client = register_legacy_client(RuntimeHttpClientHandle {
            timeout_ms: Some(1),
            default_headers: BTreeMap::new(),
            validation_error: Some("invalid config"),
        });
        let snapshot = http_client_handle_from_value(client).unwrap();
        error_key(
            Http_u002Erequest(client, std::ptr::null_mut()),
            "net.http.invalid_client_config",
        );
        assert!(release_http_client_handle(client));
        assert!(!release_http_client_handle(client));
        assert!(http_client_handle_from_value(client).is_none());
        assert_eq!(snapshot.validation_error, Some("invalid config"));
        error_key(
            Http_u002Erequest(client, std::ptr::null_mut()),
            "net.http.invalid_client",
        );
    }
}

pub(crate) fn build_string_map_value(entries: &BTreeMap<String, String>) -> *mut c_void {
    let mut map = unsafe { Map_u002Eempty_map() };
    for (key, value) in entries {
        let key = unsafe { net_box_string(key) };
        let value = unsafe { net_box_string(value) };
        map = unsafe { runtime_map_insert_owned_local(map, key, value) };
    }
    map
}

unsafe extern "C" {
    /// Key-ordered entry list of a map, built on first use.
    fn reml_map_entries(map: *mut c_void) -> *mut RuntimeExportMapEntry;
}

#[repr(C)]
struct RuntimeExportMapEntry {
    key: usize,
    value: usize,
    next: *const RuntimeExportMapEntry,
}
// Borrow native nodes from the map owner and project keys and values into owned strings in order.
fn decode_header_entry(node: &RuntimeExportMapEntry) -> Result<(String, String), *mut c_void> {
    let key = decode_http_header_string(node.key as *mut c_void, "request header key is invalid")?;
    let value =
        decode_http_header_string(node.value as *mut c_void, "request header value is invalid")?;
    Ok((key, value))
}

#[cfg(test)]
mod http_map_boundary_tests {
    use super::*;
    use crate::{reml_box_i64, reml_unbox_i64, RESULT_TAG_ERR};

    #[test]
    fn native_map_build_owns_strings_and_decoded_snapshot_outlives_map() {
        unsafe {
            let entries = BTreeMap::from([
                (String::from("a"), String::from("界")),
                (String::from("z"), String::from("last")),
            ]);
            let map = build_string_map_value(&entries);
            drop(entries);
            let decoded = decode_string_map(map).unwrap();
            dec_ref(map);
            assert_eq!(
                decoded,
                BTreeMap::from([
                    (String::from("a"), String::from("界")),
                    (String::from("z"), String::from("last"))
                ])
            );
            let empty = build_string_map_value(&BTreeMap::new());
            assert!(decode_string_map(empty).unwrap().is_empty());
            dec_ref(empty);
            assert!(decode_string_map(std::ptr::null_mut()).unwrap().is_empty());
        }
    }

    #[test]
    fn invalid_native_header_value_returns_owned_result_without_consuming_map() {
        unsafe {
            let key = net_box_string("key");
            let value = reml_box_i64(3);
            let mut map = Map_u002Eempty_map();
            map = runtime_map_insert_owned_local(map, key, value);
            let error = decode_string_map(map).unwrap_err();
            assert!(reml_is_ctor_tag(error, RESULT_TAG_ERR));
            dec_ref(error);
            assert_eq!(reml_unbox_i64(value), 3);
            dec_ref(map);
        }
    }
}
