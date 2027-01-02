//! Pure URL parsing and construction, owned snapshots, and native owner registration and ABI integration.
use super::{
    dec_ref, net_box_i64, net_box_string, net_field_ptr, net_option_i64, net_string_from_value,
    ok_result, reml_adt_new, reml_foreign_owner_new, reml_foreign_owner_payload, reml_get_type_tag,
    reml_record_from, reml_result_err_payload, reml_unbox_i64, runtime_abi_string_from_abi,
    runtime_abi_string_from_abi_allow_empty, runtime_string_to_abi, RuntimeAbiString,
    REML_TAG_FOREIGN_OWNER, REML_TAG_INT,
};
use crate::net_address_abi::PORTABLE_NET_TEXT_LIMIT;
use once_cell::sync::Lazy;
use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
};
const URL_HANDLE_COUNTER_START: usize = 1;
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone)]
pub(super) struct RuntimeUrlHandle {
    raw: String,
    scheme: String,
    authority_user_info: Option<String>,
    authority_host: String,
    authority_port: Option<u16>,
    path: String,
    query: Option<String>,
    fragment: Option<String>,
}

impl RuntimeUrlHandle {
    pub(super) fn scheme(&self) -> &str {
        &self.scheme
    }
    pub(super) fn raw(&self) -> &str {
        &self.raw
    }
    #[cfg(all(test, not(feature = "metrics")))]
    pub(super) fn into_raw(self) -> String {
        self.raw
    }
    pub(super) fn append_query_pair(&mut self, pair: String) {
        self.query = Some(match self.query.take() {
            Some(existing) if !existing.is_empty() => format!("{existing}&{pair}"),
            _ => pair,
        });
        self.raw = self.canonical_raw();
    }

    pub(super) fn host(&self) -> &str {
        &self.authority_host
    }

    pub(super) fn path(&self) -> &str {
        &self.path
    }

    pub(super) fn query(&self) -> Option<&str> {
        self.query.as_deref()
    }

    pub(super) fn effective_port(&self) -> u16 {
        self.authority_port
            .expect("validated URL has an effective port")
    }

    pub(super) fn request_target(&self) -> String {
        match &self.query {
            Some(query) => format!("{}?{}", self.path, query),
            None => self.path.clone(),
        }
    }

    pub(super) fn canonical_raw(&self) -> String {
        let mut authority = String::new();
        if let Some(user_info) = &self.authority_user_info {
            authority.push_str(user_info);
            authority.push('@');
        }
        authority.push_str(&self.authority_host);
        if let Some(port) = self.authority_port {
            if Some(port) != reml_text_core::url_default_port(&self.scheme) {
                authority.push(':');
                authority.push_str(&port.to_string());
            }
        }

        let mut raw = format!("{}://{}{}", self.scheme, authority, self.path);
        if let Some(query) = &self.query {
            raw.push('?');
            raw.push_str(query);
        }
        if let Some(fragment) = &self.fragment {
            raw.push('#');
            raw.push_str(fragment);
        }
        raw
    }
}

static URL_HANDLE_COUNTER: AtomicUsize = AtomicUsize::new(URL_HANDLE_COUNTER_START);
static URL_HANDLES: Lazy<Mutex<HashMap<usize, RuntimeUrlHandle>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

#[derive(Clone, Copy)]
pub(super) enum UrlErrorKindTag {
    InvalidScheme = 0,
    InvalidHost = 1,
    InvalidPort = 2,
    InvalidPath = 3,
    InvalidQuery = 4,
    InvalidFragment = 5,
    MissingAuthority = 6,
    UnsupportedScheme = 7,
    InvalidEncoding = 8,
}

fn store_url_handle(handle: RuntimeUrlHandle) -> usize {
    let id = URL_HANDLE_COUNTER.fetch_add(1, Ordering::Relaxed);
    URL_HANDLES.lock().unwrap().insert(id, handle);
    id
}

extern "C" fn release_url_handle_owner(payload: *mut c_void) {
    if payload.is_null() {
        return;
    }
    let id = unsafe { *Box::from_raw(payload as *mut usize) };
    URL_HANDLES.lock().unwrap().remove(&id);
}

pub(super) fn make_url_handle_owner(handle: RuntimeUrlHandle) -> *mut c_void {
    let id = store_url_handle(handle);
    let payload = Box::into_raw(Box::new(id)) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_url_handle_owner as *mut c_void) }
}

pub(super) fn load_url_handle(id: usize) -> Option<RuntimeUrlHandle> {
    URL_HANDLES.lock().unwrap().get(&id).cloned()
}

pub(super) unsafe fn url_id_from_boxed_value(value: *mut c_void) -> Option<usize> {
    if value.is_null() {
        return None;
    }
    match unsafe { reml_get_type_tag(value) } {
        REML_TAG_FOREIGN_OWNER => {
            let payload = unsafe { reml_foreign_owner_payload(value) } as *const usize;
            if payload.is_null() {
                None
            } else {
                Some(unsafe { *payload })
            }
        }
        REML_TAG_INT => {
            let raw = unsafe { reml_unbox_i64(value) };
            usize::try_from(raw).ok()
        }
        _ => None,
    }
}

fn url_error_result(kind: UrlErrorKindTag, message: &str, diagnostic_key: &str) -> *mut c_void {
    unsafe {
        let kind = reml_adt_new(kind as i32, std::ptr::null_mut());
        let message = net_box_string(message);
        let diagnostic_key = net_box_string(diagnostic_key);
        let mut fields = [kind, message, diagnostic_key];
        let record = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        dec_ref(diagnostic_key);
        dec_ref(kind);
        dec_ref(message);
        reml_result_err_payload(record)
    }
}
fn validate_url_path_query_fragment(
    path: &str,
    query: Option<&str>,
    fragment: Option<&str>,
    validate_path: bool,
    validate_query: bool,
) -> Result<(), (UrlErrorKindTag, String, &'static str)> {
    if validate_path && !path.is_empty() && !path.starts_with('/') {
        return Err((
            UrlErrorKindTag::InvalidPath,
            "invalid path".into(),
            "net.url.invalid_path",
        ));
    }
    if validate_query && query.is_some_and(|value| value.contains(['#', '?'])) {
        return Err((
            UrlErrorKindTag::InvalidQuery,
            "invalid query".into(),
            "net.url.invalid_query",
        ));
    }
    if fragment.is_some_and(|value| value.contains('#')) {
        return Err((
            UrlErrorKindTag::InvalidFragment,
            "invalid fragment".into(),
            "net.url.invalid_fragment",
        ));
    }
    Ok(())
}

fn parse_url_text(text: &str) -> Result<RuntimeUrlHandle, UrlInputError> {
    parse_url_text_with_legacy_udp_bind(text, false)
}

pub(super) fn http_request_url(
    authority: &str,
    path: &str,
    query: Option<&str>,
) -> Result<RuntimeUrlHandle, &'static str> {
    const INVALID_HOST: &str = "invalid request Host header";
    if authority.contains(['@', '/', '\\', '?', '#']) {
        return Err(INVALID_HOST);
    }
    let (host, port) = split_url_host_port(authority).map_err(|_| INVALID_HOST)?;
    let mut url = RuntimeUrlHandle {
        raw: String::new(),
        scheme: "http".into(),
        authority_user_info: None,
        authority_host: reml_text_core::normalize_url_host(host).ok_or(INVALID_HOST)?,
        authority_port: decode_parsed_url_port("http", port, false).map_err(|_| INVALID_HOST)?,
        path: path.to_owned(),
        query: query.map(str::to_owned),
        fragment: None,
    };
    url.raw = url.canonical_raw();
    Ok(url)
}

fn parse_url_text_with_legacy_udp_bind(
    text: &str,
    allow_legacy_udp_zero: bool,
) -> Result<RuntimeUrlHandle, UrlInputError> {
    let (scheme, remainder) = parse_url_scheme(text)?;
    let (authority, path_and_more) = split_url_authority(remainder)?;
    let (user_info, authority) = decode_url_user_info(authority)?;
    let (host, port) = split_url_host_port(authority)?;
    let host = reml_text_core::normalize_url_host(host).ok_or_else(invalid_url_host)?;
    let port = decode_parsed_url_port(&scheme, port, allow_legacy_udp_zero)?;
    let (path, query, fragment) = parse_url_tail(path_and_more)?;
    Ok(RuntimeUrlHandle {
        raw: text.to_string(),
        scheme,
        authority_user_info: user_info,
        authority_host: host,
        authority_port: port,
        path,
        query,
        fragment,
    })
}

fn build_url_parts(
    scheme: &str,
    user_info: Option<String>,
    host: &str,
    port: Option<i64>,
    path: &str,
    query: Option<String>,
    fragment: Option<String>,
    allow_legacy_udp_zero: bool,
) -> Result<RuntimeUrlHandle, (UrlErrorKindTag, String, &'static str)> {
    let scheme = decode_built_url_scheme(scheme)?;
    validate_url_user_info(user_info.as_deref())?;
    let host = reml_text_core::normalize_url_build_host(host).ok_or_else(invalid_url_host)?;
    let authority_port = decode_built_url_port(&scheme, port, allow_legacy_udp_zero)?;
    let path = if path.is_empty() {
        "/".to_string()
    } else {
        path.to_string()
    };
    validate_url_path_query_fragment(&path, query.as_deref(), fragment.as_deref(), true, true)?;

    let mut handle = RuntimeUrlHandle {
        raw: String::new(),
        scheme,
        authority_user_info: user_info,
        authority_host: host,
        authority_port,
        path,
        query,
        fragment,
    };
    handle.raw = handle.canonical_raw();
    Ok(handle)
}

