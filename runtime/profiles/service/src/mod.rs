//! Bounded HTTP service provider for `reml-profile-service`.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::io::Write;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use once_cell::sync::Lazy;
use reml_contracts::stdlib::v3::{NAMED_RESPONSE_STATUSES, RESPONSE_STATUS_OTHER_TAG};

mod http_content;
mod http_request;
mod http_server;

const MAX_CONNECTIONS: usize = 1024;
const MAX_HEADER_BYTES: usize = 65_536;
const MAX_BODY_BYTES: usize = 16 * 1024 * 1024;
const MAX_TIMEOUT_MS: usize = 60_000;
const MAX_PATTERN_BYTES: usize = 2_048;
const MAX_REQUESTS: usize = 100_000;
const MAX_DRAIN_TIMEOUT_MS: usize = 60_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(i32)]
pub enum ServiceErrorKind {
    ProviderMissing = 0,
    Unsupported = 1,
    InvalidAddress = 2,
    InvalidOptions = 3,
    InvalidRoute = 4,
    BodyTooLarge = 5,
    Closed = 6,
    LimitExceeded = 7,
    ProviderFailure = 8,
    InvalidStatus = 9,
    JsonEncodeFailed = 10,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ServiceError {
    pub kind: ServiceErrorKind,
    pub code: &'static str,
    pub message: String,
}

impl ServiceError {
    fn new(kind: ServiceErrorKind, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            kind,
            code,
            message: message.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ServerOptions {
    pub max_connections: usize,
    pub max_header_bytes: usize,
    pub max_body_bytes: usize,
    pub read_timeout_ms: usize,
}

impl ServerOptions {
    const SAFE: Self = Self {
        max_connections: 16,
        max_header_bytes: 16 * 1024,
        max_body_bytes: 1024 * 1024,
        read_timeout_ms: 5_000,
    };

    pub fn validate(self) -> Result<Self, ServiceError> {
        if !(1..=MAX_CONNECTIONS).contains(&self.max_connections)
            || !(1..=MAX_HEADER_BYTES).contains(&self.max_header_bytes)
            || !(1..=MAX_BODY_BYTES).contains(&self.max_body_bytes)
            || !(1..=MAX_TIMEOUT_MS).contains(&self.read_timeout_ms)
        {
            return Err(ServiceError::new(
                ServiceErrorKind::InvalidOptions,
                "profile.service.invalid_options",
                "server option is zero or exceeds its hard limit",
            ));
        }
        Ok(self)
    }
}

struct Server {
    listener: TcpListener,
    options: ServerOptions,
}

struct Route {
    handler: *mut c_void,
}

struct RouteEntry {
    method: i32,
    path: String,
    route: Route,
}

unsafe impl Send for Route {}

impl Clone for Route {
    fn clone(&self) -> Self {
        unsafe { crate::inc_ref(self.handler) };
        Self {
            handler: self.handler,
        }
    }
}

impl Drop for Route {
    fn drop(&mut self) {
        if !self.handler.is_null() {
            unsafe { crate::dec_ref(self.handler) };
        }
    }
}

#[derive(Default)]
struct Router {
    routes: BTreeMap<(i32, String), Route>,
}

#[allow(dead_code)]
enum ServiceAbiValue {
    Server(Server),
    Router(Router),
    RouteEntry(RouteEntry),
}

static ABI_OWNERS: Lazy<Mutex<BTreeMap<usize, usize>>> = Lazy::new(|| Mutex::new(BTreeMap::new()));
static LIVE_VALUES: AtomicUsize = AtomicUsize::new(0);

extern "C" fn release_value(payload: *mut c_void) {
    if payload.is_null() {
        return;
    }
    let payload_id = payload as usize;
    let mut owners = ABI_OWNERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let owner = owners
        .iter()
        .find_map(|(owner, registered)| (*registered == payload_id).then_some(*owner));
    if let Some(owner) = owner {
        owners.remove(&owner);
        drop(owners);
        drop(unsafe { Box::from_raw(payload.cast::<ServiceAbiValue>()) });
        LIVE_VALUES.fetch_sub(1, Ordering::Relaxed);
    }
}

fn abi_value(value: ServiceAbiValue) -> *mut c_void {
    let payload = Box::into_raw(Box::new(value)).cast::<c_void>();
    let owner = unsafe { crate::reml_foreign_owner_new(payload, release_value as *mut c_void) };
    if owner.is_null() {
        drop(unsafe { Box::from_raw(payload.cast::<ServiceAbiValue>()) });
        return std::ptr::null_mut();
    }
    ABI_OWNERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(owner as usize, payload as usize);
    LIVE_VALUES.fetch_add(1, Ordering::Relaxed);
    owner
}

unsafe fn take_value(pointer: *mut c_void) -> Option<ServiceAbiValue> {
    let payload = ABI_OWNERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&(pointer as usize))?;
    unsafe { crate::dec_ref(pointer) };
    LIVE_VALUES.fetch_sub(1, Ordering::Relaxed);
    Some(*unsafe { Box::from_raw(payload as *mut ServiceAbiValue) })
}

fn with_value<R>(pointer: *mut c_void, operation: impl FnOnce(&ServiceAbiValue) -> R) -> Option<R> {
    let owners = ABI_OWNERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let payload = *owners.get(&(pointer as usize))?;
    Some(operation(unsafe { &*(payload as *const ServiceAbiValue) }))
}

unsafe fn integer(value: *mut c_void) -> Option<usize> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_INT {
        return None;
    }
    usize::try_from(unsafe { crate::reml_unbox_i64(value) }).ok()
}

unsafe fn options(value: *mut c_void) -> Result<ServerOptions, ServiceError> {
    let field = |index| {
        crate::p50_record_field(value, index, 4).and_then(|value| unsafe { integer(value) })
    };
    ServerOptions {
        max_connections: field(0).ok_or_else(invalid_options)?,
        max_header_bytes: field(1).ok_or_else(invalid_options)?,
        max_body_bytes: field(2).ok_or_else(invalid_options)?,
        read_timeout_ms: field(3).ok_or_else(invalid_options)?,
    }
    .validate()
}

fn invalid_options() -> ServiceError {
    ServiceError::new(
        ServiceErrorKind::InvalidOptions,
        "profile.service.invalid_options",
        "server options record is invalid",
    )
}

unsafe fn error_value(error: ServiceError) -> *mut c_void {
    crate::runtime_owned_record(vec![
        crate::reml_adt_new(error.kind as i32, std::ptr::null_mut()),
        crate::runtime_box_string(error.code),
        crate::runtime_box_string(&error.message),
    ])
}

unsafe fn result<T>(
    value: Result<T, ServiceError>,
    ok: impl FnOnce(T) -> *mut c_void,
) -> *mut c_void {
    match value {
        Ok(value) => crate::reml_result_ok_payload(ok(value)),
        Err(error) => crate::reml_result_err_payload(error_value(error)),
    }
}

fn boundary_error() -> *mut c_void {
    unsafe {
        result::<()>(
            Err(ServiceError::new(
                ServiceErrorKind::ProviderFailure,
                "profile.service.provider_failure",
                "invalid profile.service ABI value",
            )),
            |_| std::ptr::null_mut(),
        )
    }
}

fn method_tag(value: *mut c_void) -> Option<i32> {
    (0..=6).find(|tag| unsafe { crate::reml_is_ctor_tag(value, *tag) })
}

fn validate_pattern(pattern: &str) -> Result<(), ServiceError> {
    if !pattern.starts_with('/')
        || pattern.contains(['\0', '?', '#'])
        || pattern.len() > MAX_PATTERN_BYTES
    {
        Err(ServiceError::new(
            ServiceErrorKind::InvalidRoute,
            "profile.service.invalid_route",
            "route pattern must be an absolute bounded path",
        ))
    } else {
        Ok(())
    }
}

impl Router {
    fn insert(&mut self, method: i32, path: String, route: Route) -> Result<(), ServiceError> {
        validate_pattern(&path)?;
        match self.routes.entry((method, path)) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(route);
                Ok(())
            }
            std::collections::btree_map::Entry::Occupied(entry) => {
                let (method, path) = entry.key();
                let method = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"]
                    .get(*method as usize)
                    .copied()
                    .unwrap_or("HTTP");
                Err(ServiceError::new(
                    ServiceErrorKind::InvalidRoute,
                    "profile.service.duplicate_route",
                    format!("route already exists: {method} {path}"),
                ))
            }
        }
    }
}

