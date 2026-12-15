//! Deterministic in-process provider for `reml-profile-web`.
//!
//! Uses only the supplied controller, response body, and structured clone inputs,
//! subject to finite limits and without ambient browser privileges.

use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;

use reml_mir::CapabilityStage;
use reml_contracts::stdlib::v3::WEB_FETCH_CAPABILITY;

use crate::abi::{
    into_abi_handle, release_abi_handle, take_abi_handle, with_abi_handle_ref, AbiHandleKind,
};
use crate::parse::ffi::reml_string_t;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum WebErrorKind {
    Aborted = 0,
    LimitExceeded = 1,
    InvalidValue = 2,
    BodyConsumed = 3,
    ProviderFailure = 4,
    CapabilityDenied = 5,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebError {
    pub kind: WebErrorKind,
    pub message: &'static str,
}

impl WebError {
    fn new(kind: WebErrorKind) -> Self {
        let message = match kind {
            WebErrorKind::Aborted => "profile.web.aborted",
            WebErrorKind::LimitExceeded => "profile.web.limit_exceeded",
            WebErrorKind::InvalidValue => "profile.web.invalid_value",
            WebErrorKind::BodyConsumed => "profile.web.body_consumed",
            WebErrorKind::ProviderFailure => "profile.web.provider_failure",
            WebErrorKind::CapabilityDenied => "profile.web.capability_denied: web",
        };
        Self { kind, message }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CloneLimits {
    max_depth: usize,
    max_bytes: usize,
    max_items: usize,
}

impl CloneLimits {
    pub fn new(max_depth: usize, max_bytes: usize, max_items: usize) -> Result<Self, WebError> {
        if max_depth == 0 || max_bytes == 0 || max_items == 0 {
            return Err(WebError::new(WebErrorKind::LimitExceeded));
        }
        Ok(Self {
            max_depth,
            max_bytes,
            max_items,
        })
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct AbortController {
    aborted: bool,
    reason: String,
}

#[derive(Debug, PartialEq, Eq)]
struct RemlValueOwner(usize);

impl Drop for RemlValueOwner {
    fn drop(&mut self) {
        unsafe { crate::dec_ref(self.0 as *mut c_void) };
    }
}

const WEB_RESPONSE_MAGIC: u64 = 0x5245_4d4c_5752_4553;
const WEB_STORAGE_MAGIC: u64 = 0x5245_4d4c_5753_544f;
const STORAGE_KEY_LIMIT: usize = 256;
const STORAGE_ENTRY_LIMIT: usize = 64;
const STORAGE_TOTAL_BYTES_LIMIT: usize = 1_048_576;
const STORAGE_CLONE_DEPTH_LIMIT: usize = 64;
const STORAGE_CLONE_ITEM_LIMIT: usize = 4096;

#[derive(Debug)]
pub struct WebResponse {
    magic: u64,
    body: Mutex<Option<RemlValueOwner>>,
}

#[derive(Debug, Default)]
struct WebStorageInner {
    entries: HashMap<String, RemlValueOwner>,
    entry_bytes: HashMap<String, usize>,
    total_bytes: usize,
}

#[derive(Debug)]
pub struct WebStorage {
    magic: u64,
    namespace: String,
    inner: Mutex<WebStorageInner>,
}

#[allow(
    dead_code,
    reason = "opaque profile ABI payload is decoded by the provider consumer"
)]
#[derive(Debug)]
enum ProfileWebAbiValue {
    AbortController(AbortController),
    CloneLimits(CloneLimits),
}

extern "C" fn release_web_response(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut WebResponse) });
    }
}

extern "C" fn release_web_storage(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut WebStorage) });
    }
}

fn web_response_value(body: *mut c_void) -> *mut c_void {
    let payload = Box::into_raw(Box::new(WebResponse {
        magic: WEB_RESPONSE_MAGIC,
        body: Mutex::new(Some(RemlValueOwner(body as usize))),
    })) as *mut c_void;
    let state =
        unsafe { crate::reml_foreign_owner_new(payload, release_web_response as *mut c_void) };
    if state.is_null() {
        release_web_response(payload);
        return std::ptr::null_mut();
    }
    let mut fields = [state];
    let response = unsafe { crate::reml_record_from(1, fields.as_mut_ptr()) };
    unsafe { crate::dec_ref(state) };
    response
}

unsafe fn response_from_value(value: *mut c_void) -> Option<&'static WebResponse> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_RECORD {
        return None;
    }
    let record = unsafe { &*(value as *const crate::RemlRecord) };
    if record.field_count != 1 || record.values.is_null() {
        return None;
    }
    let owner = unsafe { *record.values };
    if owner.is_null()
        || unsafe { crate::reml_get_type_tag(owner) } != crate::REML_TAG_FOREIGN_OWNER
    {
        return None;
    }
    let payload = unsafe { crate::reml_foreign_owner_payload(owner) } as *const WebResponse;
    (!payload.is_null() && unsafe { (*payload).magic } == WEB_RESPONSE_MAGIC)
        .then(|| unsafe { &*payload })
}