fn portable_normalize_relative_path(base: &str, reference: &str) -> String {
    let combined = if reference.starts_with('/') {
        reference.to_string()
    } else {
        let prefix = base.rsplit_once('/').map_or("/", |(prefix, _)| prefix);
        format!("{prefix}/{reference}")
    };
    let mut segments = Vec::new();
    for segment in combined.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            value => segments.push(value),
        }
    }
    format!("/{}", segments.join("/"))
}

#[export_name = "reml_std_net_url_resolve_v1"]
pub extern "C" fn reml_std_net_url_resolve_v1(
    base: *mut c_void,
    reference: RuntimeAbiString,
) -> *mut c_void {
    let base = match decode_url_base(base) {
        Ok(base) => base,
        Err(error) => return error,
    };
    let reference = match decode_url_reference(reference) {
        Ok(reference) => reference,
        Err(error) => return error,
    };
    if reference.contains("://") {
        return parsed_url_native_result(&reference);
    }
    let mut next = base.clone();
    let (path, query, fragment) = split_relative_url_tail(&reference);
    if reference.starts_with("//") {
        let absolute = format!("{}:{}", base.scheme, reference);
        return parsed_url_native_result(&absolute);
    }
    update_relative_url(&mut next, &base.path, path, query, fragment);
    let rendered = next.canonical_raw();
    if let Err(error) = check_resolved_url_length(&rendered) {
        return error;
    }
    ok_result(make_url_handle_owner(next))
}

#[no_mangle]
pub extern "C" fn Url_u002Eparse(text: RuntimeAbiString) -> *mut c_void {
    url_parse(text, true)
}

#[no_mangle]
pub extern "C" fn reml_std_net_url_parse_v2(text: RuntimeAbiString) -> *mut c_void {
    url_parse(text, false)
}

fn url_parse(text: RuntimeAbiString, allow_legacy_udp_zero: bool) -> *mut c_void {
    let Some(text) = runtime_abi_string_from_abi(text) else {
        return url_error_result(
            UrlErrorKindTag::InvalidEncoding,
            "url text is missing",
            "net.url.invalid_encoding",
        );
    };
    match parse_url_text_with_legacy_udp_bind(&text, allow_legacy_udp_zero) {
        Ok(handle) => ok_result(make_url_handle_owner(handle)),
        Err((kind, message, diagnostic_key)) => url_error_result(kind, &message, diagnostic_key),
    }
}

#[no_mangle]
pub extern "C" fn Url_u002Ebuild(parts: *mut c_void) -> *mut c_void {
    url_build(parts, true)
}

#[no_mangle]
pub extern "C" fn reml_std_net_url_build_v2(parts: *mut c_void) -> *mut c_void {
    url_build(parts, false)
}

fn url_build(parts: *mut c_void, allow_legacy_udp_zero: bool) -> *mut c_void {
    if parts.is_null() {
        return url_error_result(
            UrlErrorKindTag::InvalidEncoding,
            "url parts are missing",
            "net.url.invalid_encoding",
        );
    }

    let scheme = unsafe { net_string_from_value(net_field_ptr(parts, 0)) }.unwrap_or_default();
    let user_info = unsafe { net_string_from_value(net_field_ptr(parts, 1)) };
    let host = unsafe { net_string_from_value(net_field_ptr(parts, 2)) }.unwrap_or_default();
    let port = unsafe { net_option_i64(net_field_ptr(parts, 3)) };
    let path = unsafe { net_string_from_value(net_field_ptr(parts, 4)) }.unwrap_or_default();
    let query = unsafe { net_string_from_value(net_field_ptr(parts, 5)) };
    let fragment = unsafe { net_string_from_value(net_field_ptr(parts, 6)) };

    match build_url_parts(
        &scheme,
        user_info,
        &host,
        port,
        &path,
        query,
        fragment,
        allow_legacy_udp_zero,
    ) {
        Ok(handle) => ok_result(make_url_handle_owner(handle)),
        Err((kind, message, diagnostic_key)) => url_error_result(kind, &message, diagnostic_key),
    }
}

#[no_mangle]
pub extern "C" fn Url_u002Eto_text(url: *mut c_void) -> RuntimeAbiString {
    let Some(url_id) = (unsafe { url_id_from_boxed_value(url) }) else {
        return RuntimeAbiString {
            data: std::ptr::null(),
            length: 0,
        };
    };
    let Some(handle) = load_url_handle(url_id) else {
        return RuntimeAbiString {
            data: std::ptr::null(),
            length: 0,
        };
    };
    let rendered = handle.canonical_raw();
    let abi = unsafe { runtime_string_to_abi(&rendered) };
    RuntimeAbiString {
        data: abi.data.cast(),
        length: abi.length,
    }
}

/// Projects a public field from the foreign-owned URL into an independent owner.
///
/// Borrows `url` and returns an ordinary owned Reml value. Indices follow the public
/// `Url` contract (scheme, authority, path, query, fragment). The authority layout
/// follows Unicode field order for Reml structural records (host, port, user_info).
#[no_mangle]
pub extern "C" fn reml_std_net_url_field_v1(url: *mut c_void, index: i64) -> *mut c_void {
    let Some(url_id) = (unsafe { url_id_from_boxed_value(url) }) else {
        return std::ptr::null_mut();
    };
    let Some(handle) = load_url_handle(url_id) else {
        return std::ptr::null_mut();
    };
    unsafe {
        match index {
            0 => net_box_string(&handle.scheme),
            1 => boxed_url_authority(&handle),
            2 => net_box_string(&handle.path),
            3 => handle
                .query
                .as_deref()
                .map(|value| net_box_string(value))
                .unwrap_or(std::ptr::null_mut()),
            4 => handle
                .fragment
                .as_deref()
                .map(|value| net_box_string(value))
                .unwrap_or(std::ptr::null_mut()),
            6 => handle
                .authority_port
                .map(|value| net_box_i64(i64::from(value)))
                .unwrap_or(std::ptr::null_mut()),
            7 => handle
                .authority_user_info
                .as_deref()
                .map(|value| net_box_string(value))
                .unwrap_or(std::ptr::null_mut()),
            _ => std::ptr::null_mut(),
        }
    }
}

/// Projects a required URL text field through the owned Reml string ABI.
///
/// Accepts public URL indices 0 for scheme and 2 for path, plus 5 for the host without
/// building an intermediate authority record. Release the returned buffer through the owned string ABI.
#[no_mangle]
pub extern "C" fn reml_std_net_url_string_field_v1(
    url: *mut c_void,
    index: i64,
) -> RuntimeAbiString {
    let Some(url_id) = (unsafe { url_id_from_boxed_value(url) }) else {
        return RuntimeAbiString {
            data: std::ptr::null(),
            length: 0,
        };
    };
    let Some(handle) = load_url_handle(url_id) else {
        return RuntimeAbiString {
            data: std::ptr::null(),
            length: 0,
        };
    };
    let value = match index {
        0 => &handle.scheme,
        2 => &handle.path,
        5 => &handle.authority_host,
        _ => {
            return RuntimeAbiString {
                data: std::ptr::null(),
                length: 0,
            };
        }
    };
    let abi = unsafe { runtime_string_to_abi(value) };
    RuntimeAbiString {
        data: abi.data.cast(),
        length: abi.length,
    }
}

