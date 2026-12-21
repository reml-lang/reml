//! FFI facade for accessing the Reml runtime from Rust.
//!
//! The public API gathers Rust re-exports for `std.system.runtime`, `std.system.audit`,
//! `std.errors.diagnostic`, and `std.concurrency.*`. C symbols and low-level bridge
//! names stay internal to the implementation.
//! The `prelude` module is the canonical facade.
use crate::ffi_contract::{
    check_contract, emit_contract_violation, maybe_log_stage_mismatch, ContractViolation,
};
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    ffi::CStr,
    fmt::{self, Display},
    mem,
    os::raw::{c_char, c_void},
    ptr::NonNull,
};

// Windows では Rust runtime の定義をリンクに含める。
#[cfg(all(windows, feature = "link_runtime"))]
use reml_runtime as _;

mod audit;
mod capability;
mod capability_handle;
mod capability_metadata;
#[cfg(feature = "prelude")]
pub use reml_runtime_core::collections;
#[cfg(feature = "prelude")]
pub mod collections_metrics;
#[cfg(feature = "runtime_support")]
pub use reml_runtime::{dsl, io, lsp, parse, path, platform};
#[cfg(feature = "prelude")]
pub use reml_runtime_core::config;
#[cfg(feature = "prelude")]
pub use reml_runtime_core::data;
#[cfg(feature = "prelude")]
#[path = "prelude/facade.rs"]
pub mod prelude;
#[cfg(feature = "runtime_support")]
pub use reml_runtime::{run_config, system, test};
pub mod stage {
    //! Re-exports stage identifiers and requirement types.

    pub use reml_runtime_core::stage::{StageId, StageParseError, StageRequirement};
}
#[cfg(all(feature = "prelude", feature = "runtime_support"))]
pub mod text {
    pub use reml_runtime::text::*;
}
#[cfg(all(feature = "prelude", not(feature = "runtime_support")))]
pub mod text {
    use serde_json::{Map, Value};

    /// Audit metadata hook. Does nothing without `runtime_support`.
    pub fn take_text_audit_metadata() -> Option<Map<String, Value>> {
        None
    }
}
mod env;
mod ffi_contract;
#[cfg(feature = "prelude")]
mod handles;
mod manifest_contract;
mod registry;
#[cfg(feature = "runtime_support")]
pub use reml_runtime::runtime;
#[cfg(feature = "runtime_support")]
mod runtime_audit_support {
    pub use reml_runtime::audit::*;
}
#[cfg(feature = "runtime_support")]
mod runtime_capability_support {
    pub use reml_runtime::capability::*;

    pub mod contract {
        #[allow(unused_imports)]
        pub use reml_runtime::capability::contract::*;
    }

    pub mod registry {
        #[allow(unused_imports)]
        pub use reml_runtime::capability::registry::*;
    }
}
mod security;

#[cfg(feature = "runtime_support")]
pub use audit::{
    missing_plugin_permissive_audit_fields, AuditEvent, AuditEventKind,
    PLUGIN_PERMISSIVE_AUDIT_REQUIRED_KEYS,
};
/// Main types for `std.system.audit`.
pub use audit::{AuditContext, AuditEntry, AuditEnvelope, AuditError, AuditSink};
pub use capability_handle::{
    AsyncRuntimeCapability, AuditCapability, CapabilityHandle, GcCapability, IoCapability,
    MetricsCapability, PluginCapability, SecurityCapability,
};
#[cfg(not(feature = "runtime_support"))]
pub use capability_metadata::{CapabilityDescriptor, CapabilityId, CapabilityProvider};
pub use env::{
    get_env, remove_env, set_env, EnvAdapterError, EnvContext as RuntimeEnvContext, EnvError,
    PlatformSnapshot,
};
#[cfg(feature = "prelude")]
pub use handles::{register_ref_capability, register_table_csv_capability, RefHandle};
pub use manifest_contract::{
    CapabilityContractSpan, CapabilityRequirement, CapabilityRequirementSet,
};
/// Helper types shared by the runtime bridge and registry.
pub use registry::{
    BridgeIntent, BridgeStageTraceStep, CapabilityError, CapabilityRegistry, RuntimeBridgeRegistry,
    RuntimeBridgeStreamSignal,
};
pub use reml_runtime_core::stage::{StageId, StageParseError, StageRequirement};
#[cfg(feature = "runtime_support")]
pub use runtime_capability_support::{CapabilityDescriptor, CapabilityId, CapabilityProvider};
pub use security::{CallOptions, SecurityError, SecurityPolicy};

/// Reml runtime string representation (`{ ptr, i64 }`).
#[repr(C)]
#[derive(Copy, Clone)]
pub struct ReMlString {
    /// Pointer to UTF-8 data.
    pub data: *const c_char,
    /// Length in bytes.
    pub length: i64,
}

impl ReMlString {
    /// Returns the raw bytes, checking for a null pointer.
    ///
    /// # Safety
    ///
    /// - `data` must point to a valid region of at least `length` bytes.
    /// - The memory at `data` must remain allocated for the duration of the call.
    /// - `length` must be nonnegative.
    pub unsafe fn as_bytes(&self) -> Option<&[u8]> {
        if self.data.is_null() {
            return None;
        }
        if self.length < 0 {
            return None;
        }
        Some(std::slice::from_raw_parts(
            self.data as *const u8,
            self.length as usize,
        ))
    }

    /// Interprets the bytes as UTF-8.
    ///
    /// # Safety
    ///
    /// - The safety requirements of [`ReMlString::as_bytes`] must hold.
    /// - The bytes at `data..data+length` must be valid UTF-8.
    pub unsafe fn as_str(&self) -> Option<&str> {
        self.as_bytes()
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
    }
}

/// Capability bridge status for audit logging.
#[repr(i32)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BridgeStatus {
    /// Successful completion.
    Ok = 0,
    /// Borrowed return.
    Borrowed = 1,
    /// Transferred return.
    Transferred = 2,
    /// Other failure.
    Failure = 100,
}

impl BridgeStatus {
    /// Returns the string representation for audit logs.
    pub fn as_str(&self) -> &'static str {
        match self {
            BridgeStatus::Ok => "ok",
            BridgeStatus::Borrowed => "borrowed",
            BridgeStatus::Transferred => "transferred",
            BridgeStatus::Failure => "failure",
        }
    }
}

/// Snapshot of native FFI bridge metrics.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct BridgeMetricsSnapshot {
    /// Total calls.
    pub total_calls: u64,
    /// Calls recorded as successful.
    pub success_calls: u64,
    /// Non-null results returned by borrow.
    pub borrowed_results: u64,
    /// Non-null results returned by transfer of ownership.
    pub transferred_results: u64,
    /// Null results.
    pub null_results: u64,
}

/// Span representation used by the native FFI bridge.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct BridgeSpan {
    /// Pointer to the first element.
    pub data: *mut c_void,
    /// Number of elements.
    pub length: usize,
}

impl BridgeSpan {
    /// Returns whether the span is empty.
    pub const fn is_empty(&self) -> bool {
        self.data.is_null() || self.length == 0
    }
}

/// Type tag used by the native runtime.
pub const TYPE_TAG_TUPLE: u32 = 5;
/// Type tag used by the native runtime.
pub const TYPE_TAG_CLOSURE: u32 = 7;
/// Type tag used by the native runtime.
pub const TYPE_TAG_RECORD: u32 = 6;
/// Type tag used by the native runtime.
pub const TYPE_TAG_ADT: u32 = 8;
/// Type tag used by the native runtime.
pub const TYPE_TAG_ARRAY: u32 = 11;
/// Type tag used by the native runtime.
pub const TYPE_TAG_GENERATOR: u32 = 13;