fn web_storage_value(namespace: String) -> *mut c_void {
    let payload = Box::into_raw(Box::new(WebStorage {
        magic: WEB_STORAGE_MAGIC,
        namespace,
        inner: Mutex::new(WebStorageInner::default()),
    })) as *mut c_void;
    let owner =
        unsafe { crate::reml_foreign_owner_new(payload, release_web_storage as *mut c_void) };
    if owner.is_null() {
        release_web_storage(payload);
    }
    owner
}

unsafe fn storage_from_value(value: *mut c_void) -> Option<&'static WebStorage> {
    if value.is_null()
        || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_FOREIGN_OWNER
    {
        return None;
    }
    let payload = unsafe { crate::reml_foreign_owner_payload(value) } as *const WebStorage;
    (!payload.is_null() && unsafe { (*payload).magic } == WEB_STORAGE_MAGIC)
        .then(|| unsafe { &*payload })
}

fn abi_value(value: ProfileWebAbiValue) -> *mut c_void {
    into_abi_handle(AbiHandleKind::ProfileWebValue, value)
}

unsafe fn with_value_ref<R>(
    pointer: *mut c_void,
    operation: impl FnOnce(&ProfileWebAbiValue) -> R,
) -> Option<R> {
    unsafe { with_abi_handle_ref(pointer, AbiHandleKind::ProfileWebValue, operation).ok() }
}

unsafe fn take_value(pointer: *mut c_void) -> Option<ProfileWebAbiValue> {
    unsafe { take_abi_handle(pointer, AbiHandleKind::ProfileWebValue).ok() }
}

unsafe fn decode_text(value: reml_string_t) -> Option<String> {
    if value.length < 0 || (value.data.is_null() && value.length != 0) {
        return None;
    }
    let length = usize::try_from(value.length).ok()?;
    let bytes = if length == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(value.data, length) }
    };
    std::str::from_utf8(bytes).ok().map(str::to_string)
}

unsafe fn decode_clone_limits(value: *mut c_void) -> Option<CloneLimits> {
    if let Some(limits) = (unsafe {
        with_value_ref(value, |value| match value {
            ProfileWebAbiValue::CloneLimits(limits) => Some(*limits),
            _ => None,
        })
    })
    .flatten()
    {
        return Some(limits);
    }
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_RECORD {
        return None;
    }
    let record = unsafe { &*(value as *const crate::RemlRecord) };
    if record.field_count != 3 || record.values.is_null() {
        return None;
    }
    let mut decoded = [0usize; 3];
    for (index, slot) in decoded.iter_mut().enumerate() {
        let field = unsafe { *record.values.add(index) };
        if field.is_null() || unsafe { crate::reml_get_type_tag(field) } != crate::REML_TAG_INT {
            return None;
        }
        *slot = usize::try_from(unsafe { crate::reml_unbox_i64(field) }).ok()?;
    }
    // Reml records order physical field slots by Unicode field name.
    // CloneLimits carries max_bytes, max_depth, and max_items in that order.
    CloneLimits::new(decoded[1], decoded[0], decoded[2]).ok()
}

#[derive(Default)]
struct CloneBudget {
    bytes: usize,
    items: usize,
}