fn response(status: usize, body: &[u8], content_type: &str) -> *mut c_void {
    response_with_headers(status, body, &[("content-type", content_type)])
}

fn response_with_headers(status: usize, body: &[u8], fields: &[(&str, &str)]) -> *mut c_void {
    unsafe {
        let mut headers = crate::Map_u002Eempty_map();
        for (name, value) in fields {
            headers = crate::runtime_map_insert_owned_local(
                headers,
                crate::runtime_box_string(name),
                crate::runtime_box_string(value),
            );
        }
        crate::runtime_owned_record(vec![
            crate::reml_box_i64(status as i64),
            headers,
            crate::net_box_bytes(body),
        ])
    }
}

fn valid_status(value: *mut c_void) -> Result<usize, ServiceError> {
    let status = unsafe { integer(value) }.unwrap_or_default();
    if (100..=599).contains(&status) {
        Ok(status)
    } else {
        Err(ServiceError::new(
            ServiceErrorKind::InvalidOptions,
            "profile.service.invalid_status",
            "HTTP status must be between 100 and 599",
        ))
    }
}

const FINAL_RESPONSE_STATUS: std::ops::RangeInclusive<usize> = 200..=599;

unsafe fn response_status_code(value: *mut c_void) -> Option<usize> {
    if unsafe { crate::reml_is_ctor_tag(value, RESPONSE_STATUS_OTHER_TAG as i32) } {
        return unsafe { integer(crate::reml_adt_payload(value)) }
            .filter(|code| FINAL_RESPONSE_STATUS.contains(code));
    }
    NAMED_RESPONSE_STATUSES.iter().find_map(|(_, code)| {
        unsafe { crate::reml_is_ctor_tag(value, *code as i32) }.then_some(*code as usize)
    })
}

fn method_from_token(value: &str) -> Option<i32> {
    match value {
        "GET" => Some(0),
        "POST" => Some(1),
        "PUT" => Some(2),
        "PATCH" => Some(3),
        "DELETE" => Some(4),
        "HEAD" => Some(5),
        "OPTIONS" => Some(6),
        _ => None,
    }
}

