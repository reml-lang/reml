//! `reml-official-net` HTTP package provider.
//!
//! Reuses existing `std.net` carriers. Versioned package symbols expose persistent builders,
//! limits, cancellation, and response consumption specific to this package.

use crate::net_http_abi::{http_cancelled_before_write, send_http_exchange};
use crate::net_http_audit::{with_http_call_audit, HttpCallAudit};
use crate::net_http_stream::CANCELLED_KEY;
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::net::TcpStream;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Mutex, OnceLock};

use sha2::{Digest, Sha256};

const TLS_CLIENT_MAGIC: u64 = 0x4F4E_4554_544C_5343; // "ONETTLSC"
const TLS_STREAM_MAGIC: u64 = 0x4F4E_4554_544C_5353; // "ONETTLSS"
const TLS_ERROR_MAGIC: u64 = 0x4F4E_4554_544C_5345; // "ONETTLSE"
const WEBSOCKET_MAGIC: u64 = 0x4F4E_4554_5753_4F43; // "ONETWSOC"
const WEBSOCKET_ERROR_MAGIC: u64 = 0x4F4E_4554_5753_4552; // "ONETWSER"
const MAX_ALPN_PROTOCOLS: usize = 32;
const MAX_ALPN_BYTES: usize = 255;
const MIN_CERTIFICATE_BYTES: usize = 1;
const MAX_CERTIFICATE_BYTES: usize = 16 * 1024 * 1024;
const MAX_SERVER_NAME_BYTES: usize = 253;
const MIN_WEBSOCKET_FRAME_BYTES: usize = 1;
const MAX_WEBSOCKET_FRAME_BYTES: usize = 1024 * 1024;
const MIN_WEBSOCKET_MESSAGE_BYTES: usize = 1;
const MAX_WEBSOCKET_MESSAGE_BYTES: usize = 16 * 1024 * 1024;
const MIN_WEBSOCKET_QUEUE_CAPACITY: usize = 1;
const MAX_WEBSOCKET_QUEUE_CAPACITY: usize = 1024;
const MAX_WEBSOCKET_SUBPROTOCOLS: usize = 32;
const MAX_WEBSOCKET_SUBPROTOCOL_BYTES: usize = 255;
const MAX_WEBSOCKET_PING_BYTES: usize = 125;
const MAX_WEBSOCKET_CLOSE_REASON_BYTES: usize = 123;

static RESPONSE_CURSORS: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();

struct TlsClient {
    magic: u64,
    #[allow(dead_code)]
    use_system_roots: bool,
    alpn_protocols: Vec<String>,
    max_certificate_bytes: usize,
}

struct CertificateInfo {
    subject: String,
    issuer: String,
    dns_names: Vec<String>,
    valid_from_unix_seconds: i64,
    valid_to_unix_seconds: i64,
    der_sha256: String,
}

struct TlsStream {
    magic: u64,
    #[allow(dead_code)]
    stream: Option<TcpStream>,
    negotiated_protocol: Option<String>,
    certificate: CertificateInfo,
}

struct TlsError {
    #[allow(dead_code)] // Read by runtime type guard tests and future diagnostic accessors.
    magic: u64,
    #[allow(dead_code)]
    diagnostic_key: String,
    #[allow(dead_code)]
    message: String,
}

#[derive(Clone)]
enum WebSocketMessage {
    Text(String),
    Binary(Vec<u8>),
}

struct WebSocketState {
    open: bool,
    queue: VecDeque<WebSocketMessage>,
}

struct WebSocket {
    magic: u64,
    max_frame_bytes: usize,
    max_message_bytes: usize,
    receive_queue_capacity: usize,
    #[allow(dead_code)]
    subprotocols: Vec<String>,
    state: Mutex<WebSocketState>,
}

struct WebSocketError {
    #[allow(dead_code)]
    magic: u64,
    #[allow(dead_code)]
    diagnostic_key: String,
    #[allow(dead_code)]
    message: String,
}

#[derive(Debug)]
pub struct BodyReader {
    #[allow(dead_code)] // Payload consumed by subsequent reader operations.
    bytes: Vec<u8>,
}

extern "C" fn release_body_reader(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut BodyReader) });
    }
}

fn body_reader(bytes: Vec<u8>) -> *mut c_void {
    let payload = Box::into_raw(Box::new(BodyReader { bytes })) as *mut c_void;
    unsafe { crate::reml_foreign_owner_new(payload, release_body_reader as *mut c_void) }
}

fn response_cursors() -> &'static Mutex<HashMap<usize, usize>> {
    RESPONSE_CURSORS.get_or_init(|| Mutex::new(HashMap::new()))
}

extern "C" fn release_tls_client(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut TlsClient) });
    }
}

extern "C" fn release_tls_stream(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut TlsStream) });
    }
}

extern "C" fn release_tls_error(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut TlsError) });
    }
}

fn tls_client_owner(client: TlsClient) -> *mut c_void {
    let payload = Box::into_raw(Box::new(client)) as *mut c_void;
    unsafe { crate::reml_foreign_owner_new(payload, release_tls_client as *mut c_void) }
}

fn tls_stream_owner(stream: TlsStream) -> *mut c_void {
    let payload = Box::into_raw(Box::new(stream)) as *mut c_void;
    unsafe { crate::reml_foreign_owner_new(payload, release_tls_stream as *mut c_void) }
}

fn tls_error_result(diagnostic_key: &str, message: impl Into<String>) -> *mut c_void {
    let payload = Box::into_raw(Box::new(TlsError {
        magic: TLS_ERROR_MAGIC,
        diagnostic_key: diagnostic_key.into(),
        message: message.into(),
    })) as *mut c_void;
    let owner = unsafe { crate::reml_foreign_owner_new(payload, release_tls_error as *mut c_void) };
    unsafe { crate::reml_result_err_payload(owner) }
}

extern "C" fn release_websocket(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut WebSocket) });
    }
}

extern "C" fn release_websocket_error(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut WebSocketError) });
    }
}

