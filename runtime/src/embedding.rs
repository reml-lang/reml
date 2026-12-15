//! C ABI for embedding the Reml runtime.
//!
//! Receives load and execution requests from the host and records `native.embed.*` audit metadata.
//! Phase 4 provides the initial load and execution scaffolding.

use crate::audit::{AuditEnvelope, AuditEvent};
use crate::native::insert_embed_entrypoint_audit_metadata;
use once_cell::sync::Lazy;
use serde_json::{Map as JsonMap, Value};
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::ptr;
use std::sync::Mutex;
use std::thread::{self, ThreadId};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

/// Expected embedding ABI version.
const EMBED_ABI_VERSION: &str = "0.1.0";
/// Embedding capability name used in audit metadata.
const EMBED_CAPABILITY: &str = "native.embed";

/// Temporary buffer for embedding audit events.
static EMBED_AUDIT_EVENTS: Lazy<Mutex<Vec<AuditEvent>>> = Lazy::new(|| Mutex::new(Vec::new()));

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Result code for the embedding API.
///
/// # Examples
///
/// ```
/// # use reml_runtime::embedding::RemlEmbedStatus;
/// let status = RemlEmbedStatus::Ok;
/// assert_eq!(status as i32, 0);
/// ```
///
/// # Notes
///
/// - Used as the C ABI return value.
/// - Numeric values are fixed for ABI compatibility.
pub enum RemlEmbedStatus {
    /// The operation succeeded.
    Ok = 0,
    /// A runtime error occurred.
    Error = 1,
    /// The ABI version did not match.
    AbiMismatch = 2,
    /// The execution target is unsupported.
    UnsupportedTarget = 3,
    /// An argument is invalid.
    InvalidArgument = 4,
    /// The call came from a thread other than the context's creator.
    WrongThread = 5,
}

#[repr(C)]
/// Context for embedded execution.
///
/// # Examples
///
/// ```
/// # use reml_runtime::embedding::{reml_create_context, reml_dispose_context, RemlEmbedContext, RemlEmbedStatus};
/// # use std::ffi::CString;
/// # use std::ptr;
/// let abi = CString::new("0.1.0").unwrap();
/// let mut ctx: *mut RemlEmbedContext = ptr::null_mut();
/// if unsafe { reml_create_context(abi.as_ptr(), &mut ctx) } == RemlEmbedStatus::Ok {
///     let _ = unsafe { reml_dispose_context(ctx) };
/// }
/// ```
///
/// # Notes
///
/// - `reml_create_context` transfers ownership to the caller.
/// - Release it through `reml_dispose_context`.
/// - The context is thread-affine. Use it from the thread that created it.
pub struct RemlEmbedContext {
    /// ABI version supplied by the caller.
    abi_version: String,
    /// Thread that created the context.
    owner_thread: ThreadId,
    /// Mutable state using interior mutability to preserve Rust aliasing rules when C shares the pointer.
    state: Mutex<RemlEmbedState>,
}

#[derive(Debug, Default)]
struct RemlEmbedState {
    loaded_source: Option<String>,
    last_error: Option<CString>,
}

impl RemlEmbedContext {
    /// Creates an embedding context.
    fn new(abi_version: String) -> Self {
        Self {
            abi_version,
            owner_thread: thread::current().id(),
            state: Mutex::new(RemlEmbedState::default()),
        }
    }

    /// Updates the last error message.
    fn set_error(&self, message: impl AsRef<str>) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.last_error = CString::new(message.as_ref())
            .ok()
            .or_else(|| Some(CString::new("unknown error").unwrap()));
    }

    fn is_owner_thread(&self) -> bool {
        self.owner_thread == thread::current().id()
    }
}