fn request_value(request: http_request::Request) -> *mut c_void {
    unsafe {
        let mut headers = crate::Map_u002Eempty_map();
        for (name, value) in request.headers {
            headers = crate::runtime_map_insert_owned_local(
                headers,
                crate::runtime_box_string(&name),
                crate::runtime_box_string(&value),
            );
        }
        crate::runtime_owned_record(vec![
            crate::reml_adt_new(request.method, std::ptr::null_mut()),
            crate::net_url_abi::make_url_handle_owner(request.url),
            headers,
            crate::net_box_bytes(&request.body),
        ])
    }
}

fn valid_service_header(name: &str, value: &str) -> bool {
    crate::net_http_abi::valid_http_header(name, value)
        && !value
            .bytes()
            .any(|byte| (byte < b' ' && byte != b'\t') || byte == 0x7f)
}

fn invalid_response_headers() -> ServiceError {
    ServiceError::new(
        ServiceErrorKind::ProviderFailure,
        "profile.service.invalid_response",
        "handler response headers are invalid",
    )
}

fn append_response_headers(head: &mut String, response: *mut c_void) -> Result<(), ServiceError> {
    let headers = crate::p50_record_field(response, 1, 3).ok_or_else(invalid_response_headers)?;
    let entries =
        unsafe { crate::runtime_map_entries(headers) }.ok_or_else(invalid_response_headers)?;
    let mut names = std::collections::BTreeSet::new();
    for (name, value) in entries {
        let name =
            unsafe { crate::net_string_from_value(name) }.ok_or_else(invalid_response_headers)?;
        let name_key = name.to_ascii_lowercase();
        if matches!(
            name_key.as_str(),
            "connection" | "content-length" | "transfer-encoding"
        ) {
            continue;
        }
        let value =
            unsafe { crate::net_string_from_value(value) }.ok_or_else(invalid_response_headers)?;
        if !valid_service_header(&name, &value)
            || !names.insert(name_key)
            || head.len() + name.len() + value.len() + 6 > MAX_HEADER_BYTES
        {
            return Err(invalid_response_headers());
        }
        head.push_str(&name);
        head.push_str(": ");
        head.push_str(&value);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    Ok(())
}

fn write_response(
    stream: &mut TcpStream,
    response: *mut c_void,
    status_range: std::ops::RangeInclusive<usize>,
) -> Result<(), ServiceError> {
    let status = crate::p50_record_field(response, 0, 3)
        .and_then(|value| unsafe { integer(value) })
        .filter(|value| status_range.contains(value))
        .ok_or_else(|| {
            ServiceError::new(
                ServiceErrorKind::ProviderFailure,
                "profile.service.invalid_response",
                "handler response status is invalid",
            )
        })?;
    let body = crate::p50_record_field(response, 2, 3).ok_or_else(|| {
        ServiceError::new(
            ServiceErrorKind::ProviderFailure,
            "profile.service.invalid_response",
            "handler response body is missing",
        )
    })?;
    let body = unsafe { crate::net_bytes_from_value(body) }.map_err(|message| {
        ServiceError::new(
            ServiceErrorKind::ProviderFailure,
            "profile.service.invalid_response",
            message,
        )
    })?;
    if body.len() > MAX_BODY_BYTES {
        return Err(ServiceError::new(
            ServiceErrorKind::BodyTooLarge,
            "profile.service.body_too_large",
            "handler response exceeds hard limit",
        ));
    }
    let reason = match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        404 => "Not Found",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        422 => "Unprocessable Content",
        500 => "Internal Server Error",
        _ => "Response",
    };
    let mut head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    append_response_headers(&mut head, response)?;
    stream
        .write_all(head.as_bytes())
        .and_then(|_| stream.write_all(&body))
        .map_err(|error| {
            ServiceError::new(
                ServiceErrorKind::ProviderFailure,
                "profile.service.write_failed",
                error.to_string(),
            )
        })
}

fn dispatch_connection(
    stream: &mut TcpStream,
    options: ServerOptions,
    router: &Router,
) -> Result<bool, ServiceError> {
    let admitted_at = Instant::now();
    http_request::configure(stream, options)?;
    let request = http_request::receive(stream, options, admitted_at)?;
    let route = router
        .routes
        .get(&(request.method, request.url.path().to_owned()));
    handle_request(stream, request, route, 100..=599)
}

fn handle_request(
    stream: &mut TcpStream,
    request: http_request::Request,
    route: Option<&Route>,
    status_range: std::ops::RangeInclusive<usize>,
) -> Result<bool, ServiceError> {
    let Some(route) = route else {
        stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .map_err(|error| {
                ServiceError::new(
                    ServiceErrorKind::ProviderFailure,
                    "profile.service.write_failed",
                    error.to_string(),
                )
            })?;
        return Ok(false);
    };
    let request = request_value(request);
    let mut arguments = [request];
    let result = unsafe { crate::reml_call(route.handler, 1, arguments.as_mut_ptr()) };
    unsafe { crate::dec_ref(request) };
    if result.is_null() || !unsafe { crate::reml_is_ctor_tag(result, crate::RESULT_TAG_OK) } {
        if !result.is_null() {
            unsafe { crate::dec_ref(result) };
        }
        return Err(ServiceError::new(
            ServiceErrorKind::ProviderFailure,
            "profile.service.handler_failed",
            "route handler returned an error",
        ));
    }
    let response = unsafe { crate::reml_adt_payload(result) };
    let outcome = write_response(stream, response, status_range);
    unsafe { crate::dec_ref(result) };
    outcome.map(|()| true)
}