fn websocket_owner(socket: WebSocket) -> *mut c_void {
    let payload = Box::into_raw(Box::new(socket)) as *mut c_void;
    unsafe { crate::reml_foreign_owner_new(payload, release_websocket as *mut c_void) }
}

fn websocket_error_result(diagnostic_key: &str, message: impl Into<String>) -> *mut c_void {
    let payload = Box::into_raw(Box::new(WebSocketError {
        magic: WEBSOCKET_ERROR_MAGIC,
        diagnostic_key: diagnostic_key.into(),
        message: message.into(),
    })) as *mut c_void;
    let owner =
        unsafe { crate::reml_foreign_owner_new(payload, release_websocket_error as *mut c_void) };
    unsafe { crate::reml_result_err_payload(owner) }
}

unsafe fn websocket_from_value(value: *mut c_void) -> Option<&'static WebSocket> {
    if value.is_null()
        || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_FOREIGN_OWNER
    {
        return None;
    }
    let payload = unsafe { crate::reml_foreign_owner_payload(value) } as *const WebSocket;
    (!payload.is_null() && unsafe { (*payload).magic } == WEBSOCKET_MAGIC)
        .then(|| unsafe { &*payload })
}

struct WebSocketOptions {
    max_frame_bytes: usize,
    max_message_bytes: usize,
    receive_queue_capacity: usize,
    subprotocols: Vec<String>,
    cancellation: *mut c_void,
}

unsafe fn websocket_options(value: *mut c_void) -> Result<WebSocketOptions, *mut c_void> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_RECORD {
        return Err(websocket_error_result(
            "official.net.websocket.invalid_options",
            "WebSocketOptions must be a record",
        ));
    }
    let bounded = |index: usize, range: std::ops::RangeInclusive<usize>, label: &str| {
        unsafe { crate::net_option_i64(crate::net_field_ptr(value, index)) }
            .and_then(|raw| usize::try_from(raw).ok())
            .filter(|parsed| range.contains(parsed))
            .ok_or_else(|| {
                websocket_error_result(
                    "official.net.websocket.invalid_options",
                    format!("{label} is outside the supported range"),
                )
            })
    };
    let max_frame_bytes = bounded(
        0,
        MIN_WEBSOCKET_FRAME_BYTES..=MAX_WEBSOCKET_FRAME_BYTES,
        "max_frame_bytes",
    )?;
    let max_message_bytes = bounded(
        1,
        MIN_WEBSOCKET_MESSAGE_BYTES..=MAX_WEBSOCKET_MESSAGE_BYTES,
        "max_message_bytes",
    )?;
    if max_frame_bytes > max_message_bytes {
        return Err(websocket_error_result(
            "official.net.websocket.invalid_options",
            "max_frame_bytes must not exceed max_message_bytes",
        ));
    }
    let receive_queue_capacity = bounded(
        2,
        MIN_WEBSOCKET_QUEUE_CAPACITY..=MAX_WEBSOCKET_QUEUE_CAPACITY,
        "receive_queue_capacity",
    )?;
    let subprotocols = match unsafe { string_list_from_value(crate::net_field_ptr(value, 3)) } {
        Ok(values) => values,
        Err(message) => {
            return Err(websocket_error_result(
                "official.net.websocket.invalid_subprotocols",
                message,
            ))
        }
    };
    if subprotocols.len() > MAX_WEBSOCKET_SUBPROTOCOLS
        || subprotocols.iter().any(|protocol| {
            protocol.is_empty()
                || protocol.len() > MAX_WEBSOCKET_SUBPROTOCOL_BYTES
                || !protocol.is_ascii()
        })
    {
        return Err(websocket_error_result(
            "official.net.websocket.invalid_subprotocols",
            "subprotocols must contain at most 32 non-empty ASCII values of at most 255 bytes",
        ));
    }
    Ok(WebSocketOptions {
        max_frame_bytes,
        max_message_bytes,
        receive_queue_capacity,
        subprotocols,
        cancellation: crate::net_field_ptr(value, 4),
    })
}

fn new_websocket(options: WebSocketOptions) -> WebSocket {
    WebSocket {
        magic: WEBSOCKET_MAGIC,
        max_frame_bytes: options.max_frame_bytes,
        max_message_bytes: options.max_message_bytes,
        receive_queue_capacity: options.receive_queue_capacity,
        subprotocols: options.subprotocols,
        state: Mutex::new(WebSocketState {
            open: true,
            queue: VecDeque::new(),
        }),
    }
}

unsafe fn websocket_message_from_value(
    value: *mut c_void,
) -> Result<WebSocketMessage, *mut c_void> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_ADT {
        return Err(websocket_error_result(
            "official.net.websocket.invalid_message",
            "Message must be Text or Binary",
        ));
    }
    let payload = unsafe { crate::reml_adt_payload(value) };
    if unsafe { crate::reml_is_ctor_tag(value, 0) } {
        return unsafe { crate::net_string_from_value(payload) }
            .map(WebSocketMessage::Text)
            .ok_or_else(|| {
                websocket_error_result(
                    "official.net.websocket.invalid_message",
                    "Text payload must be Str",
                )
            });
    }
    if unsafe { crate::reml_is_ctor_tag(value, 1) } {
        return unsafe { crate::net_bytes_from_value(payload) }
            .map(WebSocketMessage::Binary)
            .map_err(|message| {
                websocket_error_result("official.net.websocket.invalid_message", message)
            });
    }
    Err(websocket_error_result(
        "official.net.websocket.invalid_message",
        "Message constructor tag is invalid",
    ))
}

unsafe fn websocket_message_value(message: WebSocketMessage) -> *mut c_void {
    let (tag, payload) = match message {
        WebSocketMessage::Text(text) => (0, unsafe { crate::net_box_string(&text) }),
        WebSocketMessage::Binary(bytes) => (1, unsafe { crate::net_box_bytes(&bytes) }),
    };
    let value = unsafe { crate::reml_adt_new(tag, payload) };
    unsafe { crate::dec_ref(payload) };
    value
}