/// Owning pointer that manages `inc_ref` and `dec_ref` automatically.
pub struct ForeignPtr {
    /// The pointer is non-null and reference-counted by the runtime.
    ptr: NonNull<c_void>,
}

/// Span in the source text.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Span {
    /// Start offset.
    pub start: u32,
    /// End offset.
    pub end: u32,
}

impl Span {
    /// Clamps the end to `start` when `end < start`.
    pub const fn new(start: u32, end: u32) -> Self {
        if end < start {
            Self { start, end: start }
        } else {
            Self { start, end }
        }
    }

    /// Length in bytes.
    pub const fn len(&self) -> u32 {
        self.end.saturating_sub(self.start)
    }

    /// Returns whether the range is empty.
    pub const fn is_empty(&self) -> bool {
        self.start >= self.end
    }
}

/// Ownership category for the audit field `bridge.ownership`.
#[repr(i32)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Ownership {
    /// The reference is borrowed.
    Borrowed = 1,
    /// Ownership is transferred to the caller.
    Transferred = 2,
    /// A pinned handle is returned.
    Pinned = 3,
}

impl Ownership {
    /// Returns the string representation for audit logs.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Ownership::Borrowed => "borrowed",
            Ownership::Transferred => "transferred",
            Ownership::Pinned => "pinned",
        }
    }
}

const RETURN_WRAP_STATUS: &str = "wrap";
const RETURN_WRAP_AND_RELEASE_STATUS: &str = "wrap_and_release";
const RETURN_FAILURE_STATUS: &str = "failure";
const RETURN_WRAP_FN: &str = "wrap_foreign_ptr";
const RETURN_RELEASE_HANDLER_NONE: &str = "none";
const RETURN_RELEASE_HANDLER_DEC_REF: &str = "dec_ref";
const RETURN_RC_NONE: &str = "none";
const RETURN_RC_DEC_REF: &str = "dec_ref";

/// Metadata for auditing the return path.
#[derive(Copy, Clone)]
pub struct BridgeReturnAuditMetadata<'a> {
    /// Ownership category.
    pub ownership: Ownership,
    /// Return status.
    pub status: &'a str,
    /// Wrapper name.
    pub wrap: &'a str,
    /// Release handler name.
    pub release_handler: &'a str,
    /// Reference count adjustment.
    pub rc_adjustment: &'a str,
}

impl<'a> BridgeReturnAuditMetadata<'a> {
    /// Converts `BridgeReturnAuditMetadata` to audit entries.
    fn as_entries(&self) -> BridgeReturnAuditEntries<'a> {
        BridgeReturnAuditEntries {
            ownership: self.ownership.as_str(),
            status: self.status,
            wrap: self.wrap,
            release_handler: self.release_handler,
            rc_adjustment: self.rc_adjustment,
        }
    }

    /// Default metadata for a successful borrowed return.
    pub const fn borrowed_wrap() -> Self {
        Self {
            ownership: Ownership::Borrowed,
            status: RETURN_WRAP_STATUS,
            wrap: RETURN_WRAP_FN,
            release_handler: RETURN_RELEASE_HANDLER_NONE,
            rc_adjustment: RETURN_RC_NONE,
        }
    }

    /// Default metadata for a successful ownership transfer with a release handler.
    pub const fn transferred_wrap_and_release() -> Self {
        Self {
            ownership: Ownership::Transferred,
            status: RETURN_WRAP_AND_RELEASE_STATUS,
            wrap: RETURN_WRAP_FN,
            release_handler: RETURN_RELEASE_HANDLER_DEC_REF,
            rc_adjustment: RETURN_RC_DEC_REF,
        }
    }

    /// Builds the default metadata for a failed return.
    pub const fn failure(ownership: Ownership) -> Self {
        Self {
            ownership,
            status: RETURN_FAILURE_STATUS,
            wrap: RETURN_RELEASE_HANDLER_NONE,
            release_handler: RETURN_RELEASE_HANDLER_NONE,
            rc_adjustment: RETURN_RC_NONE,
        }
    }

    /// Creates metadata for a pending return.
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - Strings use `'static` literals.
    /// - The result contains only value types, so reads through shared references are thread-safe.
    pub fn pending(ownership: Ownership) -> Self {
        Self {
            ownership,
            status: "pending",
            wrap: "wrap_foreign_ptr",
            release_handler: "dec_ref",
            rc_adjustment: "none",
        }
    }

    /// Returns a copy with the given status.
    ///
    /// # Notes
    ///
    /// - `self` is copied without changing the original.
    /// - `status` is stored by reference.
    /// - The result contains only value types, so reads through shared references are thread-safe.
    pub fn with_status(self, status: &'a str) -> Self {
        Self { status, ..self }
    }
}

/// Metadata for `AuditEnvelope.metadata.bridge`.
#[derive(Copy, Clone)]
pub struct BridgeAuditMetadata<'a> {
    /// Call status.
    pub status: BridgeStatus,
    /// Ownership category.
    pub ownership: Ownership,
    /// Source span.
    pub span: Span,
    /// Target identifier.
    pub target: &'a str,
    /// CPU architecture identifier.
    pub arch: &'a str,
    /// Platform identifier.
    pub platform: &'a str,
    /// Actual ABI identifier.
    pub abi: &'a str,
    /// Expected ABI identifier.
    pub expected_abi: &'a str,
    /// Called symbol name.
    pub symbol: &'a str,
    /// Symbol name on the extern declaration.
    pub extern_symbol: &'a str,
    /// Extern function name.
    pub extern_name: &'a str,
    /// Value of the `link_name` attribute.
    pub link_name: &'a str,
    /// Return path metadata.
    pub return_info: BridgeReturnAuditMetadata<'a>,
}

impl<'a> BridgeAuditMetadata<'a> {
    /// Returns the string entries corresponding to `AuditEnvelope.metadata.bridge`.
    pub fn as_entries(&self) -> BridgeAuditEntries<'a> {
        BridgeAuditEntries {
            status: self.status.as_str(),
            ownership: self.ownership.as_str(),
            span: self.span,
            target: self.target,
            arch: self.arch,
            platform: self.platform,
            abi: self.abi,
            expected_abi: self.expected_abi,
            symbol: self.symbol,
            extern_symbol: self.extern_symbol,
            extern_name: self.extern_name,
            link_name: self.link_name,
            return_info: self.return_info.as_entries(),
        }
    }

    /// Returns a copy with the given return metadata.
    pub fn with_return_info(&self, return_info: BridgeReturnAuditMetadata<'a>) -> Self {
        Self {
            return_info,
            ..*self
        }
    }
}

/// String representation of `BridgeReturnAuditMetadata`.
pub struct BridgeReturnAuditEntries<'a> {
    /// Ownership category.
    pub ownership: &'static str,
    /// Return status.
    pub status: &'a str,
    /// Wrapper name.
    pub wrap: &'a str,
    /// Release handler name.
    pub release_handler: &'a str,
    /// Reference count adjustment.
    pub rc_adjustment: &'a str,
}

/// String representation of `BridgeAuditMetadata`.
pub struct BridgeAuditEntries<'a> {
    /// Call status.
    pub status: &'static str,
    /// Ownership category.
    pub ownership: &'static str,
    /// Source span.
    pub span: Span,
    /// Target identifier.
    pub target: &'a str,
    /// CPU architecture identifier.
    pub arch: &'a str,
    /// Platform identifier.
    pub platform: &'a str,
    /// Actual ABI identifier.
    pub abi: &'a str,
    /// Expected ABI identifier.
    pub expected_abi: &'a str,
    /// Called symbol name.
    pub symbol: &'a str,
    /// Symbol name on the extern declaration.
    pub extern_symbol: &'a str,
    /// Extern function name.
    pub extern_name: &'a str,
    /// Value of the `link_name` attribute.
    pub link_name: &'a str,
    /// Return path metadata.
    pub return_info: BridgeReturnAuditEntries<'a>,
}