type UrlInputError = (UrlErrorKindTag, String, &'static str);
fn parse_url_scheme(text: &str) -> Result<(String, &str), UrlInputError> {
    let Some((scheme_raw, remainder)) = text.split_once("://") else {
        return Err((
            UrlErrorKindTag::InvalidScheme,
            "invalid url scheme".into(),
            "net.url.invalid_scheme",
        ));
    };
    let scheme = scheme_raw.trim().to_ascii_lowercase();
    if !matches!(
        scheme.as_str(),
        "http" | "https" | "ws" | "wss" | "tcp" | "udp"
    ) {
        return Err((
            UrlErrorKindTag::UnsupportedScheme,
            format!("unsupported url scheme: {scheme}"),
            "net.url.unsupported_scheme",
        ));
    }
    Ok((scheme, remainder))
}
fn split_url_authority(remainder: &str) -> Result<(&str, &str), UrlInputError> {
    if remainder.is_empty() {
        return Err((
            UrlErrorKindTag::MissingAuthority,
            "missing url authority".into(),
            "net.url.missing_authority",
        ));
    }
    let (authority, path_and_more) = match remainder.find(|ch| ['/', '?', '#'].contains(&ch)) {
        Some(index) => (&remainder[..index], &remainder[index..]),
        None => (remainder, "/"),
    };
    if authority.is_empty() {
        return Err((
            UrlErrorKindTag::MissingAuthority,
            "missing url authority".into(),
            "net.url.missing_authority",
        ));
    }
    Ok((authority, path_and_more))
}
fn decode_url_user_info(authority: &str) -> Result<(Option<String>, &str), UrlInputError> {
    let (user_info, authority) = authority
        .rsplit_once('@')
        .map(|(user_info, tail)| (Some(user_info.to_string()), tail))
        .unwrap_or((None, authority));
    if user_info.as_ref().is_some_and(|value| value.contains('@')) {
        return Err((
            UrlErrorKindTag::InvalidHost,
            "invalid host".into(),
            "net.url.invalid_host",
        ));
    }
    Ok((user_info, authority))
}
fn split_url_host_port(authority: &str) -> Result<(&str, Option<&str>), UrlInputError> {
    if authority.starts_with('[') {
        let Some(end) = authority.find(']') else {
            return Err((
                UrlErrorKindTag::InvalidHost,
                "invalid ipv6 host".into(),
                "net.url.invalid_host",
            ));
        };
        let host = &authority[..=end];
        let tail = authority.get(end + 1..).unwrap_or("");
        if !tail.is_empty() && !tail.starts_with(':') {
            return Err((
                UrlErrorKindTag::InvalidHost,
                "invalid ipv6 host".into(),
                "net.url.invalid_host",
            ));
        }
        Ok((host, tail.strip_prefix(':')))
    } else if let Some((host, port)) = authority.rsplit_once(':') {
        Ok((host, Some(port)))
    } else {
        Ok((authority, None))
    }
}
fn invalid_url_host() -> UrlInputError {
    (
        UrlErrorKindTag::InvalidHost,
        "invalid host".into(),
        "net.url.invalid_host",
    )
}
fn invalid_url_port() -> UrlInputError {
    (
        UrlErrorKindTag::InvalidPort,
        "invalid port".into(),
        "net.url.invalid_port",
    )
}
fn decode_parsed_url_port(
    scheme: &str,
    port: Option<&str>,
    allow_legacy_udp_zero: bool,
) -> Result<Option<u16>, UrlInputError> {
    let port = port
        .map(|value| {
            if !value.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(invalid_url_port());
            }
            value.parse::<u16>().map_err(|_| invalid_url_port())
        })
        .transpose()?;
    resolve_url_port(scheme, port, allow_legacy_udp_zero)
}

fn resolve_url_port(
    scheme: &str,
    port: Option<u16>,
    allow_legacy_udp_zero: bool,
) -> Result<Option<u16>, UrlInputError> {
    if port == Some(0) && !(allow_legacy_udp_zero && scheme == "udp") {
        return Err(invalid_url_port());
    }
    port.or_else(|| reml_text_core::url_default_port(scheme))
        .map(Some)
        .ok_or_else(|| {
            (
                UrlErrorKindTag::MissingAuthority,
                format!("{scheme} url requires explicit port"),
                "net.url.missing_authority",
            )
        })
}
fn parse_url_tail(
    path_and_more: &str,
) -> Result<(String, Option<String>, Option<String>), UrlInputError> {
    let (path_without_fragment, fragment) = match path_and_more.split_once('#') {
        Some((path, fragment)) => (path, Some(fragment.to_string())),
        None => (path_and_more, None),
    };
    let (path_only, query) = match path_without_fragment.split_once('?') {
        Some((path, query)) => (path, Some(query.to_string())),
        None => (path_without_fragment, None),
    };
    validate_url_path_query_fragment(
        path_only,
        query.as_deref(),
        fragment.as_deref(),
        true,
        false,
    )?;
    let mut path = path_only.to_string();
    if path.is_empty() {
        path.push('/');
    }
    Ok((path, query, fragment))
}
fn decode_built_url_scheme(scheme: &str) -> Result<String, UrlInputError> {
    let scheme = scheme.trim().to_ascii_lowercase();
    if scheme.is_empty() {
        return Err((
            UrlErrorKindTag::InvalidScheme,
            "invalid url scheme".into(),
            "net.url.invalid_scheme",
        ));
    }
    if !matches!(
        scheme.as_str(),
        "http" | "https" | "ws" | "wss" | "tcp" | "udp"
    ) {
        return Err((
            UrlErrorKindTag::UnsupportedScheme,
            format!("unsupported url scheme: {scheme}"),
            "net.url.unsupported_scheme",
        ));
    }
    Ok(scheme)
}
fn validate_url_user_info(user_info: Option<&str>) -> Result<(), UrlInputError> {
    if user_info.is_some_and(|value| value.contains('@')) {
        return Err((
            UrlErrorKindTag::InvalidHost,
            "invalid host".into(),
            "net.url.invalid_host",
        ));
    }
    Ok(())
}
fn decode_built_url_port(
    scheme: &str,
    port: Option<i64>,
    allow_legacy_udp_zero: bool,
) -> Result<Option<u16>, UrlInputError> {
    let port = port
        .map(u16::try_from)
        .transpose()
        .map_err(|_| invalid_url_port())?;
    resolve_url_port(scheme, port, allow_legacy_udp_zero)
}
fn decode_url_base(base: *mut c_void) -> Result<RuntimeUrlHandle, *mut c_void> {
    let Some(base_id) = (unsafe { url_id_from_boxed_value(base) }) else {
        return Err(url_error_result(
            UrlErrorKindTag::InvalidEncoding,
            "base URL is invalid",
            "net.url.invalid_base",
        ));
    };
    let Some(base) = load_url_handle(base_id) else {
        return Err(url_error_result(
            UrlErrorKindTag::InvalidEncoding,
            "base URL is stale",
            "net.url.invalid_base",
        ));
    };
    Ok(base)
}
fn decode_url_reference(reference: RuntimeAbiString) -> Result<String, *mut c_void> {
    let Some(reference) = runtime_abi_string_from_abi_allow_empty(reference) else {
        return Err(url_error_result(
            UrlErrorKindTag::InvalidEncoding,
            "URL reference is missing",
            "net.url.invalid_reference",
        ));
    };
    if reference.len() > PORTABLE_NET_TEXT_LIMIT {
        return Err(url_error_result(
            UrlErrorKindTag::InvalidPath,
            "URL reference exceeds 64 KiB",
            "net.url.limit_exceeded",
        ));
    }
    Ok(reference)
}
fn split_relative_url_tail(reference: &str) -> (&str, Option<String>, Option<String>) {
    let (without_fragment, fragment) = reference
        .split_once('#')
        .map_or((reference, None), |(left, right)| {
            (left, Some(right.to_string()))
        });
    let (path, query) = without_fragment
        .split_once('?')
        .map_or((without_fragment, None), |(left, right)| {
            (left, Some(right.to_string()))
        });
    (path, query, fragment)
}
fn update_relative_url(
    next: &mut RuntimeUrlHandle,
    base_path: &str,
    path: &str,
    query: Option<String>,
    fragment: Option<String>,
) {
    if !path.is_empty() {
        next.path = portable_normalize_relative_path(base_path, path);
        next.query = query;
    } else if query.is_some() {
        next.query = query;
    }
    next.fragment = fragment;
}
fn check_resolved_url_length(rendered: &str) -> Result<(), *mut c_void> {
    if rendered.len() > PORTABLE_NET_TEXT_LIMIT {
        return Err(url_error_result(
            UrlErrorKindTag::InvalidPath,
            "resolved URL exceeds 64 KiB",
            "net.url.limit_exceeded",
        ));
    }
    Ok(())
}
fn parsed_url_native_result(text: &str) -> *mut c_void {
    match parse_url_text(text) {
        Ok(handle) => ok_result(make_url_handle_owner(handle)),
        Err((kind, message, key)) => url_error_result(kind, &message, key),
    }
}
unsafe fn boxed_url_authority(handle: &RuntimeUrlHandle) -> *mut c_void {
    unsafe {
        let host = net_box_string(&handle.authority_host);
        let port = handle
            .authority_port
            .map(|value| net_box_i64(i64::from(value)))
            .unwrap_or(std::ptr::null_mut());
        let user_info = handle
            .authority_user_info
            .as_deref()
            .map(|value| net_box_string(value))
            .unwrap_or(std::ptr::null_mut());
        let mut fields = [host, port, user_info];
        let authority = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        for field in fields.into_iter().filter(|field| !field.is_null()) {
            dec_ref(field);
        }
        authority
    }
}

#[cfg(all(test, not(feature = "metrics")))]
pub(super) fn url_registry_len() -> usize {
    URL_HANDLES.lock().unwrap().len()
}
#[cfg(all(test, not(feature = "metrics")))]
pub(super) fn url_registry_contains(id: usize) -> bool {
    URL_HANDLES.lock().unwrap().contains_key(&id)
}

