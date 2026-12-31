use super::{
    dec_ref, reml_is_ctor_tag, reml_runtime_diag_add_hint, reml_runtime_diag_builder,
    reml_runtime_diag_finish, reml_runtime_diag_with_code,
    reml_runtime_diagnostics_builder_checked_v1, reml_runtime_diagnostics_finish_checked_v1,
    reml_runtime_diagnostics_release_v1, reml_tuple_get, take_runtime_abi_diagnostics,
    RuntimeAbiString,
};
use crate::prelude::ensure::GuardDiagnostic;
use serde_json::Value;
use std::ffi::c_void;
use std::fs;
use std::net::TcpListener;
use std::path::PathBuf;

unsafe extern "C" {
    fn reml_box_string(value: crate::parse::ffi::reml_string_t) -> *mut c_void;
    fn reml_box_i64(value: i64) -> *mut c_void;
    fn reml_box_float(value: f64) -> *mut c_void;
    fn reml_box_bool(value: u8) -> *mut c_void;
    fn reml_closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
    fn reml_unbox_i64(value: *mut c_void) -> i64;
    fn reml_unbox_bool(value: *mut c_void) -> bool;
    fn reml_unbox_float(value: *mut c_void) -> f64;
    fn reml_record_from(field_count: i64, values: *mut *mut c_void) -> *mut c_void;
    fn reml_adt_new(tag: i32, payload: *mut c_void) -> *mut c_void;
    fn reml_array_from(field_count: i64, values: *mut *mut c_void) -> *mut c_void;
    fn reml_is_ctor_Ok(value: *mut c_void) -> bool;
    fn reml_is_ctor_Err(value: *mut c_void) -> bool;
    fn reml_ctor_payload_Ok(value: *mut c_void) -> *mut c_void;
    fn reml_ctor_payload_Err(value: *mut c_void) -> *mut c_void;
    fn Map_u002Eempty_map() -> *mut c_void;
    fn std_u002Eplatform_u002Emac_u002Ecocoa_u002Efoundation_u002Ensstring_utf16_len(
        value: crate::parse::ffi::reml_string_t,
    ) -> i64;

    fn Flags_u002Ebuilder() -> *mut c_void;
    fn CliBuilder_u002Eflag(
        builder: *mut c_void,
        name: crate::parse::ffi::reml_string_t,
        help: crate::parse::ffi::reml_string_t,
    ) -> *mut c_void;
    fn CliBuilder_u002Earg(
        builder: *mut c_void,
        name: crate::parse::ffi::reml_string_t,
        help: crate::parse::ffi::reml_string_t,
    ) -> *mut c_void;
    fn CliBuilder_u002Ecommand(
        builder: *mut c_void,
        name: crate::parse::ffi::reml_string_t,
        help: crate::parse::ffi::reml_string_t,
        spec: *mut c_void,
    ) -> *mut c_void;
    fn CliBuilder_u002Ebuild(builder: *mut c_void) -> *mut c_void;
    fn Flags_u002Eparse(spec: *mut c_void, argv: *mut c_void) -> *mut c_void;
    fn Flags_u002Eget_flag(values: *mut c_void, name: crate::parse::ffi::reml_string_t) -> bool;
    fn Flags_u002Eget_arg(
        values: *mut c_void,
        name: crate::parse::ffi::reml_string_t,
    ) -> *mut c_void;
}

#[repr(C)]
struct RemlMapEntry {
    key: usize,
    value: usize,
    next: *mut RemlMapEntry,
}

unsafe extern "C" {
    /// Key-ordered entry list of a map, built on first use.
    fn reml_map_entries(map: *mut c_void) -> *mut RemlMapEntry;
}

pub(super) fn boxed_string_value(text: &str) -> *mut c_void {
    unsafe {
        reml_box_string(crate::parse::ffi::reml_string_t {
            data: text.as_ptr(),
            length: text.len() as i64,
        })
    }
}