/// Arguments for `RuntimeString::to_bridge_metadata`.
#[derive(Copy, Clone)]
pub struct BridgeAuditMetadataArgs<'a> {
    /// Call status.
    pub status: BridgeStatus,
    /// Target identifier.
    pub target: &'a str,
    /// CPU architecture identifier.
    pub arch: &'a str,
    /// Platform identifier.
    pub platform: &'a str,
    /// Actual ABI identifier.
    pub abi: &'a str,
    /// Expected ABI identifier.
    pub expected_abi: &'a str,
    /// Called symbol name.
    pub symbol: &'a str,
    /// Symbol name on the extern declaration.
    pub extern_symbol: &'a str,
    /// Extern function name.
    pub extern_name: &'a str,
    /// Value of the `link_name` attribute.
    pub link_name: &'a str,
    /// Return path metadata.
    pub return_info: BridgeReturnAuditMetadata<'a>,
}

/// Combines a runtime string with a source span.
pub struct RuntimeString {
    /// Raw runtime string representation.
    inner: ReMlString,
    /// Corresponding source span.
    span: Span,
    /// String ownership category.
    ownership: Ownership,
}

impl RuntimeString {
    /// Constructs a runtime string from a pointer.
    ///
    /// # Safety
    ///
    /// - `ptr` must point to a valid region of at least `len` bytes.
    /// - The memory at `ptr` must stay allocated throughout the call and while the result is in use.
    /// - `len` must be nonnegative.
    pub unsafe fn from_parts(
        ptr: *const c_char,
        len: i64,
        span: Span,
        ownership: Ownership,
    ) -> Option<Self> {
        if ptr.is_null() {
            return None;
        }
        Some(Self {
            inner: ReMlString {
                data: ptr,
                length: len,
            },
            span,
            ownership,
        })
    }

    /// Interprets the inner string as `&str`.
    pub fn as_str(&self) -> Option<&str> {
        unsafe { self.inner.as_str() }
    }

    /// Returns the span.
    pub fn span(&self) -> Span {
        self.span
    }

    /// Returns the ownership category.
    pub fn ownership(&self) -> Ownership {
        self.ownership
    }

    /// Builds the audit metadata.
    ///
    /// # Notes
    ///
    /// - The result borrows from `self` and `args`.
    /// - The returned `BridgeAuditMetadata` is bound by the lifetime `'a`.
    /// - Concurrent reads are thread-safe because the metadata only uses shared references.
    pub fn to_bridge_metadata<'a>(
        &'a self,
        args: BridgeAuditMetadataArgs<'a>,
    ) -> BridgeAuditMetadata<'a> {
        BridgeAuditMetadata {
            status: args.status,
            ownership: self.ownership,
            span: self.span,
            target: args.target,
            arch: args.arch,
            platform: args.platform,
            abi: args.abi,
            expected_abi: args.expected_abi,
            symbol: args.symbol,
            extern_symbol: args.extern_symbol,
            extern_name: args.extern_name,
            link_name: args.link_name,
            return_info: args.return_info,
        }
    }
}

thread_local! {
    static RECORDED_RETURN_INFO: RefCell<Option<BridgeReturnAuditMetadata<'static>>> =
        const { RefCell::new(None) };
}

/// Records return path metadata in thread-local storage.
fn record_bridge_return_metadata(metadata: BridgeReturnAuditMetadata<'static>) {
    RECORDED_RETURN_INFO.with(|slot| {
        *slot.borrow_mut() = Some(metadata);
    });
}

/// Takes and clears return path metadata from thread-local storage.
fn take_bridge_return_metadata() -> Option<BridgeReturnAuditMetadata<'static>> {
    RECORDED_RETURN_INFO.with(|slot| slot.borrow_mut().take())
}

/// Records metadata for a borrowed return.
fn note_borrowed_return() {
    record_bridge_return_metadata(BridgeReturnAuditMetadata::borrowed_wrap());
}

/// Records metadata for a return that transfers ownership.
fn note_transferred_return() {
    record_bridge_return_metadata(BridgeReturnAuditMetadata::transferred_wrap_and_release());
}

impl ForeignPtr {
    /// Constructs a safe handle from a raw pointer.
    ///
    /// # Safety
    ///
    /// - `ptr` must point to a valid object managed by the runtime.
    /// - `ptr` must satisfy the contract for calling `dec_ref` when the `ForeignPtr` is dropped.
    pub unsafe fn from_raw(ptr: *mut c_void) -> Option<Self> {
        NonNull::new(ptr).map(|ptr| ForeignPtr { ptr })
    }

    /// Allocates a new object.
    ///
    /// # Panics
    ///
    /// Panics if `mem_alloc` returns null.
    pub fn allocate_payload(size: usize) -> Self {
        let raw = unsafe { ffi_mem_alloc(size) };
        let ptr = NonNull::new(raw)
            .unwrap_or_else(|| panic!("mem_alloc が NULL を返しました（size = {}）", size));
        ForeignPtr { ptr }
    }

    /// Returns the underlying pointer.
    pub fn as_ptr(&self) -> *mut c_void {
        self.ptr.as_ptr()
    }
}

impl Clone for ForeignPtr {
    fn clone(&self) -> Self {
        unsafe {
            ffi_inc_ref(self.ptr.as_ptr());
        }
        ForeignPtr { ptr: self.ptr }
    }
}

impl Drop for ForeignPtr {
    fn drop(&mut self) {
        unsafe {
            ffi_dec_ref(self.ptr.as_ptr());
        }
    }
}

#[cfg(feature = "link_runtime")]
mod runtime_link {
    use super::{c_char, c_void, ReMlString};