#[export_name = "reml_profile_service_http_router_v1"]
pub extern "C" fn router_v1() -> *mut c_void {
    abi_value(ServiceAbiValue::Router(Router::default()))
}

#[export_name = "reml_profile_service_http_get_v1"]
pub extern "C" fn get_v1(path: *mut c_void, handler: *mut c_void) -> *mut c_void {
    route_entry(0, path, handler)
}

#[export_name = "reml_profile_service_http_post_v1"]
pub extern "C" fn post_v1(path: *mut c_void, handler: *mut c_void) -> *mut c_void {
    route_entry(1, path, handler)
}

fn route_entry(method: i32, path: *mut c_void, handler: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        let route = Route { handler };
        let Some(path) = (unsafe { crate::net_string_from_value(path) }) else {
            return std::ptr::null_mut();
        };
        abi_value(ServiceAbiValue::RouteEntry(RouteEntry {
            method,
            path,
            route,
        }))
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_profile_service_http_routes_v1"]
pub extern "C" fn routes_v1(entries: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        let outcome = (|| {
            if !entries.is_null()
                && !matches!(
                    unsafe { crate::reml_get_type_tag(entries) },
                    crate::REML_TAG_LIST | crate::REML_TAG_ARRAY
                )
            {
                return Err(invalid_route_entry(0));
            }
            let entries = unsafe { crate::runtime_collect_ptr_list(entries) };
            let mut router = Router::default();
            for (index, entry) in entries.into_iter().enumerate() {
                let (method, path, route) = with_value(entry, |value| match value {
                    ServiceAbiValue::RouteEntry(entry) if !entry.route.handler.is_null() => {
                        Some((entry.method, entry.path.clone(), entry.route.clone()))
                    }
                    _ => None,
                })
                .flatten()
                .ok_or_else(|| invalid_route_entry(index))?;
                router.insert(method, path, route).map_err(|mut error| {
                    error.message = format!("route[{index}]: {}", error.message);
                    error
                })?;
            }
            Ok(router)
        })();
        unsafe { result(outcome, |router| abi_value(ServiceAbiValue::Router(router))) }
    }))
    .unwrap_or_else(|_| boundary_error())
}

fn invalid_route_entry(index: usize) -> ServiceError {
    ServiceError::new(
        ServiceErrorKind::InvalidRoute,
        "profile.service.invalid_route",
        format!("route[{index}] is not a valid route entry"),
    )
}

#[export_name = "reml_profile_service_http_route_v1"]
pub extern "C" fn route_v1(
    router: *mut c_void,
    method: *mut c_void,
    pattern: *mut c_void,
    handler: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(ServiceAbiValue::Router(mut router)) = take_value(router) else {
            if !handler.is_null() {
                crate::dec_ref(handler);
            }
            return boundary_error();
        };
        let route = Route { handler };
        let outcome = (|| {
            let method = method_tag(method).ok_or_else(|| {
                ServiceError::new(
                    ServiceErrorKind::InvalidRoute,
                    "profile.service.invalid_method",
                    "HTTP method is invalid",
                )
            })?;
            let pattern = crate::net_string_from_value(pattern).ok_or_else(|| {
                ServiceError::new(
                    ServiceErrorKind::InvalidRoute,
                    "profile.service.invalid_route",
                    "route pattern is invalid",
                )
            })?;
            if handler.is_null() {
                return Err(ServiceError::new(
                    ServiceErrorKind::InvalidRoute,
                    "profile.service.invalid_handler",
                    "route handler is null",
                ));
            }
            router.insert(method, pattern, route)?;
            Ok(router)
        })();
        result(outcome, |router| abi_value(ServiceAbiValue::Router(router)))
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_service_http_listen_v1"]
pub extern "C" fn listen_v1(address: *mut c_void, options_value: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let outcome = (|| {
            let address = crate::net_address_abi::portable_socket_address_from_value(address)
                .ok_or_else(|| {
                    ServiceError::new(
                        ServiceErrorKind::InvalidAddress,
                        "profile.service.invalid_address",
                        "socket address is invalid",
                    )
                })?;
            listen_socket(address, options(options_value)?)
        })();
        result(outcome, |server| abi_value(ServiceAbiValue::Server(server)))
    }))
    .unwrap_or_else(|_| boundary_error())
}

fn listen_socket(address: SocketAddr, options: ServerOptions) -> Result<Server, ServiceError> {
    let listen_error = |error: std::io::Error| {
        ServiceError::new(
            ServiceErrorKind::ProviderFailure,
            "profile.service.listen_failed",
            format!("{address}: {error}"),
        )
    };
    let listener = TcpListener::bind(address).map_err(listen_error)?;
    listener.set_nonblocking(true).map_err(listen_error)?;
    Ok(Server { listener, options })
}