unsafe fn clone_reml_value(
    value: *mut c_void,
    limits: CloneLimits,
    depth: usize,
    budget: &mut CloneBudget,
) -> Result<*mut c_void, WebError> {
    if value.is_null() {
        return Err(WebError::new(WebErrorKind::InvalidValue));
    }
    if depth > limits.max_depth {
        return Err(WebError::new(WebErrorKind::LimitExceeded));
    }
    budget.items = budget.items.saturating_add(1);
    if budget.items > limits.max_items {
        return Err(WebError::new(WebErrorKind::LimitExceeded));
    }
    let add_bytes = |budget: &mut CloneBudget, amount: usize| -> Result<(), WebError> {
        budget.bytes = budget.bytes.saturating_add(amount);
        if budget.bytes > limits.max_bytes {
            Err(WebError::new(WebErrorKind::LimitExceeded))
        } else {
            Ok(())
        }
    };
    let tag = unsafe { crate::reml_get_type_tag(value) };
    match tag {
        crate::REML_TAG_INT => {
            add_bytes(budget, 8)?;
            Ok(unsafe { crate::reml_box_i64(crate::reml_unbox_i64(value)) })
        }
        crate::REML_TAG_FLOAT => {
            add_bytes(budget, 8)?;
            Ok(unsafe { crate::reml_box_float(crate::reml_unbox_float(value)) })
        }
        crate::REML_TAG_BOOL => {
            add_bytes(budget, 1)?;
            Ok(unsafe { crate::reml_box_bool(crate::reml_unbox_bool(value) as u8) })
        }
        crate::REML_TAG_CHAR => {
            add_bytes(budget, 4)?;
            Ok(unsafe { crate::reml_box_char(crate::reml_unbox_char(value)) })
        }
        crate::REML_TAG_STRING => {
            let text = unsafe { crate::reml_unbox_string(value) };
            let length = usize::try_from(text.length)
                .map_err(|_| WebError::new(WebErrorKind::InvalidValue))?;
            add_bytes(budget, length)?;
            Ok(unsafe { crate::reml_box_string(text) })
        }
        crate::REML_TAG_ARRAY | crate::REML_TAG_RECORD | crate::REML_TAG_TUPLE => {
            let fields = if tag == crate::REML_TAG_ARRAY {
                unsafe { crate::runtime_collect_ptr_list(value) }
            } else {
                let record = unsafe { &*(value as *const crate::RemlRecord) };
                if record.field_count < 0 || (record.values.is_null() && record.field_count != 0) {
                    return Err(WebError::new(WebErrorKind::InvalidValue));
                }
                (0..usize::try_from(record.field_count).unwrap_or(usize::MAX))
                    .map(|index| unsafe { *record.values.add(index) })
                    .collect()
            };
            let mut cloned = Vec::with_capacity(fields.len());
            for field in fields {
                match unsafe { clone_reml_value(field, limits, depth + 1, budget) } {
                    Ok(value) => cloned.push(value),
                    Err(error) => {
                        for value in cloned {
                            unsafe { crate::dec_ref(value) };
                        }
                        return Err(error);
                    }
                }
            }
            let result = if tag == crate::REML_TAG_ARRAY {
                unsafe { crate::reml_array_from(cloned.len() as i64, cloned.as_mut_ptr()) }
            } else if tag == crate::REML_TAG_RECORD {
                unsafe { crate::reml_record_from(cloned.len() as i64, cloned.as_mut_ptr()) }
            } else {
                unsafe { crate::reml_tuple_from(cloned.len() as i64, cloned.as_mut_ptr()) }
            };
            for value in cloned {
                unsafe { crate::dec_ref(value) };
            }
            Ok(result)
        }
        _ => Err(WebError::new(WebErrorKind::InvalidValue)),
    }
}

unsafe fn web_error_value(error: WebError) -> *mut c_void {
    const SCHEMA: &[u8] = b"kind\x1fmessage";
    let kind = unsafe { crate::reml_adt_new(error.kind as i32, std::ptr::null_mut()) };
    let message = unsafe { crate::runtime_box_string(error.message) };
    let mut fields = [kind, message];
    let record = unsafe { crate::reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        crate::reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        crate::dec_ref(kind);
        crate::dec_ref(message);
    }
    record
}

unsafe fn clone_result(result: Result<*mut c_void, WebError>) -> *mut c_void {
    match result {
        Ok(value) => unsafe { crate::reml_result_ok_payload(value) },
        Err(error) => unsafe { crate::reml_result_err_payload(web_error_value(error)) },
    }
}

unsafe fn record_fields(value: *mut c_void, expected: usize) -> Option<&'static [*mut c_void]> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_RECORD {
        return None;
    }
    let record = unsafe { &*(value as *const crate::RemlRecord) };
    if record.field_count != expected as i64 || (record.values.is_null() && expected != 0) {
        return None;
    }
    Some(unsafe { std::slice::from_raw_parts(record.values, expected) })
}

unsafe fn positive_int(value: *mut c_void) -> Option<usize> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_INT {
        return None;
    }
    usize::try_from(unsafe { crate::reml_unbox_i64(value) })
        .ok()
        .filter(|value| *value > 0)
}

unsafe fn option_value(value: *mut c_void) -> Option<Option<*mut c_void>> {
    if value.is_null() || unsafe { crate::reml_is_ctor_tag(value, 0) } {
        Some(None)
    } else if unsafe { crate::reml_is_ctor_tag(value, 1) } {
        let payload = unsafe { crate::reml_adt_payload(value) };
        (!payload.is_null()).then_some(Some(payload))
    } else {
        None
    }
}

unsafe fn option_some(value: *mut c_void) -> *mut c_void {
    let option = unsafe { crate::reml_adt_new(1, value) };
    unsafe { crate::dec_ref(value) };
    option
}

unsafe fn option_none() -> *mut c_void {
    unsafe { crate::reml_adt_new(0, std::ptr::null_mut()) }
}

fn resolve_url_reference(base: &str, reference: &str) -> Option<String> {
    if reference.contains("://") {
        return Some(reference.to_string());
    }
    let scheme_end = base.find("://")? + 3;
    let authority_end = base[scheme_end..]
        .find('/')
        .map(|offset| scheme_end + offset)
        .unwrap_or(base.len());
    if reference.starts_with('/') {
        return Some(format!("{}{}", &base[..authority_end], reference));
    }
    let base_without_suffix = base.split(['?', '#']).next().unwrap_or(base);
    let directory_end = base_without_suffix
        .rfind('/')
        .filter(|index| *index >= authority_end)
        .map(|index| index + 1)
        .unwrap_or_else(|| base_without_suffix.len());
    Some(format!(
        "{}{}",
        &base_without_suffix[..directory_end],
        reference
    ))
}