#[cfg(all(test, not(feature = "metrics")))]
pub(super) mod url_runtime_tests {
    use super::*;
    use crate::runtime_abi_tests::{decode_err_payload, decode_ok_payload};
    use crate::{reml_is_ctor_tag, reml_record_from};
    use serde_json::Value;
    use std::{fs, path::PathBuf};
    unsafe extern "C" {
        fn reml_is_ctor_Ok(value: *mut c_void) -> bool;
        fn reml_is_ctor_Err(value: *mut c_void) -> bool;
        fn reml_ctor_payload_Ok(value: *mut c_void) -> *mut c_void;
    }
    fn url_error_kind_name(tag: i64) -> &'static str {
        match tag {
            x if x == super::UrlErrorKindTag::InvalidScheme as i64 => "InvalidScheme",
            x if x == super::UrlErrorKindTag::InvalidHost as i64 => "InvalidHost",
            x if x == super::UrlErrorKindTag::InvalidPort as i64 => "InvalidPort",
            x if x == super::UrlErrorKindTag::InvalidPath as i64 => "InvalidPath",
            x if x == super::UrlErrorKindTag::InvalidQuery as i64 => "InvalidQuery",
            x if x == super::UrlErrorKindTag::InvalidFragment as i64 => "InvalidFragment",
            x if x == super::UrlErrorKindTag::MissingAuthority as i64 => "MissingAuthority",
            x if x == super::UrlErrorKindTag::UnsupportedScheme as i64 => "UnsupportedScheme",
            x if x == super::UrlErrorKindTag::InvalidEncoding as i64 => "InvalidEncoding",
            _ => "Unknown",
        }
    }
    fn url_error_kind_value_tag(value: *mut c_void) -> i64 {
        (0..=8)
            .find(|tag| unsafe { reml_is_ctor_tag(value, *tag as i32) })
            .unwrap_or(-1)
    }
    pub(crate) fn normalize_url_error(payload: *mut c_void) -> Value {
        serde_json::json!({
            "diagnostic_key": unsafe { super::net_string_from_value(super::net_field_ptr(payload, 2)) },
            "kind": url_error_kind_name(url_error_kind_value_tag(super::net_field_ptr(payload, 0))),
            "message": unsafe { super::net_string_from_value(super::net_field_ptr(payload, 1)) },
        })
    }
    fn normalize_url_handle(handle: &super::RuntimeUrlHandle) -> Value {
        serde_json::json!({
            "scheme": handle.scheme.clone(),
            "authority": {
                "user_info": handle.authority_user_info.clone(),
                "host": handle.authority_host.clone(),
                "port": handle.authority_port.map(i64::from),
            },
            "path": handle.path.clone(),
            "query": handle.query.clone(),
            "fragment": handle.fragment.clone(),
        })
    }
    fn normalize_url_build_result(payload: *mut c_void) -> Value {
        let url_id = unsafe { super::url_id_from_boxed_value(payload) }
            .expect("url owner payload should contain registry id");
        let handle = super::load_url_handle(url_id).expect("stored url build handle");
        normalize_url_handle(&handle)
    }
    pub(crate) fn url_text_from_abi(value: RuntimeAbiString) -> String {
        if value.data.is_null() || value.length <= 0 {
            return String::new();
        }
        let bytes =
            unsafe { std::slice::from_raw_parts(value.data.cast::<u8>(), value.length as usize) };
        String::from_utf8_lossy(bytes).into_owned()
    }
    fn normalize_url_text_result(payload: RuntimeAbiString) -> Value {
        serde_json::json!({
            "text": url_text_from_abi(payload),
        })
    }
    #[test]
    fn net_bridge_url_parse_accepts_loopback_http_and_udp_forms() {
        let http = super::Url_u002Eparse(RuntimeAbiString {
            data: "http://127.0.0.1:18080/health".as_ptr() as *const i8,
            length: "http://127.0.0.1:18080/health".len() as i64,
        });
        assert!(unsafe { reml_is_ctor_Ok(http) });
        let http_id = unsafe { super::url_id_from_boxed_value(reml_ctor_payload_Ok(http)) }
            .expect("stored http owner");
        let http_url = super::load_url_handle(http_id as usize).expect("stored http handle");
        assert_eq!(http_url.scheme, "http");
        assert_eq!(http_url.authority_host, "127.0.0.1");
        assert_eq!(http_url.authority_port, Some(18080));
        assert_eq!(http_url.authority_user_info, None);
        assert_eq!(http_url.path, "/health");
        assert_eq!(http_url.query, None);
        assert_eq!(http_url.fragment, None);

        let udp = super::Url_u002Eparse(RuntimeAbiString {
            data: "udp://0.0.0.0:0/".as_ptr() as *const i8,
            length: "udp://0.0.0.0:0/".len() as i64,
        });
        assert!(unsafe { reml_is_ctor_Ok(udp) });
        let udp_id = unsafe { super::url_id_from_boxed_value(reml_ctor_payload_Ok(udp)) }
            .expect("stored udp owner");
        let udp_url = super::load_url_handle(udp_id as usize).expect("stored udp handle");
        assert_eq!(udp_url.scheme, "udp");
        assert_eq!(udp_url.authority_host, "0.0.0.0");
        assert_eq!(udp_url.authority_port, Some(0));
        assert_eq!(udp_url.authority_user_info, None);
        assert_eq!(udp_url.path, "/");
        assert_eq!(udp_url.query, None);
        assert_eq!(udp_url.fragment, None);

        let https = super::Url_u002Eparse(RuntimeAbiString {
            data: "https://example.com/health".as_ptr() as *const i8,
            length: "https://example.com/health".len() as i64,
        });
        let https_id = unsafe { super::url_id_from_boxed_value(decode_ok_payload(https)) }
            .expect("stored https owner");
        let https_url = super::load_url_handle(https_id as usize).expect("stored https handle");
        assert_eq!(https_url.scheme, "https");
        assert_eq!(https_url.authority_port, Some(443));
    }
    #[test]
    fn net_bridge_url_parse_current_subset_boundary() {
        let uppercase = super::Url_u002Eparse(RuntimeAbiString {
            data: " HTTP://127.0.0.1/health".trim().as_ptr() as *const i8,
            length: " HTTP://127.0.0.1/health".trim().len() as i64,
        });
        let uppercase_id = unsafe { super::url_id_from_boxed_value(decode_ok_payload(uppercase)) }
            .expect("stored uppercase owner");
        let uppercase_url =
            super::load_url_handle(uppercase_id as usize).expect("stored uppercase http handle");
        assert_eq!(uppercase_url.scheme, "http");
        assert_eq!(uppercase_url.authority_port, Some(80));
        assert_eq!(uppercase_url.path, "/health");

        let default_path = super::Url_u002Eparse(RuntimeAbiString {
            data: "http://127.0.0.1".as_ptr() as *const i8,
            length: "http://127.0.0.1".len() as i64,
        });
        let default_path_id =
            unsafe { super::url_id_from_boxed_value(decode_ok_payload(default_path)) }
                .expect("stored default path owner");
        let default_path_url =
            super::load_url_handle(default_path_id as usize).expect("stored default path handle");
        assert_eq!(default_path_url.authority_port, Some(80));
        assert_eq!(default_path_url.path, "/");
        assert_eq!(default_path_url.query, None);
        assert_eq!(default_path_url.fragment, None);

        let missing_udp_port = super::Url_u002Eparse(RuntimeAbiString {
            data: "udp://127.0.0.1/".as_ptr() as *const i8,
            length: "udp://127.0.0.1/".len() as i64,
        });
        let missing_udp_port = normalize_url_error(decode_err_payload(missing_udp_port));
        assert_eq!(
            missing_udp_port.get("kind"),
            Some(&Value::String("MissingAuthority".into()))
        );

        let missing_http_authority = super::Url_u002Eparse(RuntimeAbiString {
            data: "http:///health".as_ptr() as *const i8,
            length: "http:///health".len() as i64,
        });
        let missing_http_authority =
            normalize_url_error(decode_err_payload(missing_http_authority));
        assert_eq!(
            missing_http_authority.get("kind"),
            Some(&Value::String("MissingAuthority".into()))
        );

        let invalid_http_port = super::Url_u002Eparse(RuntimeAbiString {
            data: "http://127.0.0.1:0/".as_ptr() as *const i8,
            length: "http://127.0.0.1:0/".len() as i64,
        });
        let invalid_http_port = normalize_url_error(decode_err_payload(invalid_http_port));
        assert_eq!(
            invalid_http_port.get("kind"),
            Some(&Value::String("InvalidPort".into()))
        );

        let query_fragment = super::Url_u002Eparse(RuntimeAbiString {
            data: "http://127.0.0.1/health?x=1#frag".as_ptr() as *const i8,
            length: "http://127.0.0.1/health?x=1#frag".len() as i64,
        });
        let query_fragment_id =
            unsafe { super::url_id_from_boxed_value(decode_ok_payload(query_fragment)) }
                .expect("stored query fragment owner");
        let query_fragment_url = super::load_url_handle(query_fragment_id as usize)
            .expect("stored query fragment handle");
        assert_eq!(query_fragment_url.path, "/health");
        assert_eq!(query_fragment_url.query.as_deref(), Some("x=1"));
        assert_eq!(query_fragment_url.fragment.as_deref(), Some("frag"));

        let empty_fragment = super::Url_u002Eparse(RuntimeAbiString {
            data: "http://127.0.0.1/health?x=1#".as_ptr() as *const i8,
            length: "http://127.0.0.1/health?x=1#".len() as i64,
        });
        let empty_fragment_id =
            unsafe { super::url_id_from_boxed_value(decode_ok_payload(empty_fragment)) }
                .expect("stored empty fragment owner");
        let empty_fragment_url = super::load_url_handle(empty_fragment_id as usize)
            .expect("stored empty fragment handle");
        assert_eq!(empty_fragment_url.path, "/health");
        assert_eq!(empty_fragment_url.query.as_deref(), Some("x=1"));
        assert_eq!(empty_fragment_url.fragment.as_deref(), Some(""));

        let empty_query = super::Url_u002Eparse(RuntimeAbiString {
            data: "http://127.0.0.1/health?#frag".as_ptr() as *const i8,
            length: "http://127.0.0.1/health?#frag".len() as i64,
        });
        let empty_query_id =
            unsafe { super::url_id_from_boxed_value(decode_ok_payload(empty_query)) }
                .expect("stored empty query owner");
        let empty_query_url =
            super::load_url_handle(empty_query_id as usize).expect("stored empty query handle");
        assert_eq!(empty_query_url.path, "/health");
        assert_eq!(empty_query_url.query.as_deref(), Some(""));
        assert_eq!(empty_query_url.fragment.as_deref(), Some("frag"));

        let user_info = super::Url_u002Eparse(RuntimeAbiString {
            data: "http://user@127.0.0.1:8080/".as_ptr() as *const i8,
            length: "http://user@127.0.0.1:8080/".len() as i64,
        });
        let user_info_id = unsafe { super::url_id_from_boxed_value(decode_ok_payload(user_info)) }
            .expect("stored user info owner");
        let user_info_url =
            super::load_url_handle(user_info_id as usize).expect("stored user info handle");
        assert_eq!(user_info_url.authority_user_info.as_deref(), Some("user"));
        assert_eq!(user_info_url.authority_host, "127.0.0.1");
        assert_eq!(user_info_url.authority_port, Some(8080));

        let empty_user_info = super::Url_u002Eparse(RuntimeAbiString {
            data: "http://@127.0.0.1/".as_ptr() as *const i8,
            length: "http://@127.0.0.1/".len() as i64,
        });
        let empty_user_info_id =
            unsafe { super::url_id_from_boxed_value(decode_ok_payload(empty_user_info)) }
                .expect("stored empty user info owner");
        let empty_user_info_url = super::load_url_handle(empty_user_info_id as usize)
            .expect("stored empty user info handle");
        assert_eq!(empty_user_info_url.authority_user_info.as_deref(), Some(""));
        assert_eq!(empty_user_info_url.authority_host, "127.0.0.1");
        assert_eq!(empty_user_info_url.authority_port, Some(80));
    }
    #[test]
    fn net_bridge_url_parse_success_matches_current_oracle() {
        let parsed = super::Url_u002Eparse(RuntimeAbiString {
            data: "http://127.0.0.1/health?x=1#frag".as_ptr() as *const i8,
            length: "http://127.0.0.1/health?x=1#frag".len() as i64,
        });
        let parsed_id = unsafe { super::url_id_from_boxed_value(decode_ok_payload(parsed)) }
            .expect("parsed url owner");
        let parsed_url =
            super::load_url_handle(parsed_id as usize).expect("stored success oracle handle");
        let normalized = normalize_url_handle(&parsed_url);
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/expected/runtime_smoke/net/current/url-parse-success.result.json");
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(normalized, expected, "url parse success oracle drifted");
    }
    #[test]
    fn url_owner_last_drop_removes_registry_entry_and_text_is_independent() {
        let before = super::URL_HANDLES.lock().unwrap().len();
        let parsed = super::Url_u002Eparse(RuntimeAbiString {
            data: "http://127.0.0.1/lifecycle".as_ptr() as *const i8,
            length: "http://127.0.0.1/lifecycle".len() as i64,
        });
        let owner = decode_ok_payload(parsed);
        assert_eq!(
            unsafe { crate::reml_get_type_tag(owner) },
            super::REML_TAG_FOREIGN_OWNER
        );
        let id = unsafe { super::url_id_from_boxed_value(owner) }.expect("url registry id");
        assert!(super::URL_HANDLES.lock().unwrap().contains_key(&id));

        let text = super::Url_u002Eto_text(owner);
        unsafe { crate::dec_ref(parsed) };
        assert!(!super::URL_HANDLES.lock().unwrap().contains_key(&id));
        assert_eq!(super::URL_HANDLES.lock().unwrap().len(), before);
        assert_eq!(url_text_from_abi(text), "http://127.0.0.1/lifecycle");
    }
    #[test]
    fn url_public_fields_are_owned_projections_from_foreign_owner() {
        let before = super::URL_HANDLES.lock().unwrap().len();
        let parsed = super::Url_u002Eparse(RuntimeAbiString {
            data: "http://user@127.0.0.1:8080/health?x=1#frag".as_ptr() as *const i8,
            length: "http://user@127.0.0.1:8080/health?x=1#frag".len() as i64,
        });
        let owner = decode_ok_payload(parsed);
        let id = unsafe { super::url_id_from_boxed_value(owner) }.expect("url registry id");

        let scheme = super::reml_std_net_url_field_v1(owner, 0);
        let authority = super::reml_std_net_url_field_v1(owner, 1);
        let path = super::reml_std_net_url_field_v1(owner, 2);
        let query = super::reml_std_net_url_field_v1(owner, 3);
        let fragment = super::reml_std_net_url_field_v1(owner, 4);
        assert!(super::reml_std_net_url_field_v1(owner, 5).is_null());

        unsafe { crate::dec_ref(parsed) };
        assert!(!super::URL_HANDLES.lock().unwrap().contains_key(&id));
        assert_eq!(super::URL_HANDLES.lock().unwrap().len(), before);
        assert_eq!(
            unsafe { super::net_string_from_value(scheme) }.as_deref(),
            Some("http")
        );
        assert_eq!(
            unsafe { super::net_string_from_value(path) }.as_deref(),
            Some("/health")
        );
        assert_eq!(
            unsafe { super::net_string_from_value(query) }.as_deref(),
            Some("x=1")
        );
        assert_eq!(
            unsafe { super::net_string_from_value(fragment) }.as_deref(),
            Some("frag")
        );
        assert_eq!(
            unsafe { super::net_string_from_value(super::net_field_ptr(authority, 0)) }.as_deref(),
            Some("127.0.0.1")
        );
        assert_eq!(
            unsafe { crate::reml_unbox_i64(super::net_field_ptr(authority, 1)) },
            8080
        );
        assert_eq!(
            unsafe { super::net_string_from_value(super::net_field_ptr(authority, 2)) }.as_deref(),
            Some("user")
        );

        unsafe {
            crate::dec_ref(scheme);
            crate::dec_ref(authority);
            crate::dec_ref(path);
            crate::dec_ref(query);
            crate::dec_ref(fragment);
        }
        assert!(super::reml_std_net_url_field_v1(std::ptr::null_mut(), 0).is_null());
    }
    #[test]
    fn url_build_owner_last_drop_removes_registry_entry() {
        let before = super::URL_HANDLES.lock().unwrap().len();
        let (parts, fields) = unsafe {
            let mut fields = [
                super::net_box_string("http"),
                std::ptr::null_mut(),
                super::net_box_string("127.0.0.1"),
                std::ptr::null_mut(),
                super::net_box_string("/built"),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ];
            let parts = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
            (parts, fields)
        };
        let built = super::Url_u002Ebuild(parts);
        unsafe {
            for field in fields.into_iter().filter(|field| !field.is_null()) {
                crate::dec_ref(field);
            }
            crate::dec_ref(parts);
        }
        let owner = decode_ok_payload(built);
        let id = unsafe { super::url_id_from_boxed_value(owner) }.expect("url registry id");
        assert!(super::URL_HANDLES.lock().unwrap().contains_key(&id));

        unsafe { crate::dec_ref(built) };
        assert!(!super::URL_HANDLES.lock().unwrap().contains_key(&id));
        assert_eq!(super::URL_HANDLES.lock().unwrap().len(), before);
    }
    #[test]
    fn url_invalid_result_is_owned_and_drop_safe() {
        let invalid = super::Url_u002Eparse(RuntimeAbiString {
            data: "not-a-url".as_ptr() as *const i8,
            length: "not-a-url".len() as i64,
        });
        assert!(unsafe { reml_is_ctor_Err(invalid) });
        let payload = decode_err_payload(invalid);
        let kind = super::net_field_ptr(payload, 0);
        let message = super::net_field_ptr(payload, 1);
        let diagnostic_key = super::net_field_ptr(payload, 2);
        unsafe {
            crate::inc_ref(diagnostic_key);
            crate::inc_ref(kind);
            crate::inc_ref(message);
            crate::dec_ref(invalid);
        }
        assert!(unsafe { reml_is_ctor_tag(kind, 0) });
        assert_eq!(
            unsafe { super::net_string_from_value(diagnostic_key) }.as_deref(),
            Some("net.url.invalid_scheme")
        );
        assert!(unsafe { super::net_string_from_value(message) }
            .is_some_and(|message| !message.is_empty()));
        unsafe {
            crate::dec_ref(diagnostic_key);
            crate::dec_ref(kind);
            crate::dec_ref(message);
        }

        let missing_parts = super::Url_u002Ebuild(std::ptr::null_mut());
        assert!(unsafe { reml_is_ctor_Err(missing_parts) });
        assert!(unsafe {
            reml_is_ctor_tag(
                super::net_field_ptr(decode_err_payload(missing_parts), 0),
                8,
            )
        });
        unsafe { crate::dec_ref(missing_parts) };
    }
    #[test]
    fn rndpech_url_https_default_port_roundtrip_matches_mir_oracle() {
        let text = "HTTPS://Example.TEST/v1?q=a%20b#top";
        let parsed = super::Url_u002Eparse(RuntimeAbiString {
            data: text.as_ptr() as *const i8,
            length: text.len() as i64,
        });
        let payload = decode_ok_payload(parsed);
        let normalized = url_text_from_abi(super::Url_u002Eto_text(payload));
        assert_eq!(normalized, "https://example.test/v1?q=a%20b#top");
    }
    #[test]
    fn net_bridge_url_build_current_subset_boundary() {
        let built = unsafe {
            let scheme = super::net_box_string("HTTP");
            let user_info = std::ptr::null_mut();
            let host = super::net_box_string("127.0.0.1");
            let port = std::ptr::null_mut();
            let path = super::net_box_string("");
            let query = super::net_box_string("x=1");
            let fragment = super::net_box_string("frag");
            let mut fields = [scheme, user_info, host, port, path, query, fragment];
            let parts = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
            super::Url_u002Ebuild(parts)
        };
        let normalized = normalize_url_build_result(decode_ok_payload(built));
        assert_eq!(
            normalized.get("scheme"),
            Some(&Value::String("http".into()))
        );
        assert_eq!(
            normalized.pointer("/authority/host"),
            Some(&Value::String("127.0.0.1".into()))
        );
        assert_eq!(
            normalized.pointer("/authority/port"),
            Some(&Value::from(80))
        );
        assert_eq!(normalized.get("path"), Some(&Value::String("/".into())));
        assert_eq!(normalized.get("query"), Some(&Value::String("x=1".into())));
        assert_eq!(
            normalized.get("fragment"),
            Some(&Value::String("frag".into()))
        );
    }
    #[test]
    fn net_bridge_url_build_success_matches_current_oracle() {
        let built = unsafe {
            let scheme = super::net_box_string("HTTP");
            let user_info = std::ptr::null_mut();
            let host = super::net_box_string("127.0.0.1");
            let port = std::ptr::null_mut();
            let path = super::net_box_string("");
            let query = super::net_box_string("x=1");
            let fragment = super::net_box_string("frag");
            let mut fields = [scheme, user_info, host, port, path, query, fragment];
            let parts = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
            super::Url_u002Ebuild(parts)
        };
        let normalized = normalize_url_build_result(decode_ok_payload(built));
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/expected/runtime_smoke/net/current/url-build-success.result.json");
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(normalized, expected, "url build success oracle drifted");
    }
    #[test]
    fn net_bridge_url_parse_build_roundtrip_matches_current_oracle() {
        let parsed = super::Url_u002Eparse(RuntimeAbiString {
            data: "http://user@127.0.0.1:8080/health?x=1#frag".as_ptr() as *const i8,
            length: "http://user@127.0.0.1:8080/health?x=1#frag".len() as i64,
        });
        let parsed_id = unsafe { super::url_id_from_boxed_value(decode_ok_payload(parsed)) }
            .expect("parsed url owner");
        let parsed_handle =
            super::load_url_handle(parsed_id as usize).expect("stored parse-build roundtrip url");

        let built = unsafe {
            let scheme = super::net_box_string(&parsed_handle.scheme);
            let user_info = parsed_handle
                .authority_user_info
                .as_deref()
                .map(|value| super::net_box_string(value))
                .unwrap_or(std::ptr::null_mut());
            let host = super::net_box_string(&parsed_handle.authority_host);
            let port = parsed_handle
                .authority_port
                .map(i64::from)
                .map(|value| super::net_box_i64(value))
                .unwrap_or(std::ptr::null_mut());
            let path = super::net_box_string(&parsed_handle.path);
            let query = parsed_handle
                .query
                .as_deref()
                .map(|value| super::net_box_string(value))
                .unwrap_or(std::ptr::null_mut());
            let fragment = parsed_handle
                .fragment
                .as_deref()
                .map(|value| super::net_box_string(value))
                .unwrap_or(std::ptr::null_mut());
            let mut fields = [scheme, user_info, host, port, path, query, fragment];
            let parts = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
            super::Url_u002Ebuild(parts)
        };
        let normalized = normalize_url_build_result(decode_ok_payload(built));
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/current/url-parse-build-roundtrip-success.result.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized, expected,
            "url parse-build roundtrip oracle drifted"
        );
    }
    #[test]
    fn net_bridge_url_build_parse_roundtrip_matches_current_oracle() {
        let built = unsafe {
            let scheme = super::net_box_string("HTTP");
            let user_info = super::net_box_string("user");
            let host = super::net_box_string("127.0.0.1");
            let port = super::net_box_i64(8080);
            let path = super::net_box_string("/health");
            let query = super::net_box_string("x=1");
            let fragment = super::net_box_string("frag");
            let mut fields = [scheme, user_info, host, port, path, query, fragment];
            let parts = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
            super::Url_u002Ebuild(parts)
        };
        let built_id = unsafe { super::url_id_from_boxed_value(decode_ok_payload(built)) }
            .expect("built url owner");
        let built_handle =
            super::load_url_handle(built_id as usize).expect("stored build-parse roundtrip url");
        let built_normalized = normalize_url_handle(&built_handle);

        let parsed = super::Url_u002Eparse(RuntimeAbiString {
            data: "http://user@127.0.0.1:8080/health?x=1#frag".as_ptr() as *const i8,
            length: "http://user@127.0.0.1:8080/health?x=1#frag".len() as i64,
        });
        let parsed_id = unsafe { super::url_id_from_boxed_value(decode_ok_payload(parsed)) }
            .expect("parsed url owner");
        let parsed_handle =
            super::load_url_handle(parsed_id as usize).expect("stored parsed roundtrip url");
        let parsed_normalized = normalize_url_handle(&parsed_handle);

        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/current/url-build-parse-roundtrip-success.result.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            built_normalized, expected,
            "url build-parse roundtrip build oracle drifted"
        );
        assert_eq!(
            parsed_normalized, expected,
            "url build-parse roundtrip parse oracle drifted"
        );
    }
    #[test]
    fn net_bridge_url_to_text_matches_current_oracle() {
        let built = unsafe {
            let scheme = super::net_box_string("HTTP");
            let user_info = super::net_box_string("user");
            let host = super::net_box_string("127.0.0.1");
            let port = super::net_box_i64(8080);
            let path = super::net_box_string("/health");
            let query = super::net_box_string("x=1");
            let fragment = super::net_box_string("frag");
            let mut fields = [scheme, user_info, host, port, path, query, fragment];
            let parts = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
            super::Url_u002Ebuild(parts)
        };
        let built = decode_ok_payload(built);
        let normalized = normalize_url_text_result(super::Url_u002Eto_text(built));
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/expected/runtime_smoke/net/current/url-to-text-success.result.json");
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(normalized, expected, "url to_text success oracle drifted");
    }
    #[test]
    fn net_bridge_url_to_text_omits_default_http_port() {
        let built = unsafe {
            let scheme = super::net_box_string("http");
            let user_info = std::ptr::null_mut();
            let host = super::net_box_string("127.0.0.1");
            let port = std::ptr::null_mut();
            let path = super::net_box_string("/");
            let query = std::ptr::null_mut();
            let fragment = std::ptr::null_mut();
            let mut fields = [scheme, user_info, host, port, path, query, fragment];
            let parts = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
            super::Url_u002Ebuild(parts)
        };
        let built = decode_ok_payload(built);
        let text = url_text_from_abi(super::Url_u002Eto_text(built));
        assert_eq!(text, "http://127.0.0.1/");
    }
    #[test]
    fn net_bridge_url_build_failure_matches_current_oracle() {
        let invalid_scheme = unsafe {
            let scheme = super::net_box_string("");
            let user_info = std::ptr::null_mut();
            let host = super::net_box_string("127.0.0.1");
            let port = std::ptr::null_mut();
            let path = super::net_box_string("/");
            let query = std::ptr::null_mut();
            let fragment = std::ptr::null_mut();
            let mut fields = [scheme, user_info, host, port, path, query, fragment];
            let parts = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
            super::Url_u002Ebuild(parts)
        };
        let invalid_scheme = normalize_url_error(decode_err_payload(invalid_scheme));
        let invalid_scheme_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/url-build-invalid-scheme.error.json",
        );
        let invalid_scheme_expected = fs::read_to_string(&invalid_scheme_path)
            .unwrap_or_else(|err| panic!("failed to read {invalid_scheme_path:?}: {err}"));
        let invalid_scheme_expected: Value = serde_json::from_str(&invalid_scheme_expected)
            .unwrap_or_else(|err| panic!("failed to parse {invalid_scheme_path:?}: {err}"));
        assert_eq!(
            invalid_scheme, invalid_scheme_expected,
            "url build invalid scheme oracle drifted"
        );

        let invalid_host = unsafe {
            let scheme = super::net_box_string("http");
            let user_info = std::ptr::null_mut();
            let host = super::net_box_string("");
            let port = std::ptr::null_mut();
            let path = super::net_box_string("/");
            let query = std::ptr::null_mut();
            let fragment = std::ptr::null_mut();
            let mut fields = [scheme, user_info, host, port, path, query, fragment];
            let parts = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
            super::Url_u002Ebuild(parts)
        };
        let invalid_host = normalize_url_error(decode_err_payload(invalid_host));
        let invalid_host_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/url-build-invalid-host.error.json",
        );
        let invalid_host_expected = fs::read_to_string(&invalid_host_path)
            .unwrap_or_else(|err| panic!("failed to read {invalid_host_path:?}: {err}"));
        let invalid_host_expected: Value = serde_json::from_str(&invalid_host_expected)
            .unwrap_or_else(|err| panic!("failed to parse {invalid_host_path:?}: {err}"));
        assert_eq!(
            invalid_host, invalid_host_expected,
            "url build invalid host oracle drifted"
        );

        let invalid_port = unsafe {
            let scheme = super::net_box_string("http");
            let user_info = std::ptr::null_mut();
            let host = super::net_box_string("127.0.0.1");
            let port = super::net_box_i64(0);
            let path = super::net_box_string("/");
            let query = std::ptr::null_mut();
            let fragment = std::ptr::null_mut();
            let mut fields = [scheme, user_info, host, port, path, query, fragment];
            let parts = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
            super::Url_u002Ebuild(parts)
        };
        let invalid_port = normalize_url_error(decode_err_payload(invalid_port));
        let invalid_port_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/url-build-invalid-port.error.json",
        );
        let invalid_port_expected = fs::read_to_string(&invalid_port_path)
            .unwrap_or_else(|err| panic!("failed to read {invalid_port_path:?}: {err}"));
        let invalid_port_expected: Value = serde_json::from_str(&invalid_port_expected)
            .unwrap_or_else(|err| panic!("failed to parse {invalid_port_path:?}: {err}"));
        assert_eq!(
            invalid_port, invalid_port_expected,
            "url build invalid port oracle drifted"
        );

        let invalid_path = unsafe {
            let scheme = super::net_box_string("http");
            let user_info = std::ptr::null_mut();
            let host = super::net_box_string("127.0.0.1");
            let port = std::ptr::null_mut();
            let path = super::net_box_string("health");
            let query = std::ptr::null_mut();
            let fragment = std::ptr::null_mut();
            let mut fields = [scheme, user_info, host, port, path, query, fragment];
            let parts = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
            super::Url_u002Ebuild(parts)
        };
        let invalid_path = normalize_url_error(decode_err_payload(invalid_path));
        let invalid_path_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/url-build-invalid-path.error.json",
        );
        let invalid_path_expected = fs::read_to_string(&invalid_path_path)
            .unwrap_or_else(|err| panic!("failed to read {invalid_path_path:?}: {err}"));
        let invalid_path_expected: Value = serde_json::from_str(&invalid_path_expected)
            .unwrap_or_else(|err| panic!("failed to parse {invalid_path_path:?}: {err}"));
        assert_eq!(
            invalid_path, invalid_path_expected,
            "url build invalid path oracle drifted"
        );

        let invalid_query = unsafe {
            let scheme = super::net_box_string("http");
            let user_info = std::ptr::null_mut();
            let host = super::net_box_string("127.0.0.1");
            let port = std::ptr::null_mut();
            let path = super::net_box_string("/health");
            let query = super::net_box_string("x=1#dup");
            let fragment = std::ptr::null_mut();
            let mut fields = [scheme, user_info, host, port, path, query, fragment];
            let parts = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
            super::Url_u002Ebuild(parts)
        };
        let invalid_query = normalize_url_error(decode_err_payload(invalid_query));
        let invalid_query_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/url-build-invalid-query.error.json",
        );
        let invalid_query_expected = fs::read_to_string(&invalid_query_path)
            .unwrap_or_else(|err| panic!("failed to read {invalid_query_path:?}: {err}"));
        let invalid_query_expected: Value = serde_json::from_str(&invalid_query_expected)
            .unwrap_or_else(|err| panic!("failed to parse {invalid_query_path:?}: {err}"));
        assert_eq!(
            invalid_query, invalid_query_expected,
            "url build invalid query oracle drifted"
        );

        let invalid_fragment = unsafe {
            let scheme = super::net_box_string("http");
            let user_info = std::ptr::null_mut();
            let host = super::net_box_string("127.0.0.1");
            let port = std::ptr::null_mut();
            let path = super::net_box_string("/health");
            let query = std::ptr::null_mut();
            let fragment = super::net_box_string("frag#dup");
            let mut fields = [scheme, user_info, host, port, path, query, fragment];
            let parts = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
            super::Url_u002Ebuild(parts)
        };
        let invalid_fragment = normalize_url_error(decode_err_payload(invalid_fragment));
        let invalid_fragment_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/url-build-invalid-fragment.error.json",
        );
        let invalid_fragment_expected = fs::read_to_string(&invalid_fragment_path)
            .unwrap_or_else(|err| panic!("failed to read {invalid_fragment_path:?}: {err}"));
        let invalid_fragment_expected: Value = serde_json::from_str(&invalid_fragment_expected)
            .unwrap_or_else(|err| panic!("failed to parse {invalid_fragment_path:?}: {err}"));
        assert_eq!(
            invalid_fragment, invalid_fragment_expected,
            "url build invalid fragment oracle drifted"
        );
    }
    #[test]
    fn net_bridge_url_parse_failure_matches_current_oracle() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.recorded_capability_checks();

        let unsupported = super::Url_u002Eparse(RuntimeAbiString {
            data: "ftp://example.com/health".as_ptr() as *const i8,
            length: "ftp://example.com/health".len() as i64,
        });
        let normalized = normalize_url_error(decode_err_payload(unsupported));
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/expected/runtime_smoke/net/failure/current/url-parse-unsupported-scheme.error.json");
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            normalized, expected,
            "url parse unsupported scheme oracle drifted"
        );

        let invalid_port = super::Url_u002Eparse(RuntimeAbiString {
            data: "udp://0.0.0.0:70000/".as_ptr() as *const i8,
            length: "udp://0.0.0.0:70000/".len() as i64,
        });
        let invalid_port = normalize_url_error(decode_err_payload(invalid_port));
        let invalid_port_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/url-parse-invalid-port.error.json",
        );
        let invalid_port_expected = fs::read_to_string(&invalid_port_path)
            .unwrap_or_else(|err| panic!("failed to read {invalid_port_path:?}: {err}"));
        let invalid_port_expected: Value = serde_json::from_str(&invalid_port_expected)
            .unwrap_or_else(|err| panic!("failed to parse {invalid_port_path:?}: {err}"));
        assert_eq!(
            invalid_port, invalid_port_expected,
            "url parse invalid port oracle drifted"
        );

        let missing_authority = super::Url_u002Eparse(RuntimeAbiString {
            data: "http:///health".as_ptr() as *const i8,
            length: "http:///health".len() as i64,
        });
        let missing_authority = normalize_url_error(decode_err_payload(missing_authority));
        let missing_authority_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/expected/runtime_smoke/net/failure/current/url-parse-missing-authority.error.json");
        let missing_authority_expected = fs::read_to_string(&missing_authority_path)
            .unwrap_or_else(|err| panic!("failed to read {missing_authority_path:?}: {err}"));
        let missing_authority_expected: Value = serde_json::from_str(&missing_authority_expected)
            .unwrap_or_else(|err| panic!("failed to parse {missing_authority_path:?}: {err}"));
        assert_eq!(
            missing_authority, missing_authority_expected,
            "url parse missing authority oracle drifted"
        );

        let invalid_host = super::Url_u002Eparse(RuntimeAbiString {
            data: "http://user@/health".as_ptr() as *const i8,
            length: "http://user@/health".len() as i64,
        });
        let invalid_host = normalize_url_error(decode_err_payload(invalid_host));
        let invalid_host_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/url-parse-invalid-host.error.json",
        );
        let invalid_host_expected = fs::read_to_string(&invalid_host_path)
            .unwrap_or_else(|err| panic!("failed to read {invalid_host_path:?}: {err}"));
        let invalid_host_expected: Value = serde_json::from_str(&invalid_host_expected)
            .unwrap_or_else(|err| panic!("failed to parse {invalid_host_path:?}: {err}"));
        assert_eq!(
            invalid_host, invalid_host_expected,
            "url parse invalid host oracle drifted"
        );

        let invalid_ipv6_host = super::Url_u002Eparse(RuntimeAbiString {
            data: "http://[]:8080/".as_ptr() as *const i8,
            length: "http://[]:8080/".len() as i64,
        });
        let invalid_ipv6_host = normalize_url_error(decode_err_payload(invalid_ipv6_host));
        assert_eq!(
            invalid_ipv6_host, invalid_host_expected,
            "url parse invalid ipv6 host oracle drifted"
        );

        let invalid_fragment = super::Url_u002Eparse(RuntimeAbiString {
            data: "http://127.0.0.1/health?x=1#frag#dup".as_ptr() as *const i8,
            length: "http://127.0.0.1/health?x=1#frag#dup".len() as i64,
        });
        let invalid_fragment = normalize_url_error(decode_err_payload(invalid_fragment));
        let invalid_fragment_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/failure/current/url-parse-invalid-fragment.error.json",
        );
        let invalid_fragment_expected = fs::read_to_string(&invalid_fragment_path)
            .unwrap_or_else(|err| panic!("failed to read {invalid_fragment_path:?}: {err}"));
        let invalid_fragment_expected: Value = serde_json::from_str(&invalid_fragment_expected)
            .unwrap_or_else(|err| panic!("failed to parse {invalid_fragment_path:?}: {err}"));
        assert_eq!(
            invalid_fragment, invalid_fragment_expected,
            "url parse invalid fragment oracle drifted"
        );

        let events = registry.capability_checks_since(baseline);
        assert!(
            events.is_empty(),
            "url parse failure must not emit audit events"
        );
    }
    #[test]
    fn portable_url_resolution_normalizes_relative_references() {
        let base_text = "https://example.test/a/b/index.html?old=1#old";
        let base = super::Url_u002Eparse(RuntimeAbiString {
            data: base_text.as_ptr().cast(),
            length: base_text.len() as i64,
        });
        let reference = "../next?q=2#new";
        let resolved = super::reml_std_net_url_resolve_v1(
            decode_ok_payload(base),
            RuntimeAbiString {
                data: reference.as_ptr().cast(),
                length: reference.len() as i64,
            },
        );
        assert_eq!(
            url_text_from_abi(super::Url_u002Eto_text(decode_ok_payload(resolved))),
            "https://example.test/a/next?q=2#new"
        );
        let empty = "";
        let without_fragment = super::reml_std_net_url_resolve_v1(
            decode_ok_payload(base),
            RuntimeAbiString {
                data: empty.as_ptr().cast(),
                length: 0,
            },
        );
        assert_eq!(
            url_text_from_abi(super::Url_u002Eto_text(decode_ok_payload(without_fragment))),
            "https://example.test/a/b/index.html?old=1"
        );
        unsafe {
            crate::dec_ref(without_fragment);
            crate::dec_ref(resolved);
            crate::dec_ref(base);
        }
    }
}