    #[link(name = "reml_runtime")]
    extern "C" {
        #[link_name = "mem_alloc"]
        fn mem_alloc_raw(size: usize) -> *mut c_void;
        #[link_name = "inc_ref"]
        fn inc_ref_raw(ptr: *mut c_void);
        #[link_name = "dec_ref"]
        fn dec_ref_raw(ptr: *mut c_void);
        #[link_name = "panic"]
        fn panic_raw(msg: *const c_char);
        #[link_name = "panic_at"]
        fn panic_at_raw(msg: *const c_char, file: *const c_char, line: i32);
        #[link_name = "print_i64"]
        fn print_i64_raw(value: i64);
        #[link_name = "reml_record_from"]
        fn record_from_raw(field_count: i64, values: *mut *mut c_void) -> *mut c_void;
        #[link_name = "reml_array_from"]
        fn array_from_raw(len: i64, items: *mut *mut c_void) -> *mut c_void;
        #[link_name = "reml_tuple_from"]
        fn tuple_from_raw(len: i64, items: *mut *mut c_void) -> *mut c_void;
        #[link_name = "reml_tuple_get"]
        fn tuple_get_raw(tuple_ptr: *mut c_void, index: i64) -> *mut c_void;
        #[link_name = "reml_closure_new"]
        fn closure_new_raw(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
        #[link_name = "reml_closure_env"]
        fn closure_env_raw(closure_ptr: *mut c_void) -> *mut c_void;
        #[link_name = "reml_closure_code_ptr"]
        fn closure_code_ptr_raw(closure_ptr: *mut c_void) -> *mut c_void;
        #[link_name = "reml_generator_new"]
        fn generator_new_raw(thunk: *mut c_void) -> *mut c_void;
        #[link_name = "reml_generator_next"]
        fn generator_next_raw(generator_ptr: *mut c_void) -> *mut c_void;
        #[link_name = "reml_generator_drop"]
        fn generator_drop_raw(generator_ptr: *mut c_void);
        #[link_name = "reml_ffi_make_generator_sequence"]
        fn generator_sequence_raw(len: i64, values: *mut *mut c_void) -> *mut c_void;
        #[link_name = "reml_ffi_make_two_step_generator"]
        fn generator_two_step_raw(first: *mut c_void, second: *mut c_void) -> *mut c_void;
        #[link_name = "reml_ffi_make_panic_generator"]
        fn generator_panic_raw() -> *mut c_void;
        #[link_name = "reml_perform1"]
        fn perform1_raw(op: *const c_char, payload: *mut c_void) -> *mut c_void;
        #[link_name = "reml_adt_new"]
        fn adt_new_raw(tag: i32, payload: *mut c_void) -> *mut c_void;
        #[link_name = "reml_is_ctor_tag"]
        fn is_ctor_tag_raw(ptr: *mut c_void, tag: i32) -> bool;
        #[link_name = "reml_adt_payload"]
        fn adt_payload_raw(ptr: *mut c_void) -> *mut c_void;
        #[link_name = "reml_result_ok_payload"]
        fn result_ok_payload_raw(payload: *mut c_void) -> *mut c_void;
        #[link_name = "reml_result_err_payload"]
        fn result_err_payload_raw(payload: *mut c_void) -> *mut c_void;
        #[link_name = "reml_is_ctor_Ok"]
        fn result_is_ok_raw(ptr: *mut c_void) -> bool;
        #[link_name = "reml_is_ctor_Err"]
        fn result_is_err_raw(ptr: *mut c_void) -> bool;
        #[link_name = "reml_ctor_payload_Ok"]
        fn result_ok_value_raw(ptr: *mut c_void) -> *mut c_void;
        #[link_name = "reml_ctor_payload_Err"]
        fn result_err_value_raw(ptr: *mut c_void) -> *mut c_void;
        #[link_name = "reml_get_type_tag"]
        fn get_type_tag_raw(ptr: *mut c_void) -> u32;
        #[link_name = "string_eq"]
        fn string_eq_raw(a: *const ReMlString, b: *const ReMlString) -> i32;
        #[link_name = "string_compare"]
        fn string_compare_raw(a: *const ReMlString, b: *const ReMlString) -> i32;
        #[link_name = "reml_ffi_bridge_record_status"]
        fn record_bridge_status_raw(status: i32);
        #[link_name = "reml_ffi_bridge_reset_metrics"]
        fn reset_bridge_metrics_raw();
        #[link_name = "reml_ffi_bridge_get_metrics"]
        fn bridge_get_metrics_raw() -> super::BridgeMetricsSnapshot;
        #[link_name = "reml_ffi_bridge_pass_rate"]
        fn bridge_pass_rate_raw() -> f64;
        #[link_name = "reml_ffi_box_string"]
        fn box_string_raw(source: *const ReMlString) -> super::BridgeSpan;
        #[link_name = "reml_ffi_unbox_span"]
        fn unbox_span_raw(span: *const super::BridgeSpan) -> ReMlString;
        #[link_name = "reml_ffi_acquire_borrowed_result"]
        fn acquire_borrowed_result_raw(ptr: *mut c_void) -> *mut c_void;
        #[link_name = "reml_ffi_acquire_transferred_result"]
        fn acquire_transferred_result_raw(ptr: *mut c_void) -> *mut c_void;
    }

    pub unsafe fn mem_alloc(size: usize) -> *mut c_void {
        mem_alloc_raw(size)
    }
    pub unsafe fn inc_ref(ptr: *mut c_void) {
        inc_ref_raw(ptr)
    }
    pub unsafe fn dec_ref(ptr: *mut c_void) {
        dec_ref_raw(ptr)
    }
    pub unsafe fn panic(msg: *const c_char) {
        panic_raw(msg)
    }
    pub unsafe fn panic_at(msg: *const c_char, file: *const c_char, line: i32) {
        panic_at_raw(msg, file, line)
    }
    pub unsafe fn print_i64(value: i64) {
        print_i64_raw(value)
    }
    pub unsafe fn record_from(field_count: i64, values: *mut *mut c_void) -> *mut c_void {
        record_from_raw(field_count, values)
    }
    pub unsafe fn array_from(len: i64, items: *mut *mut c_void) -> *mut c_void {
        array_from_raw(len, items)
    }
    pub unsafe fn tuple_from(len: i64, items: *mut *mut c_void) -> *mut c_void {
        tuple_from_raw(len, items)
    }
    pub unsafe fn tuple_get(tuple_ptr: *mut c_void, index: i64) -> *mut c_void {
        tuple_get_raw(tuple_ptr, index)
    }
    pub unsafe fn closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void {
        closure_new_raw(env, code_ptr)
    }
    pub unsafe fn closure_env(closure_ptr: *mut c_void) -> *mut c_void {
        closure_env_raw(closure_ptr)
    }
    pub unsafe fn closure_code_ptr(closure_ptr: *mut c_void) -> *mut c_void {
        closure_code_ptr_raw(closure_ptr)
    }
    pub unsafe fn generator_new(thunk: *mut c_void) -> *mut c_void {
        generator_new_raw(thunk)
    }
    pub unsafe fn generator_next(generator_ptr: *mut c_void) -> *mut c_void {
        generator_next_raw(generator_ptr)
    }
    pub unsafe fn generator_drop(generator_ptr: *mut c_void) {
        generator_drop_raw(generator_ptr)
    }
    pub unsafe fn generator_sequence(len: i64, values: *mut *mut c_void) -> *mut c_void {
        generator_sequence_raw(len, values)
    }
    pub unsafe fn generator_two_step(first: *mut c_void, second: *mut c_void) -> *mut c_void {
        generator_two_step_raw(first, second)
    }
    pub unsafe fn generator_panic() -> *mut c_void {
        generator_panic_raw()
    }
    pub unsafe fn perform1(op: *const c_char, payload: *mut c_void) -> *mut c_void {
        perform1_raw(op, payload)
    }
    pub unsafe fn adt_new(tag: i32, payload: *mut c_void) -> *mut c_void {
        adt_new_raw(tag, payload)
    }
    pub unsafe fn is_ctor_tag(ptr: *mut c_void, tag: i32) -> bool {
        is_ctor_tag_raw(ptr, tag)
    }
    pub unsafe fn adt_payload(ptr: *mut c_void) -> *mut c_void {
        adt_payload_raw(ptr)
    }
    pub unsafe fn result_ok_payload(payload: *mut c_void) -> *mut c_void {
        result_ok_payload_raw(payload)
    }
    pub unsafe fn result_err_payload(payload: *mut c_void) -> *mut c_void {
        result_err_payload_raw(payload)
    }
    pub unsafe fn result_is_ok(ptr: *mut c_void) -> bool {
        result_is_ok_raw(ptr)
    }
    pub unsafe fn result_is_err(ptr: *mut c_void) -> bool {
        result_is_err_raw(ptr)
    }
    pub unsafe fn result_ok_value(ptr: *mut c_void) -> *mut c_void {
        result_ok_value_raw(ptr)
    }
    pub unsafe fn result_err_value(ptr: *mut c_void) -> *mut c_void {
        result_err_value_raw(ptr)
    }
    pub unsafe fn get_type_tag(ptr: *mut c_void) -> u32 {
        get_type_tag_raw(ptr)
    }
    pub unsafe fn string_eq(a: *const ReMlString, b: *const ReMlString) -> i32 {
        string_eq_raw(a, b)
    }
    pub unsafe fn string_compare(a: *const ReMlString, b: *const ReMlString) -> i32 {
        string_compare_raw(a, b)
    }
    pub unsafe fn record_bridge_status(status: i32) {
        record_bridge_status_raw(status)
    }
    pub unsafe fn reset_bridge_metrics() {
        reset_bridge_metrics_raw()
    }
    pub unsafe fn bridge_get_metrics() -> super::BridgeMetricsSnapshot {
        bridge_get_metrics_raw()
    }
    pub unsafe fn bridge_pass_rate() -> f64 {
        bridge_pass_rate_raw()
    }
    pub unsafe fn box_string(source: *const ReMlString) -> super::BridgeSpan {
        box_string_raw(source)
    }
    pub unsafe fn unbox_span(span: *const super::BridgeSpan) -> ReMlString {
        unbox_span_raw(span)
    }
    pub unsafe fn acquire_borrowed_result(ptr: *mut c_void) -> *mut c_void {
        acquire_borrowed_result_raw(ptr)
    }
    pub unsafe fn acquire_transferred_result(ptr: *mut c_void) -> *mut c_void {
        acquire_transferred_result_raw(ptr)
    }
}

#[cfg(not(feature = "link_runtime"))]
mod runtime_link {
    use super::{c_char, c_void, ReMlString};