fn boxed_leaked_string_value(text: String) -> *mut c_void {
    let leaked: &'static str = Box::leak(text.into_boxed_str());
    boxed_string_value(leaked)
}

pub(super) fn build_client_config(timeout_ms: Option<i64>, max_redirects: i64) -> *mut c_void {
    build_client_config_with_headers(timeout_ms, max_redirects, unsafe { Map_u002Eempty_map() })
}

pub(super) fn build_client_config_with_headers(
    timeout_ms: Option<i64>,
    max_redirects: i64,
    default_headers: *mut c_void,
) -> *mut c_void {
    unsafe {
        let max_redirects = reml_box_i64(max_redirects);
        let timeout_ms = timeout_ms.map_or(std::ptr::null_mut(), |value| reml_box_i64(value));
        let mut fields = [timeout_ms, max_redirects, default_headers];
        let record = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        crate::dec_ref(default_headers);
        crate::dec_ref(max_redirects);
        if !timeout_ms.is_null() {
            crate::dec_ref(timeout_ms);
        }
        record
    }
}

pub(super) fn build_request_record(url: *mut c_void, body: &str) -> *mut c_void {
    build_request_record_with_method_and_headers(
        url,
        body,
        crate::net_http_abi::HttpMethodTag::Get,
        unsafe { Map_u002Eempty_map() },
    )
}

pub(super) fn build_request_record_with_headers(
    url: *mut c_void,
    body: &str,
    headers: *mut c_void,
) -> *mut c_void {
    build_request_record_with_method_and_headers(
        url,
        body,
        crate::net_http_abi::HttpMethodTag::Get,
        headers,
    )
}

pub(super) fn build_request_record_with_method_and_headers(
    url: *mut c_void,
    body: &str,
    method_tag: crate::net_http_abi::HttpMethodTag,
    headers: *mut c_void,
) -> *mut c_void {
    unsafe {
        let body = boxed_string_value(body);
        let method = reml_adt_new(method_tag as i32, std::ptr::null_mut());
        let mut fields = [method, url, headers, body];
        let record = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        crate::dec_ref(body);
        crate::dec_ref(headers);
        crate::dec_ref(method);
        record
    }
}

pub(super) fn build_string_map(entries: &[(&str, &str)]) -> *mut c_void {
    let mut map = unsafe { Map_u002Eempty_map() };
    for (key, value) in entries {
        let key = boxed_string_value(key);
        let value = boxed_string_value(value);
        map = unsafe { super::runtime_map_insert_owned_local(map, key, value) };
    }
    map
}

fn boxed_path_value(text: &str) -> *mut c_void {
    boxed_string_value(text)
}

pub(super) fn build_string_array(items: &[&str]) -> *mut c_void {
    let mut values = items
        .iter()
        .map(|value| boxed_string_value(value))
        .collect::<Vec<_>>();
    unsafe { reml_array_from(values.len() as i64, values.as_mut_ptr()) }
}

fn build_compiled_set_from_list(items: &[&str]) -> *mut c_void {
    unsafe {
        let ctor = reml_adt_new(2, std::ptr::null_mut());
        let method = super::reml_field_access(ctor, c"from_list".as_ptr());
        let values = build_string_array(items);
        let mut args = [values];
        super::reml_call(method, 1, args.as_mut_ptr())
    }
}

fn build_compiled_list_empty() -> *mut c_void {
    unsafe {
        let ctor = reml_adt_new(0, std::ptr::null_mut());
        let method = super::reml_field_access(ctor, c"empty".as_ptr());
        super::reml_call(method, 0, std::ptr::null_mut())
    }
}

pub(super) fn build_channel_metric_options_value() -> *mut c_void {
    unsafe {
        let mut fields = [
            reml_box_bool(1),
            reml_box_bool(1),
            reml_box_bool(1),
            reml_box_bool(1),
        ];
        let record = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        for field in fields {
            dec_ref(field);
        }
        record
    }
}