#[cfg(test)]
mod url_boundary_tests {
    use super::*;
    use crate::{reml_adt_payload, reml_is_ctor_tag, RESULT_TAG_ERR, RESULT_TAG_OK};
    fn abi(text: &str) -> RuntimeAbiString {
        RuntimeAbiString {
            data: text.as_ptr().cast(),
            length: text.len() as i64,
        }
    }
    fn error_tag(result: *mut c_void, expected: i32, message: &str) {
        unsafe {
            assert!(reml_is_ctor_tag(result, RESULT_TAG_ERR));
            let error = reml_adt_payload(result);
            assert!(reml_is_ctor_tag(net_field_ptr(error, 0), expected));
            assert_eq!(
                net_string_from_value(net_field_ptr(error, 1)).as_deref(),
                Some(message)
            );
            dec_ref(result);
        }
    }
    fn owner(result: *mut c_void) -> *mut c_void {
        unsafe {
            assert!(reml_is_ctor_tag(result, RESULT_TAG_OK));
            let payload = reml_adt_payload(result);
            crate::inc_ref(payload);
            payload
        }
    }
    fn parse_error(text: &str, kind: UrlErrorKindTag, message: &str) {
        let (actual, actual_message, _) = parse_url_text(text).err().unwrap();
        assert_eq!(actual as i32, kind as i32);
        assert_eq!(actual_message, message);
    }
    #[test]
    fn parse_build_rejection_priority_and_owned_optional_inputs_are_preserved() {
        parse_error(
            "ftp://@[]:bad/a?b#c#d",
            UrlErrorKindTag::UnsupportedScheme,
            "unsupported url scheme: ftp",
        );
        parse_error(
            "http://a@b@[]:bad/a?b#c#d",
            UrlErrorKindTag::InvalidHost,
            "invalid host",
        );
        parse_error(
            "http://[]:bad/a?b#c#d",
            UrlErrorKindTag::InvalidHost,
            "invalid host",
        );
        parse_error(
            "http://host:bad/a?b#c#d",
            UrlErrorKindTag::InvalidPort,
            "invalid port",
        );
        parse_error(
            "http://host:80/a?b#c#d",
            UrlErrorKindTag::InvalidFragment,
            "invalid fragment",
        );
        for (scheme, user, host, port, path, query, fragment, expected) in [
            (
                "",
                Some("bad@user"),
                "[]",
                Some(-1),
                "bad",
                Some("?"),
                Some("#"),
                UrlErrorKindTag::InvalidScheme,
            ),
            (
                "http",
                Some("bad@user"),
                "[]",
                Some(-1),
                "bad",
                Some("?"),
                Some("#"),
                UrlErrorKindTag::InvalidHost,
            ),
            (
                "http",
                None,
                "host",
                Some(-1),
                "bad",
                Some("?"),
                Some("#"),
                UrlErrorKindTag::InvalidPort,
            ),
            (
                "http",
                None,
                "host",
                Some(80),
                "bad",
                Some("?"),
                Some("#"),
                UrlErrorKindTag::InvalidPath,
            ),
            (
                "http",
                None,
                "host",
                Some(80),
                "/ok",
                Some("?"),
                Some("#"),
                UrlErrorKindTag::InvalidQuery,
            ),
            (
                "http",
                None,
                "host",
                Some(80),
                "/ok",
                Some("ok"),
                Some("#"),
                UrlErrorKindTag::InvalidFragment,
            ),
        ] {
            let actual = build_url_parts(
                scheme,
                user.map(str::to_owned),
                host,
                port,
                path,
                query.map(str::to_owned),
                fragment.map(str::to_owned),
                false,
            )
            .err()
            .unwrap();
            assert_eq!(actual.0 as i32, expected as i32);
        }
    }
    #[test]
    fn parse_and_build_normalize_idna_hosts() {
        let parsed = parse_url_text("HTTP://例え.test/").ok().expect("IDN URL");
        let built = build_url_parts("http", None, "例え。test", None, "/", None, None, false)
            .ok()
            .expect("IDN URL parts");
        for url in [parsed, built] {
            assert_eq!(url.authority_host, "xn--r8jz45g.test");
            assert_eq!(url.canonical_raw(), "http://xn--r8jz45g.test/");
        }
        for error in [
            parse_url_text("http://a\u{200d}b.test/").err().unwrap(),
            build_url_parts("http", None, "bad#host.test", None, "/", None, None, false)
                .err()
                .unwrap(),
        ] {
            assert!(matches!(error.0, UrlErrorKindTag::InvalidHost));
            assert_eq!(error.2, "net.url.invalid_host");
        }
    }