#[no_mangle]
pub extern "C" fn reml_profile_web_abort_controller_v1() -> *mut c_void {
    abi_value(ProfileWebAbiValue::AbortController(
        AbortController::default(),
    ))
}

#[no_mangle]
pub extern "C" fn reml_profile_web_response_bytes_v1(body: reml_string_t) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        if decode_text(body).is_none() {
            return std::ptr::null_mut();
        }
        let body = crate::reml_box_string(body);
        web_response_value(body)
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "C" fn reml_profile_web_clone_limits_v1(
    max_depth: u64,
    max_bytes: u64,
    max_items: u64,
) -> *mut c_void {
    let limits = usize::try_from(max_depth)
        .ok()
        .zip(usize::try_from(max_bytes).ok())
        .zip(usize::try_from(max_items).ok())
        .and_then(|((depth, bytes), items)| CloneLimits::new(depth, bytes, items).ok());
    limits.map_or(std::ptr::null_mut(), |limits| {
        abi_value(ProfileWebAbiValue::CloneLimits(limits))
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_web_abort_v1(
    controller: *mut c_void,
    reason: reml_string_t,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(ProfileWebAbiValue::AbortController(mut controller)) = take_value(controller)
        else {
            return std::ptr::null_mut();
        };
        let Some(reason) = decode_text(reason) else {
            return std::ptr::null_mut();
        };
        controller.aborted = true;
        controller.reason = reason;
        std::ptr::null_mut()
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "C" fn reml_profile_web_body_stream_v1(response: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(response_state) = response_from_value(response) else {
            if !response.is_null() {
                crate::dec_ref(response);
            }
            return std::ptr::null_mut();
        };
        let body = response_state
            .body
            .lock()
            .expect("profile web response poisoned")
            .take();
        crate::dec_ref(response);
        let Some(body) = body else {
            return std::ptr::null_mut();
        };
        let pointer = body.0;
        std::mem::forget(body);
        crate::concurrency_stream_abi::owned_finite_stream(VecDeque::from([pointer]))
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "C" fn reml_profile_web_clone_v1(
    value: *mut c_void,
    limits: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(limits) = decode_clone_limits(limits) else {
            if !value.is_null() {
                crate::dec_ref(value);
            }
            return clone_result(Err(WebError::new(WebErrorKind::InvalidValue)));
        };
        let cloned = clone_reml_value(value, limits, 1, &mut CloneBudget::default());
        if !value.is_null() {
            crate::dec_ref(value);
        }
        clone_result(cloned)
    }))
    .unwrap_or_else(|_| unsafe { clone_result(Err(WebError::new(WebErrorKind::ProviderFailure))) })
}

#[no_mangle]
pub extern "C" fn reml_profile_web_fetch_v1(
    request: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(request) = record_fields(request, 4) else {
            return clone_result(Err(WebError::new(WebErrorKind::InvalidValue)));
        };
        let Some(options) = record_fields(options, 3) else {
            return clone_result(Err(WebError::new(WebErrorKind::InvalidValue)));
        };
        let Some(body_limit) = positive_int(options[0]) else {
            return clone_result(Err(WebError::new(WebErrorKind::LimitExceeded)));
        };
        if crate::p50_cancellation_requested(options[1]) {
            return clone_result(Err(WebError::new(WebErrorKind::Aborted)));
        }
        let Some(deadline) = crate::p50_deadline_from_value(options[2]) else {
            return clone_result(Err(WebError::new(WebErrorKind::InvalidValue)));
        };
        if std::time::Instant::now() >= deadline.expires_at() {
            return clone_result(Err(WebError::new(WebErrorKind::Aborted)));
        }
        if request[2].is_null() || request[3].is_null() {
            return clone_result(Err(WebError::new(WebErrorKind::InvalidValue)));
        }
        let limits = CloneLimits::new(
            STORAGE_CLONE_DEPTH_LIMIT,
            body_limit,
            STORAGE_CLONE_ITEM_LIMIT,
        )
        .expect("positive bounded fetch limits");
        let cloned = clone_reml_value(request[0], limits, 1, &mut CloneBudget::default());
        clone_result(cloned.map(web_response_value))
    }))
    .unwrap_or_else(|_| unsafe { clone_result(Err(WebError::new(WebErrorKind::ProviderFailure))) })
}