#[export_name = "reml_profile_service_http_close_v1"]
pub extern "C" fn close_v1(server: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let outcome = match take_value(server) {
            Some(ServiceAbiValue::Server(_)) => Ok(()),
            _ => Err(ServiceError::new(
                ServiceErrorKind::Closed,
                "profile.service.closed",
                "server handle is closed or foreign",
            )),
        };
        result(outcome, |_| std::ptr::null_mut())
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_service_http_read_body_v1"]
pub extern "C" fn read_body_v1(request: *mut c_void, limit: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let outcome = (|| {
            let limit = integer(limit)
                .filter(|value| *value <= MAX_BODY_BYTES)
                .ok_or_else(|| {
                    ServiceError::new(
                        ServiceErrorKind::LimitExceeded,
                        "profile.service.invalid_body_limit",
                        "body limit exceeds hard limit",
                    )
                })?;
            let mut schema = crate::parse::ffi::reml_string_t {
                data: std::ptr::null(),
                length: 0,
            };
            let body_slot = if crate::reml_source_metadata_record(request, &mut schema) {
                let schema = crate::runtime_string_from_abi(schema);
                schema.split('\u{1f}').position(|field| field == "body")
            } else {
                Some(3)
            };
            let invalid_request = || {
                ServiceError::new(
                    ServiceErrorKind::Closed,
                    "profile.service.body_already_read",
                    "request is invalid or its body has already been read",
                )
            };
            let body_slot = body_slot.ok_or_else(invalid_request)?;
            let body =
                crate::p50_record_field(request, body_slot, 4).ok_or_else(invalid_request)?;
            if body.is_null() {
                return Err(ServiceError::new(
                    ServiceErrorKind::Closed,
                    "profile.service.body_already_read",
                    "request body has already been read",
                ));
            }
            let bytes = crate::net_bytes_from_value(body).map_err(|message| {
                ServiceError::new(
                    ServiceErrorKind::ProviderFailure,
                    "profile.service.invalid_request",
                    message,
                )
            })?;
            if bytes.len() > limit {
                return Err(ServiceError::new(
                    ServiceErrorKind::BodyTooLarge,
                    "profile.service.body_too_large",
                    "request body exceeds limit",
                ));
            }
            if !crate::p50_record_replace_field(request, body_slot, std::ptr::null_mut()) {
                return Err(ServiceError::new(
                    ServiceErrorKind::ProviderFailure,
                    "profile.service.invalid_request",
                    "request body could not be consumed",
                ));
            }
            Ok(bytes)
        })();
        result(outcome, |bytes| crate::net_box_bytes(&bytes))
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_service_http_text_v1"]
pub extern "C" fn text_v1(status: *mut c_void, value: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        let status = valid_status(status).unwrap_or(500);
        let text = unsafe { crate::net_string_from_value(value) }.unwrap_or_default();
        response(status, text.as_bytes(), "text/plain; charset=utf-8")
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_profile_service_http_response_status_from_int_v1"]
pub extern "C" fn response_status_from_int_v1(value: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let code = integer(value)
            .filter(|code| FINAL_RESPONSE_STATUS.contains(code))
            .ok_or_else(|| {
                ServiceError::new(
                    ServiceErrorKind::InvalidStatus,
                    "profile.service.invalid_status",
                    "final HTTP status must be between 200 and 599",
                )
            });
        result(code, |code| {
            if NAMED_RESPONSE_STATUSES
                .iter()
                .any(|(_, named)| *named as usize == code)
            {
                crate::reml_adt_new(code as i32, std::ptr::null_mut())
            } else {
                crate::reml_adt_new(RESPONSE_STATUS_OTHER_TAG as i32, value)
            }
        })
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_service_http_text_v2"]
pub extern "C" fn text_v2(status: *mut c_void, value: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(status) = response_status_code(status) else {
            return std::ptr::null_mut();
        };
        let text = crate::net_string_from_value(value).unwrap_or_default();
        response(status, text.as_bytes(), "text/plain; charset=utf-8")
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_profile_service_http_json_v1"]
pub extern "C" fn json_v1(status: *mut c_void, value: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let outcome = (|| {
            let status = valid_status(status)?;
            let encoded = crate::encode_codec::json_stringify_v1(value);
            if encoded.data.is_null() && encoded.length == 0 && !value.is_null() {
                return Err(ServiceError::new(
                    ServiceErrorKind::ProviderFailure,
                    "profile.service.json_encode_failed",
                    "value is not a runtime Json value",
                ));
            }
            let text = crate::runtime_string_from_abi(encoded);
            crate::runtime_release_string_abi(encoded);
            if text.len() > MAX_BODY_BYTES {
                return Err(ServiceError::new(
                    ServiceErrorKind::BodyTooLarge,
                    "profile.service.body_too_large",
                    "encoded JSON exceeds body limit",
                ));
            }
            Ok(response(status, text.as_bytes(), "application/json"))
        })();
        result(outcome, |value| value)
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_service_http_json_v2"]
pub extern "C" fn json_v2(status: *mut c_void, value: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(status) = response_status_code(status) else {
            return boundary_error();
        };
        let outcome = (|| {
            let json = crate::runtime_json_from_value(value)
                .ok_or_else(|| json_encode_failed("value is not Json"))?;
            let body = serde_json::to_vec(json.as_serde())
                .map_err(|error| json_encode_failed(error.to_string()))?;
            if body.len() > MAX_BODY_BYTES {
                return Err(ServiceError::new(
                    ServiceErrorKind::BodyTooLarge,
                    "profile.service.body_too_large",
                    "encoded JSON exceeds body limit",
                ));
            }
            Ok(response(status, &body, "application/json"))
        })();
        result(outcome, |value| value)
    }))
    .unwrap_or_else(|_| boundary_error())
}

fn json_encode_failed(message: impl Into<String>) -> ServiceError {
    ServiceError::new(
        ServiceErrorKind::JsonEncodeFailed,
        "profile.service.json_encode_failed",
        message,
    )
}

#[export_name = "reml_profile_service_http_serve_v1"]
pub extern "C" fn serve_v1(
    server: *mut c_void,
    router: *mut c_void,
    shutdown: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(ServiceAbiValue::Server(server)) = take_value(server) else { return boundary_error(); };
        let Some(ServiceAbiValue::Router(router)) = take_value(router) else { return boundary_error(); };
        let max_requests = crate::p50_record_field(shutdown, 0, 1).and_then(|value| integer(value)).unwrap_or_default();
        let outcome = if !(1..=MAX_REQUESTS).contains(&max_requests) {
            Err(ServiceError::new(ServiceErrorKind::InvalidOptions, "profile.service.invalid_shutdown", "shutdown max_requests is invalid"))
        } else {
            let deadline = Instant::now() + Duration::from_millis(server.options.read_timeout_ms as u64);
            let mut accepted = 0usize;
            let mut served = 0usize;
            let mut rejected = 0usize;
            while accepted < max_requests && accepted < server.options.max_connections && Instant::now() < deadline {
                match server.listener.accept() {
                    Ok((mut stream, _)) => {
                        accepted += 1;
                        match dispatch_connection(&mut stream, server.options, &router) {
                            Ok(true) => served += 1,
                            Ok(false) => rejected += 1,
                            Err(_) => {
                                rejected += 1;
                                let _ = stream.write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                            }
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => std::thread::yield_now(),
                    Err(error) => return result::<()>(Err(ServiceError::new(ServiceErrorKind::ProviderFailure, "profile.service.accept_failed", error.to_string())), |_| std::ptr::null_mut()),
                }
            }
            Ok((accepted, served, rejected))
        };
        result(outcome, |(accepted, served, rejected)| crate::runtime_owned_record(vec![crate::reml_box_i64(accepted as i64), crate::reml_box_i64(served as i64), crate::reml_box_i64(rejected as i64)]))
    })).unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_service_http_safe_options_v1"]
pub extern "C" fn safe_options_v1() -> *mut c_void {
    let options = ServerOptions::SAFE;
    unsafe {
        crate::runtime_owned_record(vec![
            crate::reml_box_i64(options.max_connections as i64),
            crate::reml_box_i64(options.max_header_bytes as i64),
            crate::reml_box_i64(options.max_body_bytes as i64),
            crate::reml_box_i64(options.read_timeout_ms as i64),
        ])
    }
}

fn decode_serve_shutdown(value: *mut c_void) -> Result<http_server::Shutdown, ServiceError> {
    let field = |index| crate::p50_record_field(value, index, 3).ok_or_else(invalid_shutdown);
    let max_requests = field(0)?;
    let max_requests = if max_requests.is_null() {
        None
    } else {
        Some(
            unsafe { integer(max_requests) }
                .filter(|requests| (1..=MAX_REQUESTS).contains(requests))
                .ok_or_else(invalid_shutdown)?,
        )
    };
    let cancelled = crate::p50_cancellation_from_value(field(1)?)
        .ok_or_else(invalid_shutdown)?
        .shared_flag();
    Ok(http_server::Shutdown {
        max_requests,
        cancelled,
        drain_timeout: drain_timeout(field(2)?)?,
    })
}

fn drain_timeout(value: *mut c_void) -> Result<Duration, ServiceError> {
    unsafe { integer(value) }
        .filter(|millis| (1..=MAX_DRAIN_TIMEOUT_MS).contains(millis))
        .map(|millis| Duration::from_millis(millis as u64))
        .ok_or_else(invalid_shutdown)
}

fn invalid_shutdown() -> ServiceError {
    ServiceError::new(
        ServiceErrorKind::InvalidOptions,
        "profile.service.invalid_shutdown",
        "shutdown requires a cancellation token, a finite drain duration and a valid request limit",
    )
}

#[export_name = "reml_profile_service_http_serve_v2"]
pub extern "C" fn serve_v2(
    server: *mut c_void,
    router: *mut c_void,
    shutdown: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        // 失敗時も、公開署名で受け取った両方の所有値を消費する。
        let server = take_value(server);
        let router = take_value(router);
        let (Some(ServiceAbiValue::Server(server)), Some(ServiceAbiValue::Router(router))) =
            (server, router)
        else {
            return boundary_error();
        };
        let outcome = decode_serve_shutdown(shutdown)
            .and_then(|shutdown| http_server::serve(server, router, shutdown));
        result(outcome, serve_report)
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_service_http_serve_at_v1"]
pub extern "C" fn serve_at_v1(
    address: *mut c_void,
    router: *mut c_void,
    max_requests: *mut c_void,
    drain_timeout_ms: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(ServiceAbiValue::Router(router)) = take_value(router) else {
            return boundary_error();
        };
        let outcome = (|| {
            let invalid_address = |message: &str| {
                ServiceError::new(
                    ServiceErrorKind::InvalidAddress,
                    "profile.service.invalid_address",
                    message,
                )
            };
            let address = crate::net_string_from_value(address)
                .ok_or_else(|| invalid_address("socket address text is missing"))?;
            let address =
                crate::net_address_abi::parse_numeric_socket(&address).map_err(invalid_address)?;
            let max_requests = integer(max_requests)
                .filter(|requests| (1..=MAX_REQUESTS).contains(requests))
                .ok_or_else(invalid_shutdown)?;
            let shutdown = http_server::Shutdown {
                max_requests: Some(max_requests),
                cancelled: Arc::new(AtomicBool::new(false)),
                drain_timeout: drain_timeout(drain_timeout_ms)?,
            };
            let server = listen_socket(address, ServerOptions::SAFE)?;
            http_server::serve(server, router, shutdown)
        })();
        result(outcome, serve_report)
    }))
    .unwrap_or_else(|_| boundary_error())
}

fn serve_report(report: http_server::ServeReport) -> *mut c_void {
    unsafe {
        crate::runtime_owned_record(vec![
            crate::reml_box_i64(report.accepted as i64),
            crate::reml_box_i64(report.served as i64),
            crate::reml_box_i64(report.rejected as i64),
            crate::reml_adt_new(report.reason as i32, std::ptr::null_mut()),
            crate::reml_box_bool(u8::from(report.forced)),
        ])
    }
}

#[export_name = "reml_profile_service_value_release_v1"]
pub extern "C" fn value_release_v1(value: *mut c_void) {
    if !value.is_null() {
        unsafe { crate::dec_ref(value) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    unsafe extern "C" {
        fn reml_closure_new(environment: *mut c_void, code: *mut c_void) -> *mut c_void;
    }

    #[test]
    fn validated_status_outlives_the_borrowed_input() {
        unsafe {
            let input = crate::reml_box_i64(599);
            let validated = response_status_from_int_v1(input);
            crate::dec_ref(input);
            assert!(crate::reml_is_ctor_tag(validated, crate::RESULT_TAG_OK));
            assert_eq!(
                response_status_code(crate::reml_adt_payload(validated)),
                Some(599)
            );
            crate::dec_ref(validated);
        }
    }

    #[test]
    fn invalid_http_serve_options_consume_both_owned_inputs() {
        let server = abi_value(ServiceAbiValue::Server(Server {
            listener: TcpListener::bind("127.0.0.1:0").unwrap(),
            options: ServerOptions::SAFE,
        }));
        let router = router_v1();
        let shutdown = unsafe {
            crate::runtime_owned_record(vec![
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                crate::reml_box_i64(100),
            ])
        };
        let answer = serve_v2(server, router, shutdown);
        assert!(with_value(server, |_| ()).is_none());
        assert!(with_value(router, |_| ()).is_none());
        unsafe {
            assert!(crate::reml_is_ctor_tag(answer, crate::RESULT_TAG_ERR));
            let error = crate::reml_adt_payload(answer);
            let kind = crate::net_field_ptr(error, 0);
            assert!(crate::reml_is_ctor_tag(
                kind,
                ServiceErrorKind::InvalidOptions as i32
            ));
            crate::dec_ref(answer);
            crate::dec_ref(shutdown);
        }
    }

    #[test]
    fn serve_at_rejects_invalid_configuration_and_consumes_the_router() {
        unsafe {
            let valid = crate::runtime_box_string("127.0.0.1:0");
            let invalid = crate::runtime_box_string("localhost:8080");
            let one = crate::reml_box_i64(1);
            let zero = crate::reml_box_i64(0);
            for (address, count, delay, kind) in [
                (invalid, one, one, ServiceErrorKind::InvalidAddress),
                (valid, zero, one, ServiceErrorKind::InvalidOptions),
                (valid, one, zero, ServiceErrorKind::InvalidOptions),
            ] {
                let router = router_v1();
                let answer = serve_at_v1(address, router, count, delay);
                assert!(with_value(router, |_| ()).is_none());
                assert!(crate::reml_is_ctor_tag(answer, crate::RESULT_TAG_ERR));
                let error = crate::reml_adt_payload(answer);
                assert!(crate::reml_is_ctor_tag(
                    crate::net_field_ptr(error, 0),
                    kind as i32
                ));
                crate::dec_ref(answer);
            }
            for value in [valid, invalid, one, zero] {
                crate::dec_ref(value);
            }
        }
    }

    unsafe extern "C" fn health_handler(
        _environment: *mut c_void,
        argc: i64,
        arguments: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        let request = unsafe { *arguments };
        unsafe {
            let url = crate::p50_record_field(request, 1, 4).unwrap();
            let query = crate::net_url_abi::reml_std_net_url_field_v1(url, 3);
            assert_eq!(
                crate::net_string_from_value(query).as_deref(),
                Some("probe=1")
            );
            let name = crate::runtime_box_string("Content-Type");
            let header = http_content::header_v1(request, name);
            assert_eq!(
                crate::net_string_from_value(header).as_deref(),
                Some("text/plain")
            );
            for value in [name, header, query] {
                crate::dec_ref(value);
            }
        }
        let limit = unsafe { crate::reml_box_i64(4) };
        let body = read_body_v1(request, limit);
        assert!(unsafe { crate::reml_is_ctor_tag(body, crate::RESULT_TAG_OK) });
        let second = read_body_v1(request, limit);
        assert!(unsafe { crate::reml_is_ctor_tag(second, crate::RESULT_TAG_ERR) });
        unsafe {
            crate::dec_ref(limit);
            crate::dec_ref(body);
            crate::dec_ref(second);
            crate::reml_result_ok_payload(response(200, b"ok", "text/plain; charset=utf-8"))
        }
    }

    #[test]
    fn read_body_consumes_the_registered_structural_field() {
        unsafe {
            let request = crate::runtime_owned_record(vec![
                crate::net_box_bytes(b"ping"),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ]);
            let schema = b"body\x1fheaders\x1fmethod\x1furl";
            crate::reml_source_metadata_register_record(
                request,
                schema.as_ptr(),
                schema.len() as i64,
            );
            let small_limit = crate::reml_box_i64(3);
            let rejected = read_body_v1(request, small_limit);
            assert!(crate::reml_is_ctor_tag(rejected, crate::RESULT_TAG_ERR));
            let limit = crate::reml_box_i64(4);
            let body = read_body_v1(request, limit);
            assert!(crate::reml_is_ctor_tag(body, crate::RESULT_TAG_OK));
            assert_eq!(
                crate::net_bytes_from_value(crate::reml_adt_payload(body)).unwrap(),
                b"ping"
            );
            let second = read_body_v1(request, limit);
            assert!(crate::reml_is_ctor_tag(second, crate::RESULT_TAG_ERR));
            for value in [second, body, limit, rejected, small_limit, request] {
                crate::dec_ref(value);
            }
        }
    }

    #[test]
    fn service_options_and_route_patterns_enforce_hard_limits() {
        assert!(ServerOptions {
            max_connections: 1,
            max_header_bytes: 1,
            max_body_bytes: 1,
            read_timeout_ms: 1
        }
        .validate()
        .is_ok());
        assert!(ServerOptions {
            max_connections: 0,
            max_header_bytes: 1,
            max_body_bytes: 1,
            read_timeout_ms: 1
        }
        .validate()
        .is_err());
        assert!(validate_pattern("/health").is_ok());
        assert!(validate_pattern("health").is_err());
    }

    #[test]
    fn opaque_service_owner_is_released_once() {
        let baseline = LIVE_VALUES.load(Ordering::Relaxed);
        let owner = abi_value(ServiceAbiValue::Router(Router::default()));
        assert_eq!(LIVE_VALUES.load(Ordering::Relaxed), baseline + 1);
        value_release_v1(owner);
        assert_eq!(LIVE_VALUES.load(Ordering::Relaxed), baseline);
    }

    #[test]
    fn route_list_rejects_duplicate_paths_and_releases_entries() {
        unsafe {
            let baseline = LIVE_VALUES.load(Ordering::Relaxed);
            let path = crate::runtime_box_string("/health");
            let handler = reml_closure_new(std::ptr::null_mut(), health_handler as *mut c_void);
            let entry = get_v1(path, handler);
            let entries = crate::runtime_build_ptr_list_payload(&[entry, entry]);
            crate::dec_ref(path);
            crate::dec_ref(entry);
            let result = routes_v1(entries);
            assert!(crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR));
            let error = crate::reml_adt_payload(result);
            let message = crate::p50_record_field(error, 2, 3).unwrap();
            assert_eq!(
                crate::net_string_from_value(message).as_deref(),
                Some("route[1]: route already exists: GET /health")
            );
            crate::dec_ref(result);
            crate::dec_ref(entries);
            assert_eq!(LIVE_VALUES.load(Ordering::Relaxed), baseline);
        }
    }

    #[test]
    fn response_headers_preserve_custom_fields_and_reject_ambiguous_or_invalid_values() {
        unsafe {
            for (headers, valid) in [
                (vec![("X-Probe", "ok"), ("Content-Length", "999")], true),
                (vec![("X-Probe", "first"), ("x-probe", "duplicate")], false),
                (vec![("X-Probe", "invalid\r\n")], false),
            ] {
                let mut map = crate::Map_u002Eempty_map();
                for (name, value) in headers {
                    map = crate::runtime_map_insert_owned_local(
                        map,
                        crate::runtime_box_string(name),
                        crate::runtime_box_string(value),
                    );
                }
                let response = crate::runtime_owned_record(vec![
                    crate::reml_box_i64(200),
                    map,
                    crate::net_box_bytes(b""),
                ]);
                let mut head = String::new();
                let result = append_response_headers(&mut head, response);
                crate::dec_ref(response);
                assert_eq!(result.is_ok(), valid);
                if valid {
                    assert_eq!(head, "X-Probe: ok\r\n\r\n");
                }
            }
        }
    }

    #[test]
    fn bounded_http_request_dispatches_to_exact_route() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (accepted, wait_for_accept) = std::sync::mpsc::channel();
        let client = std::thread::spawn(move || {
            let mut stream = TcpStream::connect(address).unwrap();
            wait_for_accept.recv().unwrap();
            std::thread::sleep(Duration::from_millis(30));
            stream
                .write_all(b"POST /health?probe=1 HTTP/1.1\r\nContent-Type:\ttext/plain \r\nContent-Length: 4\r\n\r\nping")
                .unwrap();
            let mut response = Vec::new();
            stream.read_to_end(&mut response).unwrap();
            response
        });
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_nonblocking(true).unwrap();
        let handler =
            unsafe { reml_closure_new(std::ptr::null_mut(), health_handler as *mut c_void) };
        let mut router = Router::default();
        router
            .routes
            .insert((1, "/health".into()), Route { handler });
        accepted.send(()).unwrap();
        let served = dispatch_connection(
            &mut stream,
            ServerOptions {
                max_connections: 1,
                max_header_bytes: 1024,
                max_body_bytes: 1024,
                read_timeout_ms: 1000,
            },
            &router,
        )
        .unwrap();
        drop(stream);
        assert!(served);
        let response = client.join().unwrap();
        assert!(response.starts_with(b"HTTP/1.1 200 OK\r\n"));
        assert!(std::str::from_utf8(&response)
            .unwrap()
            .contains("\r\ncontent-type: text/plain; charset=utf-8\r\n"));
        assert!(response.ends_with(b"\r\n\r\nok"));
    }
}