    #[test]
    fn ipv6_uses_the_scheme_default_and_only_the_legacy_abi_accepts_udp_zero() {
        let parsed = parse_url_text("https://[0:0:0:0:0:0:0:1]/").ok().unwrap();
        assert_eq!(parsed.authority_port, Some(443));
        assert_eq!(parsed.canonical_raw(), "https://[::1]/");
        let built = build_url_parts("https", None, "::1", None, "/", None, None, false)
            .ok()
            .unwrap();
        assert_eq!(built.authority_port, Some(443));
        assert_eq!(built.canonical_raw(), "https://[::1]/");
        error_tag(
            reml_std_net_url_parse_v2(abi("udp://@HOST:0?")),
            UrlErrorKindTag::InvalidPort as i32,
            "invalid port",
        );
        let udp = parse_url_text_with_legacy_udp_bind("udp://@HOST:0?", true)
            .ok()
            .unwrap();
        assert_eq!(udp.authority_user_info.as_deref(), Some(""));
        assert_eq!(udp.authority_port, Some(0));
        assert_eq!(udp.canonical_raw(), "udp://@host:0/?");
    }
    #[test]
    fn native_resolution_retains_base_snapshot_and_checks_limits_before_registration() {
        let text = "https://host/a/index?old=1#old";
        let parsed = Url_u002Eparse(abi(text));
        let base = owner(parsed);
        let id = unsafe { url_id_from_boxed_value(base) }.unwrap();
        let result = reml_std_net_url_resolve_v1(base, abi("../next?new=2#new"));
        let resolved = owner(result);
        let resolved_id = unsafe { url_id_from_boxed_value(resolved) }.unwrap();
        let next = load_url_handle(resolved_id).unwrap();
        assert_eq!(next.canonical_raw(), "https://host/next?new=2#new");
        // Preserve the current relative resolution behavior, which leaves raw intact.
        assert_eq!(next.raw, text);
        assert_eq!(load_url_handle(id).unwrap().canonical_raw(), text);
        let counter = URL_HANDLE_COUNTER.load(Ordering::Relaxed);
        let reference = "x".repeat(PORTABLE_NET_TEXT_LIMIT + 1);
        error_tag(
            reml_std_net_url_resolve_v1(base, abi(&reference)),
            UrlErrorKindTag::InvalidPath as i32,
            "URL reference exceeds 64 KiB",
        );
        error_tag(
            reml_std_net_url_resolve_v1(std::ptr::null_mut(), abi(&reference)),
            UrlErrorKindTag::InvalidEncoding as i32,
            "base URL is invalid",
        );
        assert_eq!(URL_HANDLE_COUNTER.load(Ordering::Relaxed), counter);
        unsafe {
            dec_ref(resolved);
            dec_ref(result);
            dec_ref(base);
            dec_ref(parsed)
        };
        assert!(load_url_handle(id).is_none());
        assert!(load_url_handle(resolved_id).is_none());
    }
    #[test]
    fn query_append_updates_only_owned_snapshot_and_native_owner_lifetime() {
        let original = parse_url_text("http://host/a?#fragment").ok().unwrap();
        let owner = make_url_handle_owner(original);
        let id = unsafe { url_id_from_boxed_value(owner) }.unwrap();
        let mut next = load_url_handle(id).unwrap();
        next.append_query_pair("x=a%20b".into());
        assert_eq!(next.canonical_raw(), "http://host/a?x=a%20b#fragment");
        assert_eq!(next.raw, next.canonical_raw());
        next.append_query_pair("y=2".into());
        assert_eq!(next.query.as_deref(), Some("x=a%20b&y=2"));
        assert_eq!(load_url_handle(id).unwrap().query.as_deref(), Some(""));
        unsafe { dec_ref(owner) };
        assert!(load_url_handle(id).is_none());
        assert_eq!(next.request_target(), "/a?x=a%20b&y=2");
    }
}