    fn missing_runtime_link(symbol: &str) -> ! {
        panic!("runtime FFI symbol `{symbol}` requires the `link_runtime` feature")
    }

    pub unsafe fn mem_alloc(_size: usize) -> *mut c_void {
        missing_runtime_link("mem_alloc")
    }
    pub unsafe fn inc_ref(_ptr: *mut c_void) {
        missing_runtime_link("inc_ref")
    }
    pub unsafe fn dec_ref(_ptr: *mut c_void) {
        missing_runtime_link("dec_ref")
    }
    pub unsafe fn panic(_msg: *const c_char) {
        missing_runtime_link("panic")
    }
    pub unsafe fn panic_at(_msg: *const c_char, _file: *const c_char, _line: i32) {
        missing_runtime_link("panic_at")
    }
    pub unsafe fn print_i64(_value: i64) {
        missing_runtime_link("print_i64")
    }
    pub unsafe fn record_from(_field_count: i64, _values: *mut *mut c_void) -> *mut c_void {
        missing_runtime_link("reml_record_from")
    }
    pub unsafe fn array_from(_len: i64, _items: *mut *mut c_void) -> *mut c_void {
        missing_runtime_link("reml_array_from")
    }
    pub unsafe fn tuple_from(_len: i64, _items: *mut *mut c_void) -> *mut c_void {
        missing_runtime_link("reml_tuple_from")
    }
    pub unsafe fn tuple_get(_tuple_ptr: *mut c_void, _index: i64) -> *mut c_void {
        missing_runtime_link("reml_tuple_get")
    }
    pub unsafe fn closure_new(_env: *mut c_void, _code_ptr: *mut c_void) -> *mut c_void {
        missing_runtime_link("reml_closure_new")
    }
    pub unsafe fn closure_env(_closure_ptr: *mut c_void) -> *mut c_void {
        missing_runtime_link("reml_closure_env")
    }
    pub unsafe fn closure_code_ptr(_closure_ptr: *mut c_void) -> *mut c_void {
        missing_runtime_link("reml_closure_code_ptr")
    }
    pub unsafe fn generator_new(_thunk: *mut c_void) -> *mut c_void {
        missing_runtime_link("reml_generator_new")
    }
    pub unsafe fn generator_next(_generator_ptr: *mut c_void) -> *mut c_void {
        missing_runtime_link("reml_generator_next")
    }
    pub unsafe fn generator_drop(_generator_ptr: *mut c_void) {
        missing_runtime_link("reml_generator_drop")
    }
    pub unsafe fn generator_sequence(_len: i64, _values: *mut *mut c_void) -> *mut c_void {
        missing_runtime_link("reml_ffi_make_generator_sequence")
    }
    pub unsafe fn generator_two_step(_first: *mut c_void, _second: *mut c_void) -> *mut c_void {
        missing_runtime_link("reml_ffi_make_two_step_generator")
    }
    pub unsafe fn generator_panic() -> *mut c_void {
        missing_runtime_link("reml_ffi_make_panic_generator")
    }
    pub unsafe fn perform1(_op: *const c_char, _payload: *mut c_void) -> *mut c_void {
        missing_runtime_link("reml_perform1")
    }
    pub unsafe fn adt_new(_tag: i32, _payload: *mut c_void) -> *mut c_void {
        missing_runtime_link("reml_adt_new")
    }
    pub unsafe fn is_ctor_tag(_ptr: *mut c_void, _tag: i32) -> bool {
        missing_runtime_link("reml_is_ctor_tag")
    }
    pub unsafe fn adt_payload(_ptr: *mut c_void) -> *mut c_void {
        missing_runtime_link("reml_adt_payload")
    }
    pub unsafe fn result_ok_payload(_payload: *mut c_void) -> *mut c_void {
        missing_runtime_link("reml_result_ok_payload")
    }
    pub unsafe fn result_err_payload(_payload: *mut c_void) -> *mut c_void {
        missing_runtime_link("reml_result_err_payload")
    }
    pub unsafe fn result_is_ok(_ptr: *mut c_void) -> bool {
        missing_runtime_link("reml_is_ctor_Ok")
    }
    pub unsafe fn result_is_err(_ptr: *mut c_void) -> bool {
        missing_runtime_link("reml_is_ctor_Err")
    }
    pub unsafe fn result_ok_value(_ptr: *mut c_void) -> *mut c_void {
        missing_runtime_link("reml_ctor_payload_Ok")
    }
    pub unsafe fn result_err_value(_ptr: *mut c_void) -> *mut c_void {
        missing_runtime_link("reml_ctor_payload_Err")
    }
    pub unsafe fn get_type_tag(_ptr: *mut c_void) -> u32 {
        missing_runtime_link("reml_get_type_tag")
    }
    pub unsafe fn string_eq(_a: *const ReMlString, _b: *const ReMlString) -> i32 {
        missing_runtime_link("string_eq")
    }
    pub unsafe fn string_compare(_a: *const ReMlString, _b: *const ReMlString) -> i32 {
        missing_runtime_link("string_compare")
    }
    pub unsafe fn record_bridge_status(_status: i32) {}
    pub unsafe fn reset_bridge_metrics() {}
    pub unsafe fn bridge_get_metrics() -> super::BridgeMetricsSnapshot {
        missing_runtime_link("reml_ffi_bridge_get_metrics")
    }
    pub unsafe fn bridge_pass_rate() -> f64 {
        missing_runtime_link("reml_ffi_bridge_pass_rate")
    }
    pub unsafe fn box_string(_source: *const ReMlString) -> super::BridgeSpan {
        missing_runtime_link("reml_ffi_box_string")
    }
    pub unsafe fn unbox_span(_span: *const super::BridgeSpan) -> ReMlString {
        missing_runtime_link("reml_ffi_unbox_span")
    }
    pub unsafe fn acquire_borrowed_result(_ptr: *mut c_void) -> *mut c_void {
        missing_runtime_link("reml_ffi_acquire_borrowed_result")
    }
    pub unsafe fn acquire_transferred_result(_ptr: *mut c_void) -> *mut c_void {
        missing_runtime_link("reml_ffi_acquire_transferred_result")
    }
}

use runtime_link::{
    acquire_borrowed_result as ffi_acquire_borrowed_result,
    acquire_transferred_result as ffi_acquire_transferred_result, adt_new as ffi_adt_new,
    adt_payload as ffi_adt_payload, array_from as ffi_array_from, box_string as ffi_box_string,
    bridge_get_metrics as ffi_bridge_get_metrics, bridge_pass_rate as ffi_bridge_pass_rate,
    closure_code_ptr as ffi_closure_code_ptr, closure_env as ffi_closure_env,
    closure_new as ffi_closure_new, dec_ref as ffi_dec_ref, generator_drop as ffi_generator_drop,
    generator_new as ffi_generator_new, generator_next as ffi_generator_next,
    generator_panic as ffi_generator_panic, generator_sequence as ffi_generator_sequence,
    generator_two_step as ffi_generator_two_step, get_type_tag as ffi_get_type_tag,
    inc_ref as ffi_inc_ref, is_ctor_tag as ffi_is_ctor_tag, mem_alloc as ffi_mem_alloc,
    panic as ffi_panic, panic_at as ffi_panic_at, perform1 as ffi_perform1,
    print_i64 as ffi_print_i64, record_bridge_status as ffi_record_bridge_status,
    record_from as ffi_record_from, reset_bridge_metrics as ffi_reset_bridge_metrics,
    result_err_payload as ffi_result_err_payload, result_err_value as ffi_result_err_value,
    result_is_err as ffi_result_is_err, result_is_ok as ffi_result_is_ok,
    result_ok_payload as ffi_result_ok_payload, result_ok_value as ffi_result_ok_value,
    string_compare as ffi_string_compare, string_eq as ffi_string_eq, tuple_from as ffi_tuple_from,
    tuple_get as ffi_tuple_get, unbox_span as ffi_unbox_span,
};

/// Passes a panic message to the runtime.
///
/// # Panics
///
/// Panics at `unreachable!` if the runtime's `panic` symbol returns.
pub fn runtime_panic(message: &CStr) -> ! {
    unsafe {
        ffi_panic(message.as_ptr());
    }
    unreachable!("panic は戻りません");
}

/// Passes a panic message with its source location to the runtime.
pub fn runtime_panic_at(message: &CStr, file: &CStr, line: i32) -> ! {
    unsafe {
        ffi_panic_at(message.as_ptr(), file.as_ptr(), line);
    }
    unreachable!("panic_at は戻りません");
}

/// Prints an integer for debugging.
pub fn print_i64_debug(value: i64) {
    unsafe {
        ffi_print_i64(value);
    }
}

/// Compares two `ReMlString` values for equality.
pub fn string_eq_bridge(a: &ReMlString, b: &ReMlString) -> bool {
    unsafe { ffi_string_eq(a as *const _, b as *const _) != 0 }
}

/// Compares two `ReMlString` values for ordering.
pub fn string_compare_bridge(a: &ReMlString, b: &ReMlString) -> i32 {
    unsafe { ffi_string_compare(a as *const _, b as *const _) }
}

/// Records the status in the audit log.
pub fn record_bridge_status(status: BridgeStatus) {
    unsafe {
        ffi_record_bridge_status(status as i32);
    }
}

/// Resets native FFI bridge metrics.
pub fn reset_bridge_metrics() {
    unsafe {
        ffi_reset_bridge_metrics();
    }
}

/// Returns a snapshot of native FFI bridge metrics.
pub fn bridge_metrics_snapshot() -> BridgeMetricsSnapshot {
    unsafe { ffi_bridge_get_metrics() }
}

/// Returns the native FFI bridge success rate.
pub fn bridge_pass_rate() -> f64 {
    unsafe { ffi_bridge_pass_rate() }
}

/// Converts a `ReMlString` to the native FFI bridge span representation.
pub fn box_string_bridge(source: &ReMlString) -> BridgeSpan {
    unsafe { ffi_box_string(source as *const _) }
}

/// Converts a native FFI bridge span back to a `ReMlString`.
pub fn unbox_span_bridge(span: &BridgeSpan) -> ReMlString {
    unsafe { ffi_unbox_span(span as *const _) }
}

/// Builds a record payload from a slice of raw pointers.
///
/// # Panics
///
/// Panics if `reml_record_from` returns null.
pub fn record_from_ptrs(values: &mut [*mut c_void]) -> ForeignPtr {
    let raw = unsafe { ffi_record_from(values.len() as i64, values.as_mut_ptr()) };
    unsafe {
        ForeignPtr::from_raw(raw).unwrap_or_else(|| panic!("reml_record_from が NULL を返しました"))
    }
}

/// Builds an array payload from a slice of raw pointers.
///
/// # Panics
///
/// Panics if `reml_array_from` returns null.
pub fn array_from_ptrs(values: &mut [*mut c_void]) -> ForeignPtr {
    let raw = unsafe { ffi_array_from(values.len() as i64, values.as_mut_ptr()) };
    unsafe {
        ForeignPtr::from_raw(raw).unwrap_or_else(|| panic!("reml_array_from が NULL を返しました"))
    }
}

/// Builds a tuple payload from a slice of raw pointers.
///
/// # Panics
///
/// Panics if `reml_tuple_from` returns null.
pub fn tuple_from_ptrs(values: &mut [*mut c_void]) -> ForeignPtr {
    let raw = unsafe { ffi_tuple_from(values.len() as i64, values.as_mut_ptr()) };
    unsafe {
        ForeignPtr::from_raw(raw).unwrap_or_else(|| panic!("reml_tuple_from が NULL を返しました"))
    }
}

/// Returns the raw pointer at the given index of the tuple payload.
///
/// # Safety
///
/// `ptr` must point to a valid tuple managed by the native runtime.
pub unsafe fn tuple_item_ptr(ptr: *mut c_void, index: i64) -> *mut c_void {
    unsafe { ffi_tuple_get(ptr, index) }
}

/// Creates a closure value.
///
/// # Safety
///
/// `code_ptr` must be a valid function pointer that the native runtime can invoke.
pub unsafe fn closure_new_ptr(env: Option<&ForeignPtr>, code_ptr: *mut c_void) -> ForeignPtr {
    let raw = unsafe {
        ffi_closure_new(
            env.map_or(std::ptr::null_mut(), ForeignPtr::as_ptr),
            code_ptr,
        )
    };
    unsafe {
        ForeignPtr::from_raw(raw).unwrap_or_else(|| panic!("reml_closure_new が NULL を返しました"))
    }
}

/// Returns the closure's environment pointer.
///
/// # Safety
///
/// `ptr` must point to a valid closure managed by the native runtime.
pub unsafe fn closure_env_ptr(ptr: *mut c_void) -> *mut c_void {
    unsafe { ffi_closure_env(ptr) }
}

/// Returns the closure's code pointer.
///
/// # Safety
///
/// `ptr` must point to a valid closure managed by the native runtime.
pub unsafe fn closure_code_ptr(ptr: *mut c_void) -> *mut c_void {
    unsafe { ffi_closure_code_ptr(ptr) }
}

/// Creates a generator value.
pub fn generator_new_ptr(thunk: &ForeignPtr) -> ForeignPtr {
    let raw = unsafe { ffi_generator_new(thunk.as_ptr()) };
    unsafe {
        ForeignPtr::from_raw(raw)
            .unwrap_or_else(|| panic!("reml_generator_new が NULL を返しました"))
    }
}

/// Advances the generator by one step and returns a raw pointer if it yields a value.
///
/// The pointer lets the caller inspect the generator's current state without taking ownership.
/// Do not pass this pointer directly to `ForeignPtr::from_raw(...)`
/// or use a release helper to treat it as owned.
/// Transferring payload ownership requires a separate helper after the native implementation
/// establishes a separate lifetime for the payload.
pub fn generator_next_value(generator: &ForeignPtr) -> *mut c_void {
    unsafe { ffi_generator_next(generator.as_ptr()) }
}

/// Explicitly destroys the generator according to its drop semantics.
pub fn generator_drop_ptr(generator: ForeignPtr) {
    unsafe {
        ffi_generator_drop(generator.as_ptr());
    }
    drop(generator);
}

/// Destroys the generator's internal state while keeping the wrapper alive.
pub fn generator_drop_in_place(generator: &ForeignPtr) {
    unsafe {
        ffi_generator_drop(generator.as_ptr());
    }
}

/// Creates a generator that yields multiple times using a native C closure.
pub fn generator_sequence_ptr(payloads: &[&ForeignPtr]) -> ForeignPtr {
    let mut values: Vec<*mut c_void> = payloads.iter().map(|payload| payload.as_ptr()).collect();
    let raw = unsafe { ffi_generator_sequence(values.len() as i64, values.as_mut_ptr()) };
    unsafe {
        ForeignPtr::from_raw(raw)
            .unwrap_or_else(|| panic!("reml_ffi_make_generator_sequence が NULL を返しました"))
    }
}

/// Creates a generator that yields twice using a native C closure.
pub fn generator_two_step_ptr(first: &ForeignPtr, second: &ForeignPtr) -> ForeignPtr {
    let raw = unsafe { ffi_generator_two_step(first.as_ptr(), second.as_ptr()) };
    unsafe {
        ForeignPtr::from_raw(raw)
            .unwrap_or_else(|| panic!("reml_ffi_make_two_step_generator が NULL を返しました"))
    }
}

/// Creates a generator that panics on the first `generator_next` call using a native C closure.
pub fn generator_panic_ptr() -> ForeignPtr {
    let raw = unsafe { ffi_generator_panic() };
    unsafe {
        ForeignPtr::from_raw(raw)
            .unwrap_or_else(|| panic!("reml_ffi_make_panic_generator が NULL を返しました"))
    }
}

/// Performs a single-argument effect directly.
///
/// # Safety
///
/// `op_name` must be a valid NUL-terminated C string, and `payload` must be a valid
/// pointer that the native runtime can handle.
pub unsafe fn perform_effect1(op_name: *const c_char, payload: *mut c_void) -> *mut c_void {
    unsafe { ffi_perform1(op_name, payload) }
}

/// Creates an ADT value wrapping the payload.
///
/// The caller passes `payload` by borrow, and the native runtime retains it with `inc_ref`.
pub fn adt_new_ptr(tag: i32, payload: &ForeignPtr) -> ForeignPtr {
    let raw = unsafe { ffi_adt_new(tag, payload.as_ptr()) };
    unsafe {
        ForeignPtr::from_raw(raw).unwrap_or_else(|| panic!("reml_adt_new が NULL を返しました"))
    }
}

/// Checks whether the ADT value has the given constructor tag.
pub fn adt_has_tag(value: &ForeignPtr, tag: i32) -> bool {
    unsafe { ffi_is_ctor_tag(value.as_ptr(), tag) }
}

/// Returns a raw pointer to the ADT payload.
///
/// # Safety
///
/// `ptr` must point to a valid ADT managed by the native runtime.
pub unsafe fn adt_payload_ptr(ptr: *mut c_void) -> *mut c_void {
    unsafe { ffi_adt_payload(ptr) }
}

/// Constructs an `Ok` result ADT and transfers ownership of the payload into it.
pub fn result_ok_payload(value: ForeignPtr) -> ForeignPtr {
    let raw = unsafe { ffi_result_ok_payload(value.as_ptr()) };
    mem::forget(value);
    unsafe {
        ForeignPtr::from_raw(raw)
            .unwrap_or_else(|| panic!("reml_result_ok_payload が NULL を返しました"))
    }
}

/// Constructs an `Err` result ADT and transfers ownership of the payload into it.
pub fn result_err_payload(value: ForeignPtr) -> ForeignPtr {
    let raw = unsafe { ffi_result_err_payload(value.as_ptr()) };
    mem::forget(value);
    unsafe {
        ForeignPtr::from_raw(raw)
            .unwrap_or_else(|| panic!("reml_result_err_payload が NULL を返しました"))
    }
}

/// Checks whether the result is `Ok`.
pub fn result_is_ok(value: &ForeignPtr) -> bool {
    unsafe { ffi_result_is_ok(value.as_ptr()) }
}

/// Checks whether the result is `Err`.
pub fn result_is_err(value: &ForeignPtr) -> bool {
    unsafe { ffi_result_is_err(value.as_ptr()) }
}

/// Returns a raw pointer to the `Ok` payload.
///
/// # Safety
///
/// `ptr` must point to a valid `Ok(...)` result managed by the native runtime.
pub unsafe fn result_ok_payload_ptr(ptr: *mut c_void) -> *mut c_void {
    unsafe { ffi_result_ok_value(ptr) }
}

/// Returns a raw pointer to the `Err` payload.
///
/// # Safety
///
/// `ptr` must point to a valid `Err(...)` result managed by the native runtime.
pub unsafe fn result_err_payload_ptr(ptr: *mut c_void) -> *mut c_void {
    unsafe { ffi_result_err_value(ptr) }
}

/// Returns the native type tag of the value at the pointer.
///
/// # Safety
///
/// `ptr` must point to a valid value managed by the native runtime.
pub unsafe fn type_tag_of_ptr(ptr: *mut c_void) -> u32 {
    unsafe { ffi_get_type_tag(ptr) }
}

/// Explicitly releases a pointer whose ownership was transferred.
pub fn release_transferred_ptr(value: ForeignPtr) {
    drop(value);
}

/// Manually acquires a handle to a borrowed result.
///
/// # Panics
///
/// Panics if `reml_ffi_acquire_borrowed_result` returns null.
pub fn acquire_borrowed_result(source: &ForeignPtr) -> ForeignPtr {
    let raw = unsafe { ffi_acquire_borrowed_result(source.as_ptr()) };
    note_borrowed_return();
    unsafe {
        ForeignPtr::from_raw(raw)
            .unwrap_or_else(|| panic!("reml_ffi_acquire_borrowed_result が NULL を返しました"))
    }
}

/// Acquires an owned result and prevents the original handle from being dropped.
///
/// # Panics
///
/// Panics if `reml_ffi_acquire_transferred_result` returns null.
pub fn acquire_transferred_result(source: ForeignPtr) -> ForeignPtr {
    let raw = unsafe { ffi_acquire_transferred_result(source.as_ptr()) };
    note_transferred_return();
    mem::forget(source);
    unsafe {
        ForeignPtr::from_raw(raw)
            .unwrap_or_else(|| panic!("reml_ffi_acquire_transferred_result が NULL を返しました"))
    }
}

/// Records the audit field `bridge.status` through an extern call.
///
/// # Errors
///
/// Returns [`AuditError`] if writing the audit log fails.
pub fn record_bridge_with_metadata(
    ctx: &AuditContext,
    event: impl Into<String>,
    meta: &BridgeAuditMetadata<'_>,
    payload: Value,
) -> Result<(), AuditError> {
    record_bridge_status(meta.status);
    ctx.log_bridge_metadata(event, meta, payload)
}

/// Validates capability and audit requirements for an FFI call and records its lifecycle audit events.
///
/// # Errors
///
/// - Returns [`BridgeError::Capability`] if capability validation fails.
/// - Returns [`BridgeError::Security`] if security validation fails.
/// - Returns [`BridgeError::Audit`] if writing the audit log fails.
/// - Returns [`BridgeError::Contract`] if the FFI contract is violated.
pub fn audited_bridge_call<F, R>(
    options: &CallOptions,
    capability_id: &str,
    symbol: &str,
    metadata: &BridgeAuditMetadata<'_>,
    body: F,
) -> Result<R, BridgeError>
where
    F: FnOnce(&AuditContext, &CapabilityDescriptor) -> Result<R, BridgeError>,
{
    let registry = CapabilityRegistry::registry();
    let ctx = options.new_context(symbol).map_err(BridgeError::Audit)?;
    let handle = match registry.verify_capability_handle(
        capability_id,
        options.stage_requirement,
        &options.security_policy.required_effects,
    ) {
        Ok(handle) => handle,
        Err(err) => {
            maybe_log_stage_mismatch(
                &ctx,
                metadata,
                &registry,
                capability_id,
                options.stage_requirement,
                &options.security_policy.required_effects,
                &err,
            )
            .map_err(BridgeError::Audit)?;
            return Err(BridgeError::Capability(err));
        }
    };

    options
        .security_policy
        .verify(handle.descriptor())
        .map_err(BridgeError::Security)?;

    if let Some(violation) = check_contract(metadata) {
        emit_contract_violation(&ctx, metadata, violation.clone()).map_err(BridgeError::Audit)?;
        return Err(BridgeError::Contract(violation));
    }

    let log_payload = json!({
        "capability": handle.descriptor().id,
        "stage": handle.descriptor().stage.to_string(),
        "symbol": symbol,
    });
    record_bridge_with_metadata(&ctx, "ffi.call.start", metadata, log_payload)
        .map_err(BridgeError::Audit)?;

    take_bridge_return_metadata();
    let result = body(&ctx, handle.descriptor());
    let status = match &result {
        Ok(_) => BridgeStatus::Ok,
        Err(_) => BridgeStatus::Failure,
    };
    let end_payload = json!({
        "capability": handle.descriptor().id,
        "stage": handle.descriptor().stage.to_string(),
        "symbol": symbol,
        "status": status.as_str(),
    });
    record_bridge_with_metadata(&ctx, "ffi.call.end", metadata, end_payload)
        .map_err(BridgeError::Audit)?;

    let recorded_return_info = take_bridge_return_metadata();
    let base_return_info = recorded_return_info.unwrap_or(metadata.return_info);
    let failure_return_info = recorded_return_info
        .map(|info| info.with_status(RETURN_FAILURE_STATUS))
        .unwrap_or_else(|| BridgeReturnAuditMetadata::failure(metadata.return_info.ownership));
    let result_return_info = if status == BridgeStatus::Ok {
        base_return_info
    } else {
        failure_return_info
    };
    let result_metadata = metadata.with_return_info(result_return_info);
    let result_payload = json!({
        "capability": handle.descriptor().id,
        "stage": handle.descriptor().stage.to_string(),
        "symbol": symbol,
        "status": status.as_str(),
        "return_status": result_return_info.status,
    });
    record_bridge_with_metadata(&ctx, "ffi.call.result", &result_metadata, result_payload)
        .map_err(BridgeError::Audit)?;

    result
}

/// Errors from a bridge call.
#[derive(Debug)]
pub enum BridgeError {
    /// Capability validation failed.
    Capability(CapabilityError),
    /// Security policy validation failed.
    Security(SecurityError),
    /// Audit logging failed.
    Audit(AuditError),
    /// An FFI contract violation was detected.
    Contract(ContractViolation),
}

impl From<CapabilityError> for BridgeError {
    fn from(err: CapabilityError) -> Self {
        BridgeError::Capability(err)
    }
}

impl From<SecurityError> for BridgeError {
    fn from(err: SecurityError) -> Self {
        BridgeError::Security(err)
    }
}

impl From<AuditError> for BridgeError {
    fn from(err: AuditError) -> Self {
        BridgeError::Audit(err)
    }
}

impl From<ContractViolation> for BridgeError {
    fn from(err: ContractViolation) -> Self {
        BridgeError::Contract(err)
    }
}

impl Display for ForeignPtr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<ForeignPtr ptr={:?}>", self.ptr)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::c_char;