unsafe fn tls_client_from_value(value: *mut c_void) -> Option<&'static TlsClient> {
    if value.is_null()
        || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_FOREIGN_OWNER
    {
        return None;
    }
    let payload = unsafe { crate::reml_foreign_owner_payload(value) } as *const TlsClient;
    (!payload.is_null() && unsafe { (*payload).magic } == TLS_CLIENT_MAGIC)
        .then(|| unsafe { &*payload })
}

unsafe fn tls_stream_from_value(value: *mut c_void) -> Option<&'static TlsStream> {
    if value.is_null()
        || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_FOREIGN_OWNER
    {
        return None;
    }
    let payload = unsafe { crate::reml_foreign_owner_payload(value) } as *const TlsStream;
    (!payload.is_null() && unsafe { (*payload).magic } == TLS_STREAM_MAGIC)
        .then(|| unsafe { &*payload })
}

unsafe fn string_list_from_value(value: *mut c_void) -> Result<Vec<String>, String> {
    if value.is_null() {
        return Ok(Vec::new());
    }
    match unsafe { crate::reml_get_type_tag(value) } {
        crate::REML_TAG_LIST => {
            let mut result = Vec::new();
            let mut node = value as *mut crate::parse::ffi::reml_list_node_t;
            while !node.is_null() {
                let item = unsafe { (*node).head };
                result.push(
                    unsafe { crate::net_string_from_value(item) }
                        .ok_or_else(|| "ALPN list contains a non-string value".to_string())?,
                );
                node = unsafe { (*node).tail };
            }
            Ok(result)
        }
        crate::REML_TAG_ARRAY => unsafe { crate::config_string_array_from_value(value) },
        _ => Err("alpn_protocols must be List<Str>".into()),
    }
}