pub(super) fn decode_ok_payload(result: *mut c_void) -> *mut c_void {
    assert!(unsafe { reml_is_ctor_Ok(result) }, "result should be Ok");
    unsafe { reml_ctor_payload_Ok(result) }
}

fn decode_collect_outcome_value(result: *mut c_void) -> *mut c_void {
    let outcome = decode_ok_payload(result) as *const super::RemlRecord;
    assert!(!outcome.is_null(), "collect outcome should be non-null");
    assert_eq!(unsafe { (*outcome).field_count }, 2);
    unsafe { *(*outcome).values }
}

pub(super) fn decode_err_payload(result: *mut c_void) -> *mut c_void {
    assert!(unsafe { reml_is_ctor_Err(result) }, "result should be Err");
    unsafe { reml_ctor_payload_Err(result) }
}

pub(super) fn assert_async_error_kind(error: *mut c_void, expected: i32) {
    let error = error as *const super::RemlRecord;
    assert!(!error.is_null());
    assert_eq!(unsafe { (*error).field_count }, 5);
    let kind = unsafe { *(*error).values };
    assert!(unsafe { reml_is_ctor_tag(kind, expected) });
}

fn unbox_string_value(value: *mut c_void) -> String {
    let raw = unsafe { super::reml_unbox_string(value) };
    let bytes = unsafe { std::slice::from_raw_parts(raw.data, raw.length as usize) };
    std::str::from_utf8(bytes)
        .expect("string payload should be valid utf-8")
        .to_string()
}

fn map_lookup_value(map_ptr: *mut c_void, expected_key: &str) -> Option<*mut c_void> {
    if map_ptr.is_null() {
        return None;
    }
    let mut cursor = unsafe { reml_map_entries(map_ptr) };
    while !cursor.is_null() {
        let entry = unsafe { &*cursor };
        let key = unbox_string_value(entry.key as *mut c_void);
        if key == expected_key {
            return Some(entry.value as *mut c_void);
        }
        cursor = entry.next;
    }
    None
}

fn net_error_kind_name(tag: i64) -> &'static str {
    match tag {
        x if x == super::NetErrorKindTag::DnsFailure as i64 => "DnsFailure",
        x if x == super::NetErrorKindTag::ConnectionRefused as i64 => "ConnectionRefused",
        x if x == super::NetErrorKindTag::ConnectionReset as i64 => "ConnectionReset",
        x if x == super::NetErrorKindTag::Timeout as i64 => "Timeout",
        x if x == super::NetErrorKindTag::NetworkUnreachable as i64 => "NetworkUnreachable",
        x if x == super::NetErrorKindTag::InvalidAddress as i64 => "InvalidAddress",
        x if x == super::NetErrorKindTag::PermissionDenied as i64 => "PermissionDenied",
        x if x == super::NetErrorKindTag::ProtocolViolation as i64 => "ProtocolViolation",
        x if x == super::NetErrorKindTag::Unsupported as i64 => "Unsupported",
        _ => "Unknown",
    }
}

pub(super) fn normalize_audit_event(event: &crate::audit::AuditEvent) -> Value {
    serde_json::json!({
        "event.kind": event.event_kind(),
        "event.domain": event.envelope.metadata.get("event.domain"),
        "capability": event.envelope.capability,
        "net.url": event.envelope.metadata.get("net.url"),
        "net.method": event.envelope.metadata.get("net.method"),
        "net.status": event.envelope.metadata.get("net.status"),
        "net.request_bytes": event.envelope.metadata.get("net.request_bytes"),
        "net.response_bytes": event.envelope.metadata.get("net.response_bytes"),
        "net.elapsed_ms": event.envelope.metadata.get("net.elapsed_ms"),
        "net.peer": event.envelope.metadata.get("net.peer"),
    })
}