#[no_mangle]
/// Creates an embedding context.
///
/// Validates `abi_version` and creates a context on a supported target.
///
/// # Examples
///
/// ```
/// # use reml_runtime::embedding::{reml_create_context, reml_dispose_context, RemlEmbedContext, RemlEmbedStatus};
/// # use std::ffi::CString;
/// # use std::ptr;
/// let abi = CString::new("0.1.0").unwrap();
/// let mut ctx: *mut RemlEmbedContext = ptr::null_mut();
/// let status = unsafe { reml_create_context(abi.as_ptr(), &mut ctx) };
/// if status == RemlEmbedStatus::Ok {
///     let _ = unsafe { reml_dispose_context(ctx) };
/// }
/// ```
///
/// # Errors
///
/// - Returns [`RemlEmbedStatus::InvalidArgument`] if `abi_version` or `out_context` is invalid.
/// - Returns [`RemlEmbedStatus::AbiMismatch`] if the ABI version differs.
/// - Returns [`RemlEmbedStatus::UnsupportedTarget`] on an unsupported target.
///
/// # Notes
///
/// - The caller owns the created context.
/// - Supply the ABI version as a NUL-terminated UTF-8 string.
/// - Use the returned context only from its creating thread.
///
/// # Safety
///
/// - `abi_version` must be null or point to a valid NUL-terminated C string.
/// - `out_context` must point to writable storage for a `*mut RemlEmbedContext`.
pub unsafe extern "C" fn reml_create_context(
    abi_version: *const c_char,
    out_context: *mut *mut RemlEmbedContext,
) -> RemlEmbedStatus {
    if out_context.is_null() {
        record_embed_audit("reml_create_context", "unknown", None);
        return RemlEmbedStatus::InvalidArgument;
    }

    let abi_version = match read_c_string(abi_version) {
        Some(value) => value,
        None => {
            record_embed_audit("reml_create_context", "unknown", None);
            return RemlEmbedStatus::InvalidArgument;
        }
    };

    if abi_version != EMBED_ABI_VERSION {
        record_embed_audit(
            "reml_create_context",
            &abi_version,
            Some(("native.embed.abi_mismatch", true)),
        );
        return RemlEmbedStatus::AbiMismatch;
    }

    if !is_supported_target() {
        record_embed_audit(
            "reml_create_context",
            &abi_version,
            Some(("native.embed.unsupported_target", true)),
        );
        return RemlEmbedStatus::UnsupportedTarget;
    }

    let context = Box::new(RemlEmbedContext::new(abi_version.clone()));
    unsafe {
        *out_context = Box::into_raw(context);
    }
    record_embed_audit("reml_create_context", &abi_version, None);
    RemlEmbedStatus::Ok
}

#[no_mangle]
/// Loads source code into an embedding context.
///
/// Reads `source` as UTF-8 and stores it in the context.
///
/// # Examples
///
/// ```
/// # use reml_runtime::embedding::{reml_create_context, reml_dispose_context, reml_load_module, RemlEmbedContext, RemlEmbedStatus};
/// # use std::ffi::CString;
/// # use std::ptr;
/// let abi = CString::new("0.1.0").unwrap();
/// let mut ctx: *mut RemlEmbedContext = ptr::null_mut();
/// if unsafe { reml_create_context(abi.as_ptr(), &mut ctx) } == RemlEmbedStatus::Ok {
///     let source = "let x = 1;";
///     let status = unsafe { reml_load_module(ctx, source.as_ptr(), source.len()) };
///     assert_eq!(status, RemlEmbedStatus::Ok);
///     let _ = unsafe { reml_dispose_context(ctx) };
/// }
/// ```
///
/// # Errors
///
/// - Returns [`RemlEmbedStatus::InvalidArgument`] if `context` is invalid or `source` is null or empty.
/// - Returns [`RemlEmbedStatus::Error`] if `source` is invalid UTF-8.
///
/// # Notes
///
/// - Copies `source` into the context, so the source buffer can be released after the call.
/// - Use the context only from its creating thread.
///
/// # Safety
///
/// - `context` must point to a valid [`RemlEmbedContext`].
/// - `source` must be readable for `length` bytes.
pub unsafe extern "C" fn reml_load_module(
    context: *mut RemlEmbedContext,
    source: *const u8,
    length: usize,
) -> RemlEmbedStatus {
    let context = unsafe { context.as_ref() };
    let Some(context) = context else {
        record_embed_audit("reml_load_module", "unknown", None);
        return RemlEmbedStatus::InvalidArgument;
    };
    if !context.is_owner_thread() {
        record_embed_audit(
            "reml_load_module",
            &context.abi_version,
            Some(("native.embed.wrong_thread", true)),
        );
        return RemlEmbedStatus::WrongThread;
    }

    if source.is_null() || length == 0 {
        context.set_error("source が空です");
        record_embed_audit("reml_load_module", &context.abi_version, None);
        return RemlEmbedStatus::InvalidArgument;
    }

    let bytes = unsafe { std::slice::from_raw_parts(source, length) };
    let source = match std::str::from_utf8(bytes) {
        Ok(value) => value.to_string(),
        Err(_) => {
            context.set_error("source が UTF-8 ではありません");
            record_embed_audit("reml_load_module", &context.abi_version, None);
            return RemlEmbedStatus::Error;
        }
    };

    let mut state = context
        .state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    state.loaded_source = Some(source);
    state.last_error = None;
    record_embed_audit("reml_load_module", &context.abi_version, None);
    RemlEmbedStatus::Ok
}