#[no_mangle]
pub extern "C" fn reml_profile_web_fetch_v2(
    request: *mut c_void,
    options: *mut c_void,
    launch_id: u64,
) -> *mut c_void {
    use crate::launch_capability_abi::{native_launch_grant, record_native_capability_check};

    catch_unwind(AssertUnwindSafe(|| {
        let required = CapabilityStage::Experimental;
        let actual = native_launch_grant(launch_id, WEB_FETCH_CAPABILITY).flatten();
        let granted = actual.is_some_and(|stage| stage >= required);
        record_native_capability_check(
            WEB_FETCH_CAPABILITY,
            required.as_str(),
            actual.map(CapabilityStage::as_str),
            "native-launch",
            (!granted).then_some("execution.capability.denied"),
        );
        if !granted {
            return unsafe { clone_result(Err(WebError::new(WebErrorKind::CapabilityDenied))) };
        }
        reml_profile_web_fetch_v1(request, options)
    }))
    .unwrap_or_else(|_| unsafe { clone_result(Err(WebError::new(WebErrorKind::ProviderFailure))) })
}

#[no_mangle]
pub extern "C" fn reml_profile_web_storage_v1(namespace: reml_string_t) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(namespace) = decode_text(namespace).filter(|value| !value.is_empty()) else {
            return clone_result(Err(WebError::new(WebErrorKind::InvalidValue)));
        };
        clone_result(Ok(web_storage_value(namespace)))
    }))
    .unwrap_or_else(|_| unsafe { clone_result(Err(WebError::new(WebErrorKind::ProviderFailure))) })
}

#[no_mangle]
pub extern "C" fn reml_profile_web_store_v1(
    storage: *mut c_void,
    key: reml_string_t,
    value: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(storage) = storage_from_value(storage) else {
            return clone_result(Err(WebError::new(WebErrorKind::InvalidValue)));
        };
        if storage.namespace.is_empty() {
            return clone_result(Err(WebError::new(WebErrorKind::InvalidValue)));
        }
        let Some(key) =
            decode_text(key).filter(|value| !value.is_empty() && value.len() <= STORAGE_KEY_LIMIT)
        else {
            return clone_result(Err(WebError::new(WebErrorKind::LimitExceeded)));
        };
        let limits = CloneLimits::new(
            STORAGE_CLONE_DEPTH_LIMIT,
            STORAGE_TOTAL_BYTES_LIMIT,
            STORAGE_CLONE_ITEM_LIMIT,
        )
        .expect("positive storage limits");
        let mut budget = CloneBudget::default();
        let cloned = match clone_reml_value(value, limits, 1, &mut budget) {
            Ok(value) => RemlValueOwner(value as usize),
            Err(error) => return clone_result(Err(error)),
        };
        let mut inner = storage.inner.lock().expect("profile web storage poisoned");
        let replacing = inner.entries.contains_key(&key);
        if !replacing && inner.entries.len() >= STORAGE_ENTRY_LIMIT {
            return clone_result(Err(WebError::new(WebErrorKind::LimitExceeded)));
        }
        let previous_bytes = inner.entry_bytes.get(&key).copied().unwrap_or(0);
        let next_total = inner
            .total_bytes
            .saturating_sub(previous_bytes)
            .saturating_add(budget.bytes);
        if next_total > STORAGE_TOTAL_BYTES_LIMIT {
            return clone_result(Err(WebError::new(WebErrorKind::LimitExceeded)));
        }
        inner.entries.insert(key.clone(), cloned);
        inner.entry_bytes.insert(key, budget.bytes);
        inner.total_bytes = next_total;
        clone_result(Ok(std::ptr::null_mut()))
    }))
    .unwrap_or_else(|_| unsafe { clone_result(Err(WebError::new(WebErrorKind::ProviderFailure))) })
}

#[no_mangle]
pub extern "C" fn reml_profile_web_load_v1(
    storage: *mut c_void,
    key: reml_string_t,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(storage) = storage_from_value(storage) else {
            return clone_result(Err(WebError::new(WebErrorKind::InvalidValue)));
        };
        let Some(key) =
            decode_text(key).filter(|value| !value.is_empty() && value.len() <= STORAGE_KEY_LIMIT)
        else {
            return clone_result(Err(WebError::new(WebErrorKind::LimitExceeded)));
        };
        let inner = storage.inner.lock().expect("profile web storage poisoned");
        let Some(value) = inner.entries.get(&key) else {
            return clone_result(Ok(option_none()));
        };
        let limits = CloneLimits::new(
            STORAGE_CLONE_DEPTH_LIMIT,
            STORAGE_TOTAL_BYTES_LIMIT,
            STORAGE_CLONE_ITEM_LIMIT,
        )
        .expect("positive storage limits");
        let cloned = clone_reml_value(
            value.0 as *mut c_void,
            limits,
            1,
            &mut CloneBudget::default(),
        );
        clone_result(cloned.map(|value| option_some(value)))
    }))
    .unwrap_or_else(|_| unsafe { clone_result(Err(WebError::new(WebErrorKind::ProviderFailure))) })
}