    #[test]
    fn span_length_and_empty() {
        let span = Span::new(3, 7);
        assert_eq!(span.len(), 4);
        assert!(!span.is_empty());

        let reversed = Span::new(10, 5);
        assert_eq!(reversed.start, 10);
        assert_eq!(reversed.end, 10);
        assert!(reversed.is_empty());
    }

    #[test]
    fn runtime_string_metadata_roundtrip() {
        let data = b"bridged\x00";
        let ptr = data.as_ptr() as *const c_char;
        let span = Span::new(0, 7);
        let rt_string =
            unsafe { RuntimeString::from_parts(ptr, 7, span, Ownership::Borrowed).unwrap() };
        let metadata = rt_string.to_bridge_metadata(BridgeAuditMetadataArgs {
            status: BridgeStatus::Borrowed,
            target: "local",
            arch: "x86_64",
            platform: "linux-x64",
            abi: "sysv",
            expected_abi: "sysv",
            symbol: "foo",
            extern_symbol: "foo",
            extern_name: "foo",
            link_name: "foo",
            return_info: BridgeReturnAuditMetadata::pending(Ownership::Borrowed),
        });
        let entries = metadata.as_entries();
        assert_eq!(entries.status, "borrowed");
        assert_eq!(entries.ownership, "borrowed");
        assert_eq!(entries.span.len(), 7);
        assert_eq!(entries.target, "local");
        assert_eq!(entries.arch, "x86_64");
        assert_eq!(entries.return_info.status, "pending");
        assert_eq!(entries.return_info.wrap, "wrap_foreign_ptr");
    }