#[no_mangle]
/// Runs the entry point of a loaded module.
///
/// The current implementation provides the execution scaffold and audit record.
///
/// # Examples
///
/// ```
/// # use reml_runtime::embedding::{reml_create_context, reml_dispose_context, reml_load_module, reml_run, RemlEmbedContext, RemlEmbedStatus};
/// # use std::ffi::CString;
/// # use std::ptr;
/// let abi = CString::new("0.1.0").unwrap();
/// let mut ctx: *mut RemlEmbedContext = ptr::null_mut();
/// if unsafe { reml_create_context(abi.as_ptr(), &mut ctx) } == RemlEmbedStatus::Ok {
///     let source = "let x = 1;";
///     let _ = unsafe { reml_load_module(ctx, source.as_ptr(), source.len()) };
///     let status = unsafe { reml_run(ctx, ptr::null()) };
///     assert_eq!(status, RemlEmbedStatus::Ok);
///     let _ = unsafe { reml_dispose_context(ctx) };
/// }
/// ```
///
/// # Errors
///
/// - Returns [`RemlEmbedStatus::InvalidArgument`] if `context` is invalid.
/// - Returns [`RemlEmbedStatus::Error`] if no module is loaded.
///
/// # Notes
///
/// - Defaults to `"main"` when `entrypoint` is null.
/// - Records the execution result as audit metadata.
///
/// # Safety
///
/// - `context` must point to a valid [`RemlEmbedContext`].
/// - `entrypoint` must be null or point to a valid NUL-terminated C string.
pub unsafe extern "C" fn reml_run(
    context: *mut RemlEmbedContext,
    entrypoint: *const c_char,
) -> RemlEmbedStatus {
    let context = unsafe { context.as_ref() };
    let Some(context) = context else {
        record_embed_audit("reml_run", "unknown", None);
        return RemlEmbedStatus::InvalidArgument;
    };
    if !context.is_owner_thread() {
        record_embed_audit(
            "reml_run",
            &context.abi_version,
            Some(("native.embed.wrong_thread", true)),
        );
        return RemlEmbedStatus::WrongThread;
    }

    let entrypoint = read_c_string(entrypoint).unwrap_or_else(|| "main".to_string());
    let mut state = context
        .state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if state.loaded_source.is_none() {
        drop(state);
        context.set_error("module がロードされていません");
        record_embed_audit("reml_run", &context.abi_version, None);
        return RemlEmbedStatus::Error;
    }

    let _ = entrypoint;
    state.last_error = None;
    record_embed_audit("reml_run", &context.abi_version, None);
    RemlEmbedStatus::Ok
}

#[no_mangle]
/// Disposes of an embedding context.
///
/// # Examples
///
/// ```
/// # use reml_runtime::embedding::{reml_create_context, reml_dispose_context, RemlEmbedContext, RemlEmbedStatus};
/// # use std::ffi::CString;
/// # use std::ptr;
/// let abi = CString::new("0.1.0").unwrap();
/// let mut ctx: *mut RemlEmbedContext = ptr::null_mut();
/// if unsafe { reml_create_context(abi.as_ptr(), &mut ctx) } == RemlEmbedStatus::Ok {
///     let status = unsafe { reml_dispose_context(ctx) };
///     assert_eq!(status, RemlEmbedStatus::Ok);
/// }
/// ```
///
/// # Errors
///
/// - Returns [`RemlEmbedStatus::InvalidArgument`] if `context` is null.
///
/// # Notes
///
/// - Disposal invalidates the pointer.
/// - Records disposal as an audit event.
///
/// # Safety
///
/// - `context` must be a live pointer returned by `reml_create_context`.
pub unsafe extern "C" fn reml_dispose_context(context: *mut RemlEmbedContext) -> RemlEmbedStatus {
    if context.is_null() {
        record_embed_audit("reml_dispose_context", "unknown", None);
        return RemlEmbedStatus::InvalidArgument;
    }

    let context_ref = unsafe { &*context };
    if !context_ref.is_owner_thread() {
        record_embed_audit(
            "reml_dispose_context",
            &context_ref.abi_version,
            Some(("native.embed.wrong_thread", true)),
        );
        return RemlEmbedStatus::WrongThread;
    }

    let abi_version = context_ref.abi_version.clone();
    unsafe {
        drop(Box::from_raw(context));
    }
    record_embed_audit("reml_dispose_context", &abi_version, None);
    RemlEmbedStatus::Ok
}