#[no_mangle]
pub extern "C" fn reml_profile_web_parse_url_v1(
    text: reml_string_t,
    base: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(text) = decode_text(text) else {
            return crate::Url_u002Eparse(crate::RuntimeAbiString {
                data: std::ptr::null(),
                length: 0,
            });
        };
        let resolved = match option_value(base) {
            Some(None) => text,
            Some(Some(base)) => {
                let Some(id) = crate::net_url_abi::url_id_from_boxed_value(base) else {
                    return crate::Url_u002Eparse(crate::RuntimeAbiString {
                        data: std::ptr::null(),
                        length: 0,
                    });
                };
                let Some(base) = crate::net_url_abi::load_url_handle(id) else {
                    return crate::Url_u002Eparse(crate::RuntimeAbiString {
                        data: std::ptr::null(),
                        length: 0,
                    });
                };
                resolve_url_reference(&base.canonical_raw(), &text).unwrap_or(text)
            }
            None => {
                return crate::Url_u002Eparse(crate::RuntimeAbiString {
                    data: std::ptr::null(),
                    length: 0,
                });
            }
        };
        crate::Url_u002Eparse(crate::RuntimeAbiString {
            data: resolved.as_ptr().cast(),
            length: resolved.len() as i64,
        })
    }))
    .unwrap_or_else(|_| {
        crate::Url_u002Eparse(crate::RuntimeAbiString {
            data: std::ptr::null(),
            length: 0,
        })
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_web_value_release_v1(value: *mut c_void) {
    if value.is_null() {
        return;
    }
    let tag = unsafe { crate::reml_get_type_tag(value) };
    if matches!(tag, crate::REML_TAG_RECORD | crate::REML_TAG_FOREIGN_OWNER) {
        unsafe { crate::dec_ref(value) };
    } else {
        let _ = release_profile_web_value(value);
    }
}

fn release_profile_web_value(value: *mut c_void) -> bool {
    unsafe { release_abi_handle::<ProfileWebAbiValue>(value, AbiHandleKind::ProfileWebValue) }
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> reml_string_t {
        reml_string_t {
            data: value.as_ptr(),
            length: value.len() as i64,
        }
    }

    fn fetch_request(body_text: &str) -> *mut c_void {
        let body = unsafe { crate::runtime_box_string(body_text) };
        let headers = unsafe { crate::Map_u002Eempty_map() };
        let method = unsafe { crate::runtime_box_string("GET") };
        let url = unsafe { crate::reml_box_i64(1) };
        let mut fields = [body, headers, method, url];
        let request = unsafe { crate::reml_record_from(4, fields.as_mut_ptr()) };
        for field in fields {
            unsafe { crate::dec_ref(field) };
        }
        request
    }

    fn fetch_options(limit: i64, cancelled: bool, after: std::time::Duration) -> *mut c_void {
        let body_limit = unsafe { crate::reml_box_i64(limit) };
        let cancellation = crate::p50_cancellation_owner(std::sync::Arc::new(
            std::sync::atomic::AtomicBool::new(cancelled),
        ));
        let deadline = crate::p50_deadline_owner(after);
        let mut fields = [body_limit, cancellation, deadline];
        let options = unsafe { crate::reml_record_from(3, fields.as_mut_ptr()) };
        for field in fields {
            unsafe { crate::dec_ref(field) };
        }
        options
    }

    fn opened_storage(namespace: &str) -> *mut c_void {
        let opened = reml_profile_web_storage_v1(text(namespace));
        assert!(unsafe { crate::reml_is_ctor_tag(opened, 0) });
        let storage = unsafe { crate::reml_adt_payload(opened) };
        unsafe { crate::inc_ref(storage) };
        unsafe { crate::dec_ref(opened) };
        storage
    }

    #[test]
    fn abort_and_body_stream_consume_their_owners() {
        let controller = reml_profile_web_abort_controller_v1();
        assert!(reml_profile_web_abort_v1(controller, text("cancelled")).is_null());
        assert!(!release_profile_web_value(controller));

        let response = reml_profile_web_response_bytes_v1(text("body"));
        unsafe { crate::inc_ref(response) };
        let stream = reml_profile_web_body_stream_v1(response);
        assert!(!stream.is_null());
        assert!(crate::concurrency_stream_abi::stream_valid(stream));
        unsafe { crate::dec_ref(stream) };
        assert!(reml_profile_web_body_stream_v1(response).is_null());
    }

    #[test]
    fn structured_clone_enforces_limits_and_owns_result() {
        let limits = reml_profile_web_clone_limits_v1(4, 64, 8);
        let value = unsafe { crate::reml_box_i64(42) };
        let cloned = reml_profile_web_clone_v1(value, limits);
        assert!(unsafe { crate::reml_is_ctor_tag(cloned, 0) });
        assert_eq!(
            unsafe { crate::reml_unbox_i64(crate::reml_adt_payload(cloned)) },
            42
        );
        unsafe { crate::dec_ref(cloned) };
        assert!(release_profile_web_value(limits));

        let limits = reml_profile_web_clone_limits_v1(1, 1, 1);
        let value = unsafe { crate::reml_box_i64(7) };
        let failed = reml_profile_web_clone_v1(value, limits);
        assert!(unsafe { crate::reml_is_ctor_tag(failed, 1) });
        unsafe { crate::dec_ref(failed) };
        assert!(release_profile_web_value(limits));
    }

    #[test]
    fn clone_accepts_public_limit_record_and_cleans_partial_aggregate() {
        let mut limit_fields = unsafe {
            [
                crate::reml_box_i64(64),
                crate::reml_box_i64(4),
                crate::reml_box_i64(8),
            ]
        };
        let limits = unsafe {
            crate::reml_record_from(limit_fields.len() as i64, limit_fields.as_mut_ptr())
        };
        for field in limit_fields {
            unsafe { crate::dec_ref(field) };
        }
        let cloned = reml_profile_web_clone_v1(unsafe { crate::reml_box_i64(9) }, limits);
        assert!(unsafe { crate::reml_is_ctor_tag(cloned, 0) });
        assert_eq!(
            unsafe { crate::reml_unbox_i64(crate::reml_adt_payload(cloned)) },
            9
        );
        unsafe { crate::dec_ref(cloned) };
        unsafe { crate::dec_ref(limits) };

        let limits = reml_profile_web_clone_limits_v1(4, 64, 2);
        let mut values = unsafe { [crate::reml_box_i64(1), crate::reml_box_i64(2)] };
        let array = unsafe { crate::reml_array_from(2, values.as_mut_ptr()) };
        for value in values {
            unsafe { crate::dec_ref(value) };
        }
        let failed = reml_profile_web_clone_v1(array, limits);
        assert!(unsafe { crate::reml_is_ctor_tag(failed, 1) });
        unsafe { crate::dec_ref(failed) };
        assert!(release_profile_web_value(limits));
    }

    #[test]
    fn bounded_fetch_returns_one_shot_response_body() {
        let request = fetch_request("fixture");
        let options = fetch_options(64, false, std::time::Duration::from_secs(1));

        let fetched = reml_profile_web_fetch_v1(request, options);
        assert!(unsafe { crate::reml_is_ctor_tag(fetched, 0) });
        let response = unsafe { crate::reml_adt_payload(fetched) };
        unsafe { crate::inc_ref(response) };
        unsafe { crate::dec_ref(fetched) };
        let stream = reml_profile_web_body_stream_v1(response);
        assert!(!stream.is_null());
        unsafe {
            crate::dec_ref(stream);
            crate::dec_ref(request);
            crate::dec_ref(options);
        }
    }

    #[test]
    fn guarded_fetch_checks_the_launch_grant_for_each_call() {
        use crate::launch_capability_abi::{
            reml_capture_launch_capabilities_v1, reml_release_launch_capabilities_v1,
            with_native_launch_capabilities,
        };

        let request = fetch_request("fixture");
        let options = fetch_options(64, false, std::time::Duration::from_secs(1));
        let launch =
            with_native_launch_capabilities(format!("{WEB_FETCH_CAPABILITY}@stable"), || {
                reml_capture_launch_capabilities_v1()
            });
        let allowed = reml_profile_web_fetch_v2(request, options, launch);
        reml_release_launch_capabilities_v1(launch);
        let denied = reml_profile_web_fetch_v2(request, options, launch);
        unsafe {
            assert!(crate::reml_is_ctor_tag(allowed, crate::RESULT_TAG_OK));
            assert!(crate::reml_is_ctor_tag(denied, crate::RESULT_TAG_ERR));
            let error = crate::reml_adt_payload(denied);
            assert!(crate::reml_is_ctor_tag(
                crate::net_field_ptr(error, 0),
                WebErrorKind::CapabilityDenied as i32,
            ));
            for value in [allowed, denied, request, options] {
                crate::dec_ref(value);
            }
        }
    }

    #[test]
    fn fetch_rejects_body_limit_cancellation_and_expired_deadline() {
        for options in [
            fetch_options(1, false, std::time::Duration::from_secs(1)),
            fetch_options(64, true, std::time::Duration::from_secs(1)),
            fetch_options(64, false, std::time::Duration::ZERO),
        ] {
            let request = fetch_request("fixture");
            let rejected = reml_profile_web_fetch_v1(request, options);
            assert!(unsafe { crate::reml_is_ctor_tag(rejected, 1) });
            unsafe {
                crate::dec_ref(rejected);
                crate::dec_ref(request);
                crate::dec_ref(options);
            }
        }
    }

    #[test]
    fn storage_clones_values_and_missing_keys_return_none() {
        let storage = opened_storage("test");

        let value = unsafe { crate::reml_box_i64(42) };
        let stored = reml_profile_web_store_v1(storage, text("answer"), value);
        assert!(unsafe { crate::reml_is_ctor_tag(stored, 0) });
        unsafe {
            crate::dec_ref(stored);
            crate::dec_ref(value);
        }

        let loaded = reml_profile_web_load_v1(storage, text("answer"));
        assert!(unsafe { crate::reml_is_ctor_tag(loaded, 0) });
        let some = unsafe { crate::reml_adt_payload(loaded) };
        assert!(unsafe { crate::reml_is_ctor_tag(some, 1) });
        assert_eq!(
            unsafe { crate::reml_unbox_i64(crate::reml_adt_payload(some)) },
            42
        );
        unsafe { crate::dec_ref(loaded) };

        let missing = reml_profile_web_load_v1(storage, text("missing"));
        assert!(unsafe { crate::reml_is_ctor_tag(missing, 0) });
        assert!(unsafe { crate::reml_is_ctor_tag(crate::reml_adt_payload(missing), 0) });
        unsafe {
            crate::dec_ref(missing);
            crate::dec_ref(storage);
        }
    }

    #[test]
    fn storage_isolates_namespaces_preserves_old_value_and_bounds_entries() {
        let first = opened_storage("first");
        let second = opened_storage("second");
        let original = unsafe { crate::reml_box_i64(7) };
        let stored = reml_profile_web_store_v1(first, text("stable"), original);
        assert!(unsafe { crate::reml_is_ctor_tag(stored, 0) });
        unsafe {
            crate::dec_ref(stored);
            crate::dec_ref(original);
        }

        let oversized_key = "x".repeat(STORAGE_KEY_LIMIT + 1);
        let replacement = unsafe { crate::reml_box_i64(9) };
        let rejected = reml_profile_web_store_v1(first, text(&oversized_key), replacement);
        assert!(unsafe { crate::reml_is_ctor_tag(rejected, 1) });
        unsafe {
            crate::dec_ref(rejected);
            crate::dec_ref(replacement);
        }

        let oversized_value_text = "v".repeat(STORAGE_TOTAL_BYTES_LIMIT + 1);
        let oversized_value = unsafe { crate::runtime_box_string(&oversized_value_text) };
        let rejected = reml_profile_web_store_v1(first, text("stable"), oversized_value);
        assert!(unsafe { crate::reml_is_ctor_tag(rejected, 1) });
        unsafe {
            crate::dec_ref(rejected);
            crate::dec_ref(oversized_value);
        }
        let preserved = reml_profile_web_load_v1(first, text("stable"));
        let preserved_some = unsafe { crate::reml_adt_payload(preserved) };
        assert_eq!(
            unsafe { crate::reml_unbox_i64(crate::reml_adt_payload(preserved_some)) },
            7
        );
        unsafe { crate::dec_ref(preserved) };

        let isolated = reml_profile_web_load_v1(second, text("stable"));
        assert!(unsafe { crate::reml_is_ctor_tag(isolated, 0) });
        assert!(unsafe { crate::reml_is_ctor_tag(crate::reml_adt_payload(isolated), 0) });
        unsafe { crate::dec_ref(isolated) };

        for index in 0..(STORAGE_ENTRY_LIMIT - 1) {
            let key = format!("key-{index}");
            let value = unsafe { crate::reml_box_i64(index as i64) };
            let result = reml_profile_web_store_v1(first, text(&key), value);
            assert!(unsafe { crate::reml_is_ctor_tag(result, 0) }, "{key}");
            unsafe {
                crate::dec_ref(result);
                crate::dec_ref(value);
            }
        }
        let overflow = unsafe { crate::reml_box_i64(99) };
        let rejected = reml_profile_web_store_v1(first, text("overflow"), overflow);
        assert!(unsafe { crate::reml_is_ctor_tag(rejected, 1) });
        unsafe {
            crate::dec_ref(rejected);
            crate::dec_ref(overflow);
            crate::dec_ref(first);
            crate::dec_ref(second);
        }
    }

    #[test]
    fn parse_url_reuses_std_net_url_carrier_and_resolves_base() {
        let none = unsafe { option_none() };
        let base_result = reml_profile_web_parse_url_v1(text("https://example.com/a/b"), none);
        unsafe { crate::dec_ref(none) };
        assert!(unsafe { crate::reml_is_ctor_tag(base_result, 0) });
        let base = unsafe { crate::reml_adt_payload(base_result) };
        let some_base = unsafe { crate::reml_adt_new(1, base) };
        unsafe { crate::dec_ref(base_result) };

        let resolved = reml_profile_web_parse_url_v1(text("c"), some_base);
        assert!(unsafe { crate::reml_is_ctor_tag(resolved, 0) });
        let invalid_base = unsafe { option_none() };
        let invalid = reml_profile_web_parse_url_v1(text("not-an-absolute-url"), invalid_base);
        assert!(unsafe { crate::reml_is_ctor_tag(invalid, 1) });
        unsafe {
            crate::dec_ref(resolved);
            crate::dec_ref(some_base);
            crate::dec_ref(invalid);
            crate::dec_ref(invalid_base);
        }
    }
}