fn normalize_elapsed_ms_value(value: &mut Value) {
    const ELAPSED_SENTINEL: &str = "__non_negative_elapsed_ms__";
    match value {
        Value::Array(items) => {
            for item in items {
                normalize_elapsed_ms_value(item);
            }
        }
        Value::Object(map) => {
            if let Some(elapsed) = map.get_mut("net.elapsed_ms") {
                if !elapsed.is_null() {
                    let elapsed_value = elapsed.as_u64().unwrap_or_else(|| {
                        panic!("net.elapsed_ms must be non-negative integer: {elapsed:?}")
                    });
                    assert!(
                        elapsed_value <= i64::MAX as u64,
                        "net.elapsed_ms must fit runtime Int"
                    );
                    *elapsed = Value::String(ELAPSED_SENTINEL.into());
                }
            }
        }
        _ => {}
    }
}

pub(super) fn normalized_timing_oracle(mut value: Value) -> Value {
    normalize_elapsed_ms_value(&mut value);
    value
}

pub(super) fn read_json_lines(path: &PathBuf) -> Vec<Value> {
    fs::read_to_string(path)
        .unwrap_or_else(|err| panic!("failed to read {path:?}: {err}"))
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            serde_json::from_str::<Value>(line)
                .unwrap_or_else(|err| panic!("failed to parse json line in {path:?}: {err}"))
        })
        .collect()
}

pub(super) fn stable_error_message(message: Option<String>) -> Value {
    match message {
        Some(message)
            if message.contains("Connection refused") || message.contains("connection refused") =>
        {
            Value::String("connection refused".into())
        }
        Some(message) => Value::String(message),
        None => Value::Null,
    }
}

pub(super) fn unused_loopback_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral loopback port");
    let port = listener
        .local_addr()
        .expect("ephemeral local address")
        .port();
    drop(listener);
    port
}

pub(super) fn normalize_net_error(payload: *mut c_void) -> Value {
    let url_value = super::net_field_ptr(payload, 4);
    let url = if url_value.is_null() {
        Value::Null
    } else if let Some(url_id) = unsafe { crate::net_url_abi::url_id_from_boxed_value(url_value) } {
        crate::net_url_abi::load_url_handle(url_id)
            .map(|handle| Value::String(handle.into_raw()))
            .unwrap_or(Value::Null)
    } else {
        Value::Null
    };
    serde_json::json!({
        "diagnostic_key": unsafe { super::net_string_from_value(super::net_field_ptr(payload, 0)) },
        "kind": net_error_kind_name(unsafe { reml_unbox_i64(super::net_field_ptr(payload, 1)) }),
        "message": stable_error_message(unsafe { super::net_string_from_value(super::net_field_ptr(payload, 2)) }),
        "url": url,
    })
}

pub(super) fn normalize_warning_event(event: &crate::audit::AuditEvent) -> Value {
    serde_json::json!({
        "event.kind": event.event_kind(),
        "event.domain": event.envelope.metadata.get("event.domain"),
        "capability": event.envelope.capability,
        "severity": event.envelope.metadata.get("severity"),
        "helper": event.envelope.metadata.get("helper"),
        "module": event.envelope.metadata.get("module"),
        "source.event_kind": event.envelope.metadata.get("source.event_kind"),
        "missing.keys": event.envelope.metadata.get("missing.keys"),
        "net.url": event.envelope.metadata.get("net.url"),
    })
}

fn stringify_runtime_json(value: *mut c_void) -> String {
    let json = unsafe { super::runtime_json_from_value(value) }
        .expect("canonical JSON ABI should return a typed Json owner");
    crate::data::json::Json::stringify(Some(json))
}

#[path = "runtime_abi_tests/cli.rs"]
mod cli;
#[path = "runtime_abi_tests/collections.rs"]
mod collections;
#[path = "runtime_abi_tests/concurrency.rs"]
mod concurrency;
#[path = "runtime_abi_tests/diagnostics.rs"]
mod diagnostics;
#[path = "runtime_abi_tests/io.rs"]
mod io;
#[path = "runtime_abi_tests/json.rs"]
mod json;
#[path = "runtime_abi_tests/platform.rs"]
mod platform;
#[path = "runtime_abi_tests/text.rs"]
mod text;