#[no_mangle]
/// Gets the last recorded error message.
///
/// # Examples
///
/// ```
/// # use reml_runtime::embedding::{reml_create_context, reml_dispose_context, reml_last_error, RemlEmbedContext, RemlEmbedStatus};
/// # use std::ffi::CString;
/// # use std::ptr;
/// let abi = CString::new("0.1.0").unwrap();
/// let mut ctx: *mut RemlEmbedContext = ptr::null_mut();
/// if unsafe { reml_create_context(abi.as_ptr(), &mut ctx) } == RemlEmbedStatus::Ok {
///     let ptr = unsafe { reml_last_error(ctx) };
///     assert!(ptr.is_null());
///     let _ = unsafe { reml_dispose_context(ctx) };
/// }
/// ```
///
/// # Notes
///
/// - The returned pointer refers to a string owned by the context.
/// - Updating the error message or disposing of the context invalidates the pointer.
///
/// # Safety
///
/// - `context` must be null or point to a valid [`RemlEmbedContext`].
pub unsafe extern "C" fn reml_last_error(context: *const RemlEmbedContext) -> *const c_char {
    let context = unsafe { context.as_ref() };
    let Some(context) = context else {
        return ptr::null();
    };
    if !context.is_owner_thread() {
        return ptr::null();
    }
    let state = context
        .state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    state
        .last_error
        .as_ref()
        .map(|value| value.as_ptr())
        .unwrap_or(ptr::null())
}

/// Drains the recorded embedding audit events.
///
/// # Examples
///
/// ```
/// # use reml_runtime::embedding::take_embed_audit_events;
/// let events = take_embed_audit_events();
/// let _ = events;
/// ```
///
/// # Notes
///
/// - Clears the internal buffer.
/// - The caller owns the returned events.
pub fn take_embed_audit_events() -> Vec<AuditEvent> {
    let mut events = EMBED_AUDIT_EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let drained = events.clone();
    events.clear();
    drained
}

/// Converts a NUL-terminated C string to a UTF-8 `String`.
fn read_c_string(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    unsafe {
        CStr::from_ptr(ptr)
            .to_str()
            .ok()
            .map(|value| value.to_string())
    }
}

/// Checks whether the target supports the embedding API.
fn is_supported_target() -> bool {
    if let Ok(value) = std::env::var("REML_EMBED_FORCE_UNSUPPORTED") {
        if value == "1" || value.eq_ignore_ascii_case("true") {
            return false;
        }
    }
    matches!(std::env::consts::OS, "macos" | "linux" | "windows")
}

/// Records an embedding API audit event.
fn record_embed_audit(entrypoint: &str, abi_version: &str, marker: Option<(&str, bool)>) {
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    let mut envelope =
        AuditEnvelope::from_parts(JsonMap::new(), None, None, Some(EMBED_CAPABILITY.into()));
    insert_embed_entrypoint_audit_metadata(&mut envelope, entrypoint, abi_version);
    if let Some((key, value)) = marker {
        envelope
            .metadata
            .insert(key.to_string(), Value::Bool(value));
    }
    let event = AuditEvent::new(timestamp, envelope);
    let mut events = EMBED_AUDIT_EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    events.push(event);
}

#[cfg(test)]
mod cycle4_thread_tests {
    use super::*;

    #[test]
    fn embedding_context_rejects_access_from_other_threads() {
        let abi = CString::new(EMBED_ABI_VERSION).unwrap();
        let mut context = ptr::null_mut();
        assert_eq!(
            unsafe { reml_create_context(abi.as_ptr(), &mut context) },
            RemlEmbedStatus::Ok
        );
        let address = context as usize;
        let status = std::thread::spawn(move || {
            let source = b"let x = 1;";
            unsafe {
                reml_load_module(
                    address as *mut RemlEmbedContext,
                    source.as_ptr(),
                    source.len(),
                )
            }
        })
        .join()
        .unwrap();
        assert_eq!(status, RemlEmbedStatus::WrongThread);
        assert_eq!(
            unsafe { reml_dispose_context(context) },
            RemlEmbedStatus::Ok
        );
    }
}