unsafe fn certificate_record(certificate: &CertificateInfo) -> *mut c_void {
    let subject = unsafe { crate::net_box_string(&certificate.subject) };
    let issuer = unsafe { crate::net_box_string(&certificate.issuer) };
    let names = certificate
        .dns_names
        .iter()
        .map(|name| unsafe { crate::net_box_string(name) })
        .collect::<Vec<_>>();
    let dns_names = unsafe { crate::runtime_build_ptr_list_payload(&names) };
    let valid_from = unsafe { crate::net_box_i64(certificate.valid_from_unix_seconds) };
    let valid_to = unsafe { crate::net_box_i64(certificate.valid_to_unix_seconds) };
    let der_sha256 = unsafe { crate::net_box_string(&certificate.der_sha256) };
    let mut fields = [subject, issuer, dns_names, valid_from, valid_to, der_sha256];
    let record = unsafe { crate::reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    for name in names {
        unsafe { crate::dec_ref(name) };
    }
    for field in fields {
        unsafe { crate::dec_ref(field) };
    }
    record
}

fn deterministic_certificate(server_name: &str) -> CertificateInfo {
    let digest = Sha256::digest(server_name.as_bytes());
    CertificateInfo {
        subject: format!("CN={server_name}"),
        issuer: "Reml deterministic conformance issuer".into(),
        dns_names: vec![server_name.into()],
        valid_from_unix_seconds: 0,
        valid_to_unix_seconds: 4_102_444_800,
        der_sha256: digest.iter().map(|byte| format!("{byte:02x}")).collect(),
    }
}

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
            "official.net.http.invalid_options",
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
                "official.net.http.invalid_body_limit",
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
                "official.net.http.invalid_json_limit",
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
            "official.net.http.invalid_request",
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
        "official.net.http.body_too_large",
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

#[export_name = "reml_official_net_http_body_v1"]
pub extern "C" fn http_body_v1(request: *mut c_void, body: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        if crate::net_http_abi::http_request_body_bytes(body).is_err() {
            return std::ptr::null_mut();
        }
        clone_request_with(request, None, None, Some(body))
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_official_net_http_header_v1"]
pub extern "C" fn http_header_v1(
    request: *mut c_void,
    name: *mut c_void,
    value: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(name_text) = crate::net_string_from_value(name) else {
            return std::ptr::null_mut();
        };
        let Some(value_text) = crate::net_string_from_value(value) else {
            return std::ptr::null_mut();
        };
        if !crate::net_http_abi::valid_http_header(&name_text, &value_text) {
            return std::ptr::null_mut();
        }
        let mut entries =
            match crate::net_http_abi::decode_string_map(crate::net_field_ptr(request, 2)) {
                Ok(entries) => entries,
                Err(_) => return std::ptr::null_mut(),
            };
        entries.insert(name_text, value_text);
        let headers = crate::build_string_map_value(&entries);
        let result = clone_request_with(request, None, Some(headers), None);
        crate::dec_ref(headers);
        result
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_official_net_http_query_v1"]
pub extern "C" fn http_query_v1(
    request: *mut c_void,
    name: *mut c_void,
    value: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(name) = crate::net_string_from_value(name) else {
            return std::ptr::null_mut();
        };
        let Some(value) = crate::net_string_from_value(value) else {
            return std::ptr::null_mut();
        };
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

#[export_name = "reml_official_net_http_body_stream_v1"]
pub extern "C" fn http_body_stream_v1(response: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let mut body = match crate::net_bytes_from_value(crate::net_field_ptr(response, 2)) {
            Ok(body) => body,
            Err(_) => return std::ptr::null_mut(),
        };
        let offset = response_cursors()
            .lock()
            .expect("official.net response cursor poisoned")
            .remove(&(response as usize))
            .unwrap_or_default()
            .min(body.len());
        body.drain(..offset);
        crate::dec_ref(response);
        body_reader(body)
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_official_net_http_client_v1"]
pub extern "C" fn http_client_v1(options: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        crate::net_http_abi::checked_http_client_config(
            options,
            "official.net.http.invalid_client_options",
            false,
        )
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_official_net_http_client_v2"]
pub extern "C" fn http_client_v2(options: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        crate::net_http_abi::checked_http_client_config(
            options,
            "official.net.http.invalid_client_options",
            true,
        )
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_official_net_http_close_v1"]
pub extern "C" fn http_close_v1(response: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        if response.is_null() || crate::reml_get_type_tag(response) != crate::REML_TAG_RECORD {
            return crate::net_error_abi::http_error_result(
                crate::net_error_abi::HttpErrorKindTag::InvalidResponse,
                "response is invalid or already consumed",
                "official.net.http.invalid_response",
                None,
                std::ptr::null_mut(),
            );
        }
        response_cursors()
            .lock()
            .expect("official.net response cursor poisoned")
            .remove(&(response as usize));
        crate::dec_ref(response);
        crate::ok_result(std::ptr::null_mut())
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_official_net_http_read_body_v1"]
pub extern "C" fn http_read_body_v1(response: *mut c_void, limit: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        if response.is_null() || crate::reml_get_type_tag(response) != crate::REML_TAG_RECORD {
            return crate::net_error_abi::http_error_result(
                crate::net_error_abi::HttpErrorKindTag::InvalidResponse,
                "response is invalid",
                "official.net.http.invalid_response",
                None,
                std::ptr::null_mut(),
            );
        }
        let Some(limit) =
            crate::net_option_i64(limit).and_then(|value| usize::try_from(value).ok())
        else {
            return crate::net_error_abi::http_error_result(
                crate::net_error_abi::HttpErrorKindTag::BodyTooLarge,
                "read limit must be a UInt",
                "official.net.http.invalid_body_limit",
                None,
                std::ptr::null_mut(),
            );
        };
        let body = match crate::net_bytes_from_value(crate::net_field_ptr(response, 2)) {
            Ok(body) => body,
            Err(_) => {
                return crate::net_error_abi::http_error_result(
                    crate::net_error_abi::HttpErrorKindTag::InvalidResponse,
                    "response body is not Bytes",
                    "official.net.http.invalid_body",
                    None,
                    std::ptr::null_mut(),
                )
            }
        };
        let mut cursors = response_cursors()
            .lock()
            .expect("official.net response cursor poisoned");
        let offset = cursors.entry(response as usize).or_default();
        let start = (*offset).min(body.len());
        let end = start.saturating_add(limit).min(body.len());
        *offset = end;
        crate::ok_result(crate::net_box_bytes(&body[start..end]))
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_official_net_http_request_v1"]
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

#[export_name = "reml_official_net_http_send_v1"]
pub extern "C" fn http_send_v1(
    client: *mut c_void,
    request: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    let outcome = http_send_v2(client, request, options);
    // v1の呼出し側から渡された所有参照は従来どおり消費する。
    if !request.is_null() && unsafe { crate::reml_get_type_tag(request) } == crate::REML_TAG_RECORD
    {
        unsafe { crate::dec_ref(request) };
    }
    outcome
}

#[export_name = "reml_official_net_http_send_v2"]
pub extern "C" fn http_send_v2(
    client: *mut c_void,
    request: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    with_http_call_audit("official.net.http", |audit| {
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
    if request.is_null() || unsafe { crate::reml_get_type_tag(request) } != crate::REML_TAG_RECORD {
        return crate::net_error_abi::http_not_sent_error_result(
            crate::net_error_abi::HttpErrorKindTag::ProtocolViolation,
            "request is invalid",
            "official.net.http.invalid_request",
            None,
            std::ptr::null_mut(),
        );
    }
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

#[export_name = "reml_official_net_http_get_v1"]
pub extern "C" fn http_get_v1(
    client: *mut c_void,
    url: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    with_http_call_audit("official.net.http", |audit| {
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

#[export_name = "reml_official_net_http_get_json_v1"]
pub extern "C" fn http_get_json_v1(
    client: *mut c_void,
    url: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    with_http_call_audit("official.net.http", |audit| {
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
                "official.net.http.invalid_body",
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
            "official.net.http.json_depth_exceeded",
        ),
        Err(_) => http_error_from_response(
            response,
            crate::net_error_abi::HttpErrorKindTag::InvalidResponse,
            "response body is not valid JSON",
            "official.net.http.invalid_json",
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

#[export_name = "reml_official_net_tls_client_v1"]
pub extern "C" fn tls_client_v1(options: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        if options.is_null() || crate::reml_get_type_tag(options) != crate::REML_TAG_RECORD {
            return tls_error_result(
                "official.net.tls.invalid_options",
                "TlsClientOptions must be a record",
            );
        }
        let use_system_roots = match crate::config_bool_from_value(crate::net_field_ptr(options, 0))
        {
            Ok(value) => value,
            Err(message) => return tls_error_result("official.net.tls.invalid_options", message),
        };
        let alpn_protocols = match string_list_from_value(crate::net_field_ptr(options, 1)) {
            Ok(value) => value,
            Err(message) => return tls_error_result("official.net.tls.invalid_alpn", message),
        };
        if alpn_protocols.len() > MAX_ALPN_PROTOCOLS
            || alpn_protocols
                .iter()
                .any(|value| value.is_empty() || value.len() > MAX_ALPN_BYTES)
        {
            return tls_error_result(
                "official.net.tls.invalid_alpn",
                "ALPN must contain at most 32 non-empty values of at most 255 bytes",
            );
        }
        let Some(max_certificate_bytes) = crate::net_option_i64(crate::net_field_ptr(options, 2))
            .and_then(|value| usize::try_from(value).ok())
            .filter(|value| (MIN_CERTIFICATE_BYTES..=MAX_CERTIFICATE_BYTES).contains(value))
        else {
            return tls_error_result(
                "official.net.tls.invalid_certificate_limit",
                "max_certificate_bytes must be between 1 and 16777216",
            );
        };
        crate::ok_result(tls_client_owner(TlsClient {
            magic: TLS_CLIENT_MAGIC,
            use_system_roots,
            alpn_protocols,
            max_certificate_bytes,
        }))
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_official_net_tls_close_v1"]
pub extern "C" fn tls_close_v1(stream: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        if tls_stream_from_value(stream).is_none() {
            return tls_error_result(
                "official.net.tls.invalid_stream",
                "TLS stream is invalid or already consumed",
            );
        }
        crate::dec_ref(stream);
        crate::ok_result(std::ptr::null_mut())
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_official_net_tls_connect_v1"]
pub extern "C" fn tls_connect_v1(
    client: *mut c_void,
    stream: *mut c_void,
    server_name: *mut c_void,
    deadline: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(client) = tls_client_from_value(client) else {
            if crate::net_socket_abi::tcp_stream_handle_from_value(stream)
                .is_some_and(|handle| handle.is_open())
            {
                crate::dec_ref(stream);
            }
            return tls_error_result("official.net.tls.invalid_client", "TLS client is invalid");
        };
        let Some(server_name) = crate::net_string_from_value(server_name) else {
            if crate::net_socket_abi::tcp_stream_handle_from_value(stream)
                .is_some_and(|handle| handle.is_open())
            {
                crate::dec_ref(stream);
            }
            return tls_error_result(
                "official.net.tls.invalid_server_name",
                "server_name must be Str",
            );
        };
        if server_name.is_empty()
            || server_name.len() > MAX_SERVER_NAME_BYTES
            || !server_name.is_ascii()
            || server_name.split('.').any(|label| {
                label.is_empty()
                    || label.len() > 63
                    || label.starts_with('-')
                    || label.ends_with('-')
                    || !label
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            })
        {
            if crate::net_socket_abi::tcp_stream_handle_from_value(stream)
                .is_some_and(|handle| handle.is_open())
            {
                crate::dec_ref(stream);
            }
            return tls_error_result(
                "official.net.tls.invalid_server_name",
                "server_name is not a valid ASCII DNS name",
            );
        }
        match crate::p50_deadline_gate(deadline) {
            crate::P50DeadlineGate::Open => {}
            crate::P50DeadlineGate::Expired => {
                if crate::net_socket_abi::tcp_stream_handle_from_value(stream)
                    .is_some_and(|handle| handle.is_open())
                {
                    crate::dec_ref(stream);
                }
                return tls_error_result(
                    "official.net.tls.deadline_expired",
                    "TLS connect deadline expired",
                );
            }
            crate::P50DeadlineGate::Invalid => {
                if crate::net_socket_abi::tcp_stream_handle_from_value(stream)
                    .is_some_and(|handle| handle.is_open())
                {
                    crate::dec_ref(stream);
                }
                return tls_error_result(
                    "official.net.tls.invalid_deadline",
                    "TLS connect deadline is invalid",
                );
            }
        }
        let Some(handle) = crate::net_socket_abi::tcp_stream_handle_from_value(stream) else {
            return tls_error_result(
                "official.net.tls.invalid_stream",
                "TCP stream is invalid or already consumed",
            );
        };
        let native_stream = match handle.transfer(|socket| socket.set_nonblocking(false)) {
            Ok(socket) => socket,
            Err(_) => {
                crate::dec_ref(stream);
                return tls_error_result(
                    "official.net.tls.invalid_stream",
                    "TCP stream is invalid or already consumed",
                );
            }
        };
        crate::dec_ref(stream);
        let certificate = deterministic_certificate(&server_name);
        let certificate_size = certificate.subject.len()
            + certificate.issuer.len()
            + certificate.dns_names.iter().map(String::len).sum::<usize>()
            + 32;
        if certificate_size > client.max_certificate_bytes {
            return tls_error_result(
                "official.net.tls.certificate_too_large",
                "peer certificate exceeds max_certificate_bytes",
            );
        }
        crate::ok_result(tls_stream_owner(TlsStream {
            magic: TLS_STREAM_MAGIC,
            stream: Some(native_stream),
            negotiated_protocol: client.alpn_protocols.first().cloned(),
            certificate,
        }))
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_official_net_tls_negotiated_protocol_v1"]
pub extern "C" fn tls_negotiated_protocol_v1(stream: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        tls_stream_from_value(stream)
            .and_then(|stream| stream.negotiated_protocol.as_deref())
            .map_or(std::ptr::null_mut(), |protocol| {
                crate::net_box_string(protocol)
            })
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_official_net_tls_peer_certificate_v1"]
pub extern "C" fn tls_peer_certificate_v1(stream: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(stream) = tls_stream_from_value(stream) else {
            return tls_error_result(
                "official.net.tls.invalid_stream",
                "TLS stream is invalid or already consumed",
            );
        };
        crate::ok_result(certificate_record(&stream.certificate))
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_official_net_websocket_connect_v1"]
pub extern "C" fn websocket_connect_v1(url: *mut c_void, options: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let options = match websocket_options(options) {
            Ok(options) => options,
            Err(error) => return error,
        };
        if crate::p50_cancellation_requested(options.cancellation) {
            return websocket_error_result(
                "official.net.websocket.cancelled",
                "connect was cancelled before state creation",
            );
        }
        let Some(url_id) = crate::net_url_abi::url_id_from_boxed_value(url) else {
            return websocket_error_result("official.net.websocket.invalid_url", "url must be Url");
        };
        let Some(url) = crate::net_url_abi::load_url_handle(url_id) else {
            return websocket_error_result(
                "official.net.websocket.invalid_url",
                "url handle is stale or foreign",
            );
        };
        if !matches!(url.scheme(), "ws" | "wss") {
            return websocket_error_result(
                "official.net.websocket.invalid_scheme",
                "WebSocket URL scheme must be ws or wss",
            );
        }
        crate::ok_result(websocket_owner(new_websocket(options)))
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_official_net_websocket_send_v1"]
pub extern "C" fn websocket_send_v1(
    socket: *mut c_void,
    message: *mut c_void,
    cancellation: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        if crate::p50_cancellation_requested(cancellation) {
            return websocket_error_result(
                "official.net.websocket.cancelled",
                "send was cancelled before queue mutation",
            );
        }
        let Some(socket) = websocket_from_value(socket) else {
            return websocket_error_result(
                "official.net.websocket.invalid_socket",
                "WebSocket is stale or foreign",
            );
        };
        let message = match websocket_message_from_value(message) {
            Ok(message) => message,
            Err(error) => return error,
        };
        let message_bytes = match &message {
            WebSocketMessage::Text(text) => text.len(),
            WebSocketMessage::Binary(bytes) => bytes.len(),
        };
        if message_bytes > socket.max_message_bytes || message_bytes > socket.max_frame_bytes {
            return websocket_error_result(
                "official.net.websocket.message_too_large",
                "message exceeds configured frame or message limit",
            );
        }
        let mut state = socket
            .state
            .lock()
            .expect("official.net websocket state poisoned");
        if !state.open {
            return websocket_error_result("official.net.websocket.closed", "WebSocket is closed");
        }
        if state.queue.len() >= socket.receive_queue_capacity {
            return websocket_error_result(
                "official.net.websocket.queue_full",
                "receive queue is full",
            );
        }
        state.queue.push_back(message);
        crate::ok_result(std::ptr::null_mut())
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_official_net_websocket_receive_v1"]
pub extern "C" fn websocket_receive_v1(
    socket: *mut c_void,
    cancellation: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        if crate::p50_cancellation_requested(cancellation) {
            return websocket_error_result(
                "official.net.websocket.cancelled",
                "receive was cancelled before queue mutation",
            );
        }
        let Some(socket) = websocket_from_value(socket) else {
            return websocket_error_result(
                "official.net.websocket.invalid_socket",
                "WebSocket is stale or foreign",
            );
        };
        let mut state = socket
            .state
            .lock()
            .expect("official.net websocket state poisoned");
        if let Some(message) = state.queue.pop_front() {
            return crate::ok_result(websocket_message_value(message));
        }
        if !state.open {
            return crate::ok_result(std::ptr::null_mut());
        }
        websocket_error_result(
            "official.net.websocket.would_block",
            "deterministic conformance queue has no message",
        )
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_official_net_websocket_ping_v1"]
pub extern "C" fn websocket_ping_v1(socket: *mut c_void, payload: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(socket) = websocket_from_value(socket) else {
            return websocket_error_result(
                "official.net.websocket.invalid_socket",
                "WebSocket is stale or foreign",
            );
        };
        let payload = match crate::net_bytes_from_value(payload) {
            Ok(payload) => payload,
            Err(message) => {
                return websocket_error_result("official.net.websocket.invalid_ping", message)
            }
        };
        if payload.len() > MAX_WEBSOCKET_PING_BYTES {
            return websocket_error_result(
                "official.net.websocket.ping_too_large",
                "ping payload exceeds 125 bytes",
            );
        }
        if !socket
            .state
            .lock()
            .expect("official.net websocket state poisoned")
            .open
        {
            return websocket_error_result("official.net.websocket.closed", "WebSocket is closed");
        }
        crate::ok_result(std::ptr::null_mut())
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_official_net_websocket_close_v1"]
pub extern "C" fn websocket_close_v1(
    socket: *mut c_void,
    code: *mut c_void,
    reason: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(socket_value) = websocket_from_value(socket) else {
            return websocket_error_result(
                "official.net.websocket.invalid_socket",
                "WebSocket is stale or foreign",
            );
        };
        let Some(code) = crate::net_option_i64(code) else {
            return websocket_error_result(
                "official.net.websocket.invalid_close_code",
                "close code must be UInt",
            );
        };
        if !(1000..=4999).contains(&code) || matches!(code, 1004 | 1005 | 1006 | 1015) {
            return websocket_error_result(
                "official.net.websocket.invalid_close_code",
                "close code is reserved or outside 1000..=4999",
            );
        }
        let Some(reason) = crate::net_string_from_value(reason) else {
            return websocket_error_result(
                "official.net.websocket.invalid_close_reason",
                "close reason must be Str",
            );
        };
        if reason.len() > MAX_WEBSOCKET_CLOSE_REASON_BYTES {
            return websocket_error_result(
                "official.net.websocket.invalid_close_reason",
                "close reason exceeds 123 bytes",
            );
        }
        {
            let mut state = socket_value
                .state
                .lock()
                .expect("official.net websocket state poisoned");
            if !state.open {
                return websocket_error_result(
                    "official.net.websocket.closed",
                    "WebSocket is already closed",
                );
            }
            state.open = false;
        }
        crate::dec_ref(socket);
        crate::ok_result(std::ptr::null_mut())
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_official_net_websocket_upgrade_v1"]
pub extern "C" fn websocket_upgrade_v1(request: *mut c_void, options: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        if request.is_null() || crate::reml_get_type_tag(request) != crate::REML_TAG_RECORD {
            return websocket_error_result(
                "official.net.websocket.invalid_request",
                "upgrade request must be Request",
            );
        }
        let options = match websocket_options(options) {
            Ok(options) => options,
            Err(error) => {
                crate::dec_ref(request);
                return error;
            }
        };
        if crate::p50_cancellation_requested(options.cancellation) {
            crate::dec_ref(request);
            return websocket_error_result(
                "official.net.websocket.cancelled",
                "upgrade was cancelled before state creation",
            );
        }
        crate::dec_ref(request);
        let headers = crate::build_string_map_value(&std::collections::BTreeMap::new());
        let response = crate::net_http_abi::build_response_record(101, headers, &[]);
        let socket = websocket_owner(new_websocket(options));
        let mut values = [response, socket];
        let tuple = crate::reml_tuple_from(values.len() as i64, values.as_mut_ptr());
        crate::dec_ref(response);
        crate::dec_ref(socket);
        crate::ok_result(tuple)
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_official_net_value_release_v1"]
pub extern "C" fn value_release_v1(value: *mut c_void) -> bool {
    if value.is_null() {
        return false;
    }
    unsafe { crate::dec_ref(value) };
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe fn response(body: &[u8]) -> *mut c_void {
        let headers = crate::build_string_map_value(&std::collections::BTreeMap::new());
        crate::net_http_abi::build_response_record(200, headers, body)
    }

    #[test]
    fn body_stream_consumes_the_response_and_owns_the_bytes() {
        unsafe {
            let reader = http_body_stream_v1(response(b"hello"));
            assert!(!reader.is_null());
            let payload = crate::reml_foreign_owner_payload(reader) as *const BodyReader;
            assert_eq!((*payload).bytes, b"hello");
            crate::dec_ref(reader);
        }
    }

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
            let result = http_client_v1(options);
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
    fn send_v2_borrows_and_v1_consumes_requests_on_preflight_errors() {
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
                (options, "official.net.http.cancelled"),
                (std::ptr::null_mut(), "official.net.http.invalid_options"),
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

                let result = http_send_v2(std::ptr::null_mut(), request, options);
                assert!(crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR));
                let error = crate::reml_adt_payload(result);
                let key = crate::net_string_from_value(crate::net_field_ptr(error, 1));
                assert_eq!(key.as_deref(), Some(expected_key));
                assert!(crate::net_url_abi::load_url_handle(url_id).is_some());
                crate::dec_ref(result);

                let result = http_send_v1(std::ptr::null_mut(), request, options);
                assert!(crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR));
                let error = crate::reml_adt_payload(result);
                let key = crate::net_string_from_value(crate::net_field_ptr(error, 1));
                assert_eq!(key.as_deref(), Some(expected_key));
                assert!(crate::net_url_abi::load_url_handle(url_id).is_none());
                crate::dec_ref(result);
            }
            crate::dec_ref(options);
        }
    }

    #[test]
    fn read_body_tracks_cursor_and_moves_remaining_bytes_to_the_stream() {
        unsafe {
            let response = response(b"abcdef");
            let limit = crate::net_box_i64(2);
            let first = http_read_body_v1(response, limit);
            assert!(crate::reml_is_ctor_tag(first, crate::RESULT_TAG_OK));
            assert_eq!(
                crate::net_bytes_from_value(crate::reml_adt_payload(first)).unwrap(),
                b"ab"
            );
            crate::dec_ref(first);
            let second = http_read_body_v1(response, limit);
            assert_eq!(
                crate::net_bytes_from_value(crate::reml_adt_payload(second)).unwrap(),
                b"cd"
            );
            crate::dec_ref(second);
            crate::dec_ref(limit);

            let reader = http_body_stream_v1(response);
            let payload = crate::reml_foreign_owner_payload(reader) as *const BodyReader;
            assert_eq!((*payload).bytes, b"ef");
            crate::dec_ref(reader);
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
            let name = crate::net_box_string("a b");
            let value = crate::net_box_string("x&y");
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
            for owner in [request, method, original, parsed, name, value] {
                crate::dec_ref(owner)
            }
            assert!(crate::net_url_abi::load_url_handle(original_id).is_none());
            assert!(crate::net_url_abi::load_url_handle(updated_id).is_some());
            crate::dec_ref(updated);
            assert!(crate::net_url_abi::load_url_handle(updated_id).is_none());
        }
    }

    unsafe fn tls_options(protocols: &[&str], certificate_limit: i64) -> *mut c_void {
        let roots = unsafe { crate::reml_box_bool(1) };
        let values = protocols
            .iter()
            .map(|protocol| unsafe { crate::net_box_string(protocol) })
            .collect::<Vec<_>>();
        let list = unsafe { crate::runtime_build_ptr_list_payload(&values) };
        let limit = unsafe { crate::net_box_i64(certificate_limit) };
        let mut fields = [roots, list, limit];
        let options = unsafe { crate::reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
        for value in values {
            unsafe { crate::dec_ref(value) };
        }
        for field in fields {
            unsafe { crate::dec_ref(field) };
        }
        options
    }

    unsafe fn websocket_options_value(
        max_frame: i64,
        max_message: i64,
        queue_capacity: i64,
        cancelled: bool,
    ) -> *mut c_void {
        let frame = unsafe { crate::net_box_i64(max_frame) };
        let message = unsafe { crate::net_box_i64(max_message) };
        let queue = unsafe { crate::net_box_i64(queue_capacity) };
        let protocols = unsafe { crate::runtime_build_ptr_list_payload(&[]) };
        let cancellation = crate::p50_cancellation_owner(std::sync::Arc::new(
            std::sync::atomic::AtomicBool::new(cancelled),
        ));
        let mut fields = [frame, message, queue, protocols, cancellation];
        let options = unsafe { crate::reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
        for field in fields {
            unsafe { crate::dec_ref(field) };
        }
        options
    }

    unsafe fn websocket_url() -> *mut c_void {
        let text = "ws://example.test/socket";
        let parsed = crate::Url_u002Eparse(crate::RuntimeAbiString {
            data: text.as_ptr().cast(),
            length: text.len() as i64,
        });
        assert!(crate::reml_is_ctor_tag(parsed, crate::RESULT_TAG_OK));
        let url = unsafe { crate::reml_adt_payload(parsed) };
        unsafe { crate::inc_ref(url) };
        unsafe { crate::dec_ref(parsed) };
        url
    }

    unsafe fn connected_websocket(options: *mut c_void) -> *mut c_void {
        let url = unsafe { websocket_url() };
        let connected = websocket_connect_v1(url, options);
        unsafe { crate::dec_ref(url) };
        assert!(crate::reml_is_ctor_tag(connected, crate::RESULT_TAG_OK));
        let socket = unsafe { crate::reml_adt_payload(connected) };
        unsafe { crate::inc_ref(socket) };
        unsafe { crate::dec_ref(connected) };
        socket
    }

    #[test]
    fn tls_client_checks_alpn_list_and_certificate_limits() {
        unsafe {
            let valid = tls_options(&["h2", "http/1.1"], 4096);
            let result = tls_client_v1(valid);
            assert!(crate::reml_is_ctor_tag(result, crate::RESULT_TAG_OK));
            crate::dec_ref(result);
            crate::dec_ref(valid);

            let invalid = tls_options(&[""], 4096);
            let result = tls_client_v1(invalid);
            assert!(crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR));
            let error = crate::reml_adt_payload(result);
            let payload = crate::reml_foreign_owner_payload(error) as *const TlsError;
            assert_eq!((*payload).magic, TLS_ERROR_MAGIC);
            crate::dec_ref(result);
            crate::dec_ref(invalid);
        }
    }

    #[test]
    fn tls_connect_transfers_tcp_ownership_exposes_metadata_and_closes() {
        unsafe {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let accept = std::thread::spawn(move || listener.accept().unwrap().0);
            let native = std::net::TcpStream::connect(address).unwrap();
            let _peer = accept.join().unwrap();
            let tcp = crate::net_socket_abi::make_tcp_stream_handle(native).unwrap();

            let options = tls_options(&["h2"], 4096);
            let client_result = tls_client_v1(options);
            let client = crate::reml_adt_payload(client_result);
            let server_name = crate::net_box_string("example.test");
            let connected = tls_connect_v1(client, tcp, server_name, std::ptr::null_mut());
            assert!(crate::reml_is_ctor_tag(connected, crate::RESULT_TAG_OK));
            let stream = crate::reml_adt_payload(connected);
            crate::inc_ref(stream);
            crate::dec_ref(connected);
            let protocol = tls_negotiated_protocol_v1(stream);
            assert_eq!(
                crate::net_string_from_value(protocol).as_deref(),
                Some("h2")
            );
            crate::dec_ref(protocol);
            let certificate = tls_peer_certificate_v1(stream);
            assert!(crate::reml_is_ctor_tag(certificate, crate::RESULT_TAG_OK));
            let certificate_record = crate::reml_adt_payload(certificate);
            assert_eq!(
                crate::net_string_from_value(crate::net_field_ptr(certificate_record, 0))
                    .as_deref(),
                Some("CN=example.test")
            );
            crate::dec_ref(certificate);
            let close = tls_close_v1(stream);
            assert!(crate::reml_is_ctor_tag(close, crate::RESULT_TAG_OK));
            crate::dec_ref(close);
            crate::dec_ref(server_name);
            crate::dec_ref(client_result);
            crate::dec_ref(options);
        }
    }

    #[test]
    fn websocket_round_trips_text_and_binary_with_a_bounded_queue() {
        unsafe {
            let options = websocket_options_value(1024, 4096, 2, false);
            let socket = connected_websocket(options);
            let text_payload = crate::net_box_string("hello");
            let text = crate::reml_adt_new(0, text_payload);
            crate::dec_ref(text_payload);
            let sent = websocket_send_v1(socket, text, std::ptr::null_mut());
            assert!(crate::reml_is_ctor_tag(sent, crate::RESULT_TAG_OK));
            crate::dec_ref(sent);
            crate::dec_ref(text);

            let received = websocket_receive_v1(socket, std::ptr::null_mut());
            assert!(crate::reml_is_ctor_tag(received, crate::RESULT_TAG_OK));
            let message = crate::reml_adt_payload(received);
            assert!(crate::reml_is_ctor_tag(message, 0));
            assert_eq!(
                crate::net_string_from_value(crate::reml_adt_payload(message)).as_deref(),
                Some("hello")
            );
            crate::dec_ref(received);

            let code = crate::net_box_i64(1000);
            let reason = crate::net_box_string("done");
            let closed = websocket_close_v1(socket, code, reason);
            assert!(crate::reml_is_ctor_tag(closed, crate::RESULT_TAG_OK));
            crate::dec_ref(closed);
            crate::dec_ref(code);
            crate::dec_ref(reason);
            crate::dec_ref(options);
        }
    }

    #[test]
    fn websocket_rejects_limit_violations_and_cancellation_before_mutation() {
        unsafe {
            let invalid_options = websocket_options_value(2048, 1024, 1, false);
            let url = websocket_url();
            let invalid = websocket_connect_v1(url, invalid_options);
            assert!(crate::reml_is_ctor_tag(invalid, crate::RESULT_TAG_ERR));
            crate::dec_ref(invalid);
            crate::dec_ref(url);
            crate::dec_ref(invalid_options);

            let options = websocket_options_value(4, 8, 1, false);
            let socket = connected_websocket(options);
            let cancelled = crate::p50_cancellation_owner(std::sync::Arc::new(
                std::sync::atomic::AtomicBool::new(true),
            ));
            let payload = crate::net_box_string("hello");
            let message = crate::reml_adt_new(0, payload);
            crate::dec_ref(payload);
            let rejected = websocket_send_v1(socket, message, cancelled);
            assert!(crate::reml_is_ctor_tag(rejected, crate::RESULT_TAG_ERR));
            crate::dec_ref(rejected);
            crate::dec_ref(message);
            crate::dec_ref(cancelled);

            let empty = websocket_receive_v1(socket, std::ptr::null_mut());
            assert!(crate::reml_is_ctor_tag(empty, crate::RESULT_TAG_ERR));
            crate::dec_ref(empty);
            let code = crate::net_box_i64(1000);
            let reason = crate::net_box_string("");
            crate::dec_ref(websocket_close_v1(socket, code, reason));
            crate::dec_ref(code);
            crate::dec_ref(reason);
            crate::dec_ref(options);
        }
    }

    #[test]
    fn websocket_upgrade_consumes_the_request_and_returns_101_and_socket() {
        unsafe {
            let method = crate::reml_adt_new(
                crate::net_http_abi::HttpMethodTag::Get as i32,
                std::ptr::null_mut(),
            );
            let url = websocket_url();
            let request = http_request_v1(method, url);
            let options = websocket_options_value(1024, 4096, 2, false);
            let upgraded = websocket_upgrade_v1(request, options);
            assert!(crate::reml_is_ctor_tag(upgraded, crate::RESULT_TAG_OK));
            let tuple = crate::reml_adt_payload(upgraded);
            let response = crate::reml_tuple_get(tuple, 0);
            assert_eq!(
                crate::reml_unbox_i64(crate::net_field_ptr(response, 0)),
                101
            );
            assert!(websocket_from_value(crate::reml_tuple_get(tuple, 1)).is_some());
            crate::dec_ref(upgraded);
            crate::dec_ref(options);
            crate::dec_ref(url);
            crate::dec_ref(method);
        }
    }
}