    #[test]
    fn borrowed_return_metadata_is_tracked() {
        let _ = take_bridge_return_metadata();
        note_borrowed_return();
        let entry =
            take_bridge_return_metadata().expect("borrowed return metadata が記録されているはず");
        assert_eq!(entry.status, RETURN_WRAP_STATUS);
        assert_eq!(entry.wrap, RETURN_WRAP_FN);
        assert_eq!(entry.release_handler, RETURN_RELEASE_HANDLER_NONE);
        assert_eq!(entry.rc_adjustment, RETURN_RC_NONE);
        assert_eq!(entry.ownership, Ownership::Borrowed);
    }

    #[test]
    fn transferred_return_metadata_is_tracked() {
        let _ = take_bridge_return_metadata();
        note_transferred_return();
        let entry = take_bridge_return_metadata()
            .expect("transferred return metadata が記録されているはず");
        assert_eq!(entry.status, RETURN_WRAP_AND_RELEASE_STATUS);
        assert_eq!(entry.wrap, RETURN_WRAP_FN);
        assert_eq!(entry.release_handler, RETURN_RELEASE_HANDLER_DEC_REF);
        assert_eq!(entry.rc_adjustment, RETURN_RC_DEC_REF);
        assert_eq!(entry.ownership, Ownership::Transferred);
    }

    #[cfg(feature = "runtime_support")]
    #[test]
    fn runtime_support_root_aliases_use_runtime_capability_types() {
        let descriptor = CapabilityDescriptor::new(
            "ffi.runtime-support",
            StageId::Beta,
            ["ffi", "audit"],
            CapabilityProvider::Core,
        );
        let policy =
            SecurityPolicy::new(StageRequirement::Exact(StageId::Beta), vec!["ffi".into()]);

        policy
            .verify(&descriptor)
            .expect("runtime_support の root alias から security verify できるはず");
        assert!(descriptor.effect_scope().contains("audit"));
        assert!(descriptor.metadata().last_verified_at.is_none());
    }
}
