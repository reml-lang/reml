//! Phase A public API for `std.interop.c.raw`.
//!
//! Provides the initial bounds checking, diagnostic, and audit contracts for raw pointer operations.

use std::collections::BTreeMap;
use std::ffi::{c_char, c_void, CStr};
use std::fmt;
use std::marker::PhantomData;
use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use once_cell::sync::Lazy;
use reml_contracts::execution::{
    C_BORROW_CAPABILITY_ID, C_BORROW_GRANT_ENV, C_BORROW_REQUIRED_STAGE,
};
use reml_mir::CapabilityStage;
use serde_json::{Map, Value};
use time::OffsetDateTime;

use crate::audit::{AuditEnvelope, AuditEvent, AuditEventKind};

mod c_array;
mod extern_pointer;

static CORE_UNSAFE_AUDIT_EVENTS: Lazy<Mutex<Vec<AuditEvent>>> =
    Lazy::new(|| Mutex::new(Vec::new()));
static RAW_MEMORY_REGISTRY: Lazy<RawMemoryRegistry> = Lazy::new(RawMemoryRegistry::new);
static RAW_POINTER_HANDLE_COUNTER: AtomicU64 = AtomicU64::new(1);
static RAW_POINTER_HANDLES: Lazy<Mutex<BTreeMap<usize, RawPointerToken>>> =
    Lazy::new(|| Mutex::new(BTreeMap::new()));
static C_BORROW_LAUNCH_GRANT: OnceLock<Option<CapabilityStage>> = OnceLock::new();

#[cfg(target_pointer_width = "64")]
const RAW_POINTER_HANDLE_PREFIX: usize = 0x524D_0000_0000_0000;
#[cfg(target_pointer_width = "64")]
const RAW_POINTER_HANDLE_MASK: usize = 0x0000_FFFF_FFFF_FFFF;
#[cfg(target_pointer_width = "32")]
const RAW_POINTER_HANDLE_PREFIX: usize = 0x524D_0000;
#[cfg(target_pointer_width = "32")]
const RAW_POINTER_HANDLE_MASK: usize = 0x0000_FFFF;

/// Schema version of the raw pointer token ABI.
pub const RAW_POINTER_TOKEN_SCHEMA_V1: u64 = 1;
/// Schema version of the raw type layout ABI.
pub const RAW_TYPE_LAYOUT_SCHEMA_V1: u64 = 1;
/// Schema version of the raw type layout ABI with a carrier discriminator.
pub const RAW_TYPE_LAYOUT_SCHEMA_V2: u64 = 2;
/// Read discriminator for the raw access ABI.
pub const RAW_ACCESS_READ_V1: u32 = 0;
/// Write discriminator for the raw access ABI.
pub const RAW_ACCESS_WRITE_V1: u32 = 1;

/// Fixed-width, generation-tagged provenance token for version 1 of the C ABI.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawPointerTokenV1 {
    /// ABI schema version.
    pub schema_version: u64,
    /// Target address. Convert to the host `usize` with a checked conversion before use.
    pub address: u64,
    /// Allocation identity issued by the registry.
    pub allocation_id: u64,
    /// Generation that distinguishes revoked and reused allocations.
    pub generation: u64,
}

/// Fixed 32-byte type layout descriptor for version 1 of the C ABI.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawTypeLayoutV1 {
    /// ABI schema version.
    pub schema_version: u64,
    /// Value size in bytes.
    pub size: u64,
    /// ABI alignment.
    pub align: u64,
    /// Whether a canonical `Copy` witness exists.
    pub copyable: u8,
    /// Reserved for compatible extensions. Must be zero in v1.
    pub reserved: [u8; 7],
}

/// Fixed 32-byte type layout descriptor with a carrier for version 2 of the C ABI.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawTypeLayoutV2 {
    /// ABI schema version.
    pub schema_version: u64,
    /// Value size in bytes.
    pub size: u64,
    /// ABI alignment.
    pub align: u64,
    /// Whether a canonical `Copy` witness exists.
    pub copyable: u8,
    /// runtime result/value carrier discriminator.
    pub carrier_kind: u8,
    /// Reserved field. Must be zero in v2.
    pub reserved: [u8; 6],
}

/// Error kinds for the initial `std.interop.c.raw` API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsafeErrorKind {
    /// Null pointer.
    NullPointer,
    /// Out-of-bounds access.
    OutOfBounds,
    /// Misaligned access.
    InvalidAlignment,
    /// Use after free.
    UseAfterFree,
    /// Double free.
    DoubleFree,
    /// Memory leak.
    MemoryLeak,
}

/// Source location for diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeLocation {
    /// Module name.
    pub module: Option<String>,
    /// One-based line number.
    pub line: Option<u32>,
    /// One-based column number.
    pub column: Option<u32>,
}

/// Public error for the initial `std.interop.c.raw` API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsafeError {
    /// Error kind.
    pub kind: UnsafeErrorKind,
    /// Message.
    pub message: String,
    /// Error location.
    pub location: Option<CodeLocation>,
}

impl UnsafeError {
    fn new(kind: UnsafeErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            location: None,
        }
    }

    /// Converts the error kind to the diagnostic code defined by the specification.
    pub fn diagnostic_code(&self) -> Option<&'static str> {
        match self.kind {
            UnsafeErrorKind::OutOfBounds => Some("unsafe.span.out_of_bounds"),
            _ => None,
        }
    }
}

impl fmt::Display for UnsafeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for UnsafeError {}

/// Target-specific type layout information passed to raw memory operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawTypeLayout {
    /// Value size in bytes. Zero is valid for zero-sized types.
    pub size: usize,
    /// ABI alignment. Must be a nonzero power of two.
    pub align: usize,
    /// Whether a canonical `Copy` witness exists.
    pub copyable: bool,
}

impl RawTypeLayout {
    /// Builds the layout information used by the Rust reference implementation.
    pub fn of<T>(copyable: bool) -> Self {
        Self {
            size: std::mem::size_of::<T>(),
            align: std::mem::align_of::<T>(),
            copyable,
        }
    }

    fn validate(self, operation: &str, require_copy: bool) -> Result<Self, UnsafeError> {
        if self.align == 0 || !self.align.is_power_of_two() {
            return Err(UnsafeError::new(
                UnsafeErrorKind::InvalidAlignment,
                format!("invalid type layout alignment in {operation}"),
            ));
        }
        if require_copy && !self.copyable {
            return Err(UnsafeError::new(
                UnsafeErrorKind::InvalidAlignment,
                format!("missing Copy witness in {operation}"),
            ));
        }
        Ok(self)
    }
}

/// Generation-tagged provenance token distinct from a plain address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawPointerToken {
    /// Address to be accessed.
    pub address: usize,
    /// Allocation identity issued by the runtime registry.
    pub allocation_id: u64,
    /// Generation that distinguishes revoked and reused allocations.
    pub generation: u64,
}

/// Raw memory access permission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawAccess {
    /// Read initialized bytes.
    Read,
    /// Write writable bytes.
    Write,
}

#[derive(Debug, Clone, Copy)]
struct RawAllocation {
    base: usize,
    byte_len: usize,
    initialized_len: usize,
    generation: u64,
    readable: bool,
    writable: bool,
    live: bool,
    thread: std::thread::ThreadId,
    c_struct: Option<&'static [u8]>,
}

/// Registry of raw pointer allocation identity, lifetime, permissions, and initialized ranges.
#[derive(Debug, Default)]
pub struct RawMemoryRegistry {
    next_id: AtomicU64,
    allocations: Mutex<BTreeMap<u64, RawAllocation>>,
}

impl RawMemoryRegistry {
    /// Creates an empty registry.
    pub fn new() -> Self {
        Self {
            next_id: AtomicU64::new(1),
            allocations: Mutex::new(BTreeMap::new()),
        }
    }

    /// Registers the live range of a borrow or a foreign allocation.
    pub fn register(
        &self,
        base: usize,
        byte_len: usize,
        initialized_len: usize,
        readable: bool,
        writable: bool,
    ) -> Result<RawPointerToken, UnsafeError> {
        validate_non_null_address(base, "raw memory registration")?;
        if initialized_len > byte_len || base.checked_add(byte_len).is_none() {
            return Err(UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "invalid raw memory registration range",
            ));
        }
        let allocation_id = self.next_id.fetch_add(1, Ordering::Relaxed).max(1);
        let generation = 1;
        self.allocations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(
                allocation_id,
                RawAllocation {
                    base,
                    byte_len,
                    initialized_len,
                    generation,
                    readable,
                    writable,
                    live: true,
                    thread: std::thread::current().id(),
                    c_struct: None,
                },
            );
        Ok(RawPointerToken {
            address: base,
            allocation_id,
            generation,
        })
    }

    /// Revokes the token and rejects subsequent access as use after free.
    pub fn revoke(&self, token: RawPointerToken) -> Result<(), UnsafeError> {
        let mut allocations = self
            .allocations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(allocation) = allocations.get_mut(&token.allocation_id) else {
            return Err(UnsafeError::new(
                UnsafeErrorKind::UseAfterFree,
                "unknown raw pointer provenance",
            ));
        };
        if !allocation.live && allocation.generation == token.generation.saturating_add(1) {
            return Err(UnsafeError::new(
                UnsafeErrorKind::DoubleFree,
                "raw pointer provenance was already revoked",
            ));
        }
        if allocation.generation != token.generation || !allocation.live {
            return Err(UnsafeError::new(
                UnsafeErrorKind::UseAfterFree,
                "stale raw pointer provenance",
            ));
        }
        allocation.live = false;
        allocation.generation = allocation.generation.saturating_add(1);
        Ok(())
    }

    /// Derives a token with the same allocation identity.
    pub fn offset(
        &self,
        token: RawPointerToken,
        byte_offset: usize,
    ) -> Result<RawPointerToken, UnsafeError> {
        let allocations = self
            .allocations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(allocation) = allocations.get(&token.allocation_id) else {
            return Err(UnsafeError::new(
                UnsafeErrorKind::UseAfterFree,
                "unknown raw pointer provenance",
            ));
        };
        if !allocation.live || allocation.generation != token.generation {
            return Err(UnsafeError::new(
                UnsafeErrorKind::UseAfterFree,
                "stale raw pointer provenance",
            ));
        }
        let current_offset = token.address.checked_sub(allocation.base).ok_or_else(|| {
            UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw pointer precedes allocation",
            )
        })?;
        let next_offset = current_offset.checked_add(byte_offset).ok_or_else(|| {
            UnsafeError::new(UnsafeErrorKind::OutOfBounds, "raw pointer offset overflow")
        })?;
        if next_offset > allocation.byte_len {
            return Err(UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw pointer offset exceeds allocation",
            ));
        }
        let address = allocation.base.checked_add(next_offset).ok_or_else(|| {
            UnsafeError::new(UnsafeErrorKind::OutOfBounds, "raw pointer address overflow")
        })?;
        Ok(RawPointerToken { address, ..token })
    }

    /// Checks provenance and lifetime, then validates the byte range independently of permission or initialization.
    pub fn validate_range(
        &self,
        token: RawPointerToken,
        byte_offset: usize,
        byte_len: usize,
    ) -> Result<usize, UnsafeError> {
        let allocations = self
            .allocations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(allocation) = allocations.get(&token.allocation_id) else {
            return Err(UnsafeError::new(
                UnsafeErrorKind::UseAfterFree,
                "unknown raw pointer provenance",
            ));
        };
        if !allocation.live || allocation.generation != token.generation {
            return Err(UnsafeError::new(
                UnsafeErrorKind::UseAfterFree,
                "stale raw pointer provenance",
            ));
        }
        let token_offset = token.address.checked_sub(allocation.base).ok_or_else(|| {
            UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw pointer precedes allocation",
            )
        })?;
        let start = token_offset.checked_add(byte_offset).ok_or_else(|| {
            UnsafeError::new(UnsafeErrorKind::OutOfBounds, "raw pointer offset overflow")
        })?;
        let end = start.checked_add(byte_len).ok_or_else(|| {
            UnsafeError::new(UnsafeErrorKind::OutOfBounds, "raw memory range overflow")
        })?;
        if end > allocation.byte_len {
            return Err(UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw memory range exceeds allocation",
            ));
        }
        allocation.base.checked_add(start).ok_or_else(|| {
            UnsafeError::new(UnsafeErrorKind::OutOfBounds, "raw memory address overflow")
        })
    }

    /// Checks provenance, lifetime, range, permission, initialization, alignment, and the `Copy` witness before dereferencing.
    pub fn validate(
        &self,
        token: RawPointerToken,
        byte_offset: usize,
        element_count: usize,
        layout: RawTypeLayout,
        access: RawAccess,
        require_copy: bool,
    ) -> Result<usize, UnsafeError> {
        self.validate_with_alignment(
            token,
            byte_offset,
            element_count,
            layout,
            access,
            require_copy,
            true,
        )
    }

    fn validate_call_borrow(
        &self,
        token: RawPointerToken,
        layout: RawTypeLayout,
    ) -> Result<usize, UnsafeError> {
        self.validate_call_region(token, layout, 1)
    }

    fn validate_call_region(
        &self,
        token: RawPointerToken,
        layout: RawTypeLayout,
        count: usize,
    ) -> Result<usize, UnsafeError> {
        let current = std::thread::current().id();
        let local = self
            .allocations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&token.allocation_id)
            .is_some_and(|allocation| allocation.thread == current);
        if !local {
            return Err(UnsafeError::new(
                UnsafeErrorKind::UseAfterFree,
                "FFI borrow is outside the registering thread",
            ));
        }
        self.validate(token, 0, count, layout, RawAccess::Read, true)
    }

    /// Validates raw access with the caller's explicit alignment policy.
    #[expect(
        clippy::too_many_arguments,
        reason = "raw memory validation keeps each ABI precondition explicit at the call site"
    )]
    fn validate_with_alignment(
        &self,
        token: RawPointerToken,
        byte_offset: usize,
        element_count: usize,
        layout: RawTypeLayout,
        access: RawAccess,
        require_copy: bool,
        require_alignment: bool,
    ) -> Result<usize, UnsafeError> {
        let layout = layout.validate("raw memory access", require_copy)?;
        let allocations = self
            .allocations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(allocation) = allocations.get(&token.allocation_id) else {
            return Err(UnsafeError::new(
                UnsafeErrorKind::UseAfterFree,
                "unknown raw pointer provenance",
            ));
        };
        if !allocation.live || allocation.generation != token.generation {
            return Err(UnsafeError::new(
                UnsafeErrorKind::UseAfterFree,
                "stale raw pointer provenance",
            ));
        }
        let token_offset = token.address.checked_sub(allocation.base).ok_or_else(|| {
            UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw pointer precedes allocation",
            )
        })?;
        let start = token_offset.checked_add(byte_offset).ok_or_else(|| {
            UnsafeError::new(UnsafeErrorKind::OutOfBounds, "raw pointer offset overflow")
        })?;
        let byte_count = layout.size.checked_mul(element_count).ok_or_else(|| {
            UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw memory byte length overflow",
            )
        })?;
        let end = start.checked_add(byte_count).ok_or_else(|| {
            UnsafeError::new(UnsafeErrorKind::OutOfBounds, "raw memory range overflow")
        })?;
        if end > allocation.byte_len {
            return Err(UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw memory access exceeds allocation",
            ));
        }
        match access {
            RawAccess::Read if !allocation.readable || end > allocation.initialized_len => {
                return Err(UnsafeError::new(
                    UnsafeErrorKind::OutOfBounds,
                    "raw memory read is not permitted or initialized",
                ));
            }
            RawAccess::Write if !allocation.writable => {
                return Err(UnsafeError::new(
                    UnsafeErrorKind::OutOfBounds,
                    "raw memory write is not permitted",
                ));
            }
            RawAccess::Read | RawAccess::Write => {}
        }
        let address = allocation.base.checked_add(start).ok_or_else(|| {
            UnsafeError::new(UnsafeErrorKind::OutOfBounds, "raw memory address overflow")
        })?;
        if require_alignment && !address.is_multiple_of(layout.align) {
            return Err(UnsafeError::new(
                UnsafeErrorKind::InvalidAlignment,
                "raw memory access is misaligned",
            ));
        }
        Ok(address)
    }

    /// Extends the initialized prefix after a successful write.
    fn commit_initialized(
        &self,
        token: RawPointerToken,
        byte_len: usize,
    ) -> Result<(), UnsafeError> {
        let mut allocations = self
            .allocations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(allocation) = allocations.get_mut(&token.allocation_id) else {
            return Err(UnsafeError::new(
                UnsafeErrorKind::UseAfterFree,
                "unknown raw pointer provenance",
            ));
        };
        if !allocation.live || allocation.generation != token.generation {
            return Err(UnsafeError::new(
                UnsafeErrorKind::UseAfterFree,
                "stale raw pointer provenance",
            ));
        }
        let start = token.address.checked_sub(allocation.base).ok_or_else(|| {
            UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw pointer precedes allocation",
            )
        })?;
        let end = start.checked_add(byte_len).ok_or_else(|| {
            UnsafeError::new(UnsafeErrorKind::OutOfBounds, "raw memory range overflow")
        })?;
        if start <= allocation.initialized_len {
            allocation.initialized_len = allocation.initialized_len.max(end);
        }
        Ok(())
    }
}

const RAW_MEMORY_SCOPE_MAGIC_V1: u64 = 0x524D_5241_5753_4350; // "RMRAWSCP"

#[derive(Debug)]
struct RawMemoryScopeV1 {
    magic: u64,
    token: RawPointerToken,
    retained_value: *mut c_void,
    array_storage: Option<c_array::ArrayStorage>,
}

impl From<RawPointerToken> for RawPointerTokenV1 {
    fn from(token: RawPointerToken) -> Self {
        Self {
            schema_version: RAW_POINTER_TOKEN_SCHEMA_V1,
            address: u64::try_from(token.address).unwrap_or(u64::MAX),
            allocation_id: token.allocation_id,
            generation: token.generation,
        }
    }
}

fn raw_pointer_token_from_v1(token: RawPointerTokenV1) -> Result<RawPointerToken, UnsafeError> {
    if token.schema_version != RAW_POINTER_TOKEN_SCHEMA_V1 {
        return Err(UnsafeError::new(
            UnsafeErrorKind::UseAfterFree,
            "unsupported raw pointer token schema",
        ));
    }
    let address = usize::try_from(token.address).map_err(|_| {
        UnsafeError::new(
            UnsafeErrorKind::OutOfBounds,
            "raw pointer address exceeds host address width",
        )
    })?;
    Ok(RawPointerToken {
        address,
        allocation_id: token.allocation_id,
        generation: token.generation,
    })
}

fn raw_type_layout_from_v1(layout: RawTypeLayoutV1) -> Result<RawTypeLayout, UnsafeError> {
    if layout.schema_version != RAW_TYPE_LAYOUT_SCHEMA_V1 || layout.reserved != [0; 7] {
        return Err(UnsafeError::new(
            UnsafeErrorKind::InvalidAlignment,
            "unsupported raw type layout schema",
        ));
    }
    let size = usize::try_from(layout.size).map_err(|_| {
        UnsafeError::new(
            UnsafeErrorKind::OutOfBounds,
            "raw type layout size exceeds host address width",
        )
    })?;
    let align = usize::try_from(layout.align).map_err(|_| {
        UnsafeError::new(
            UnsafeErrorKind::InvalidAlignment,
            "raw type layout alignment exceeds host address width",
        )
    })?;
    RawTypeLayout {
        size,
        align,
        copyable: layout.copyable != 0,
    }
    .validate("raw type layout ABI", false)
}

fn raw_access_from_v1(access: u32) -> Result<RawAccess, UnsafeError> {
    match access {
        RAW_ACCESS_READ_V1 => Ok(RawAccess::Read),
        RAW_ACCESS_WRITE_V1 => Ok(RawAccess::Write),
        _ => Err(UnsafeError::new(
            UnsafeErrorKind::OutOfBounds,
            "unknown raw access discriminator",
        )),
    }
}

fn raw_pointer_handle_insert(token: RawPointerToken) -> Result<*mut c_void, UnsafeError> {
    let serial = RAW_POINTER_HANDLE_COUNTER.fetch_add(1, Ordering::Relaxed) as usize;
    let suffix = serial & RAW_POINTER_HANDLE_MASK;
    if suffix == 0 {
        return Err(UnsafeError::new(
            UnsafeErrorKind::MemoryLeak,
            "raw pointer handle space exhausted",
        ));
    }
    let handle = RAW_POINTER_HANDLE_PREFIX | suffix;
    let mut handles = RAW_POINTER_HANDLES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if handles.contains_key(&handle) {
        return Err(UnsafeError::new(
            UnsafeErrorKind::MemoryLeak,
            "raw pointer handle identity collision",
        ));
    }
    handles.insert(handle, token);
    Ok(handle as *mut c_void)
}

fn raw_pointer_handle_resolve(handle: *mut c_void) -> Result<RawPointerToken, UnsafeError> {
    let handle = handle as usize;
    if handle == 0 {
        return Err(UnsafeError::new(
            UnsafeErrorKind::NullPointer,
            "raw pointer handle is null",
        ));
    }
    if handle & !RAW_POINTER_HANDLE_MASK != RAW_POINTER_HANDLE_PREFIX {
        return Err(UnsafeError::new(
            UnsafeErrorKind::UseAfterFree,
            "raw pointer handle prefix is invalid",
        ));
    }
    RAW_POINTER_HANDLES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&handle)
        .copied()
        .ok_or_else(|| {
            UnsafeError::new(UnsafeErrorKind::UseAfterFree, "unknown raw pointer handle")
        })
}

/// Checks whether the registry issued the opaque handle without dereferencing it.
#[no_mangle]
pub extern "C" fn reml_raw_memory_is_handle_v1(handle: *mut c_void) -> bool {
    let handle = handle as usize;
    if handle == 0 || handle & !RAW_POINTER_HANDLE_MASK != RAW_POINTER_HANDLE_PREFIX {
        return false;
    }
    RAW_POINTER_HANDLES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .contains_key(&handle)
}

fn raw_unsafe_error_kind_tag(kind: UnsafeErrorKind) -> i32 {
    match kind {
        UnsafeErrorKind::NullPointer => 0,
        UnsafeErrorKind::OutOfBounds => 1,
        UnsafeErrorKind::InvalidAlignment => 2,
        UnsafeErrorKind::UseAfterFree => 3,
        UnsafeErrorKind::DoubleFree => 4,
        UnsafeErrorKind::MemoryLeak => 5,
    }
}

unsafe fn raw_unsafe_error_result(error: UnsafeError) -> *mut c_void {
    let kind =
        unsafe { crate::reml_adt_new(raw_unsafe_error_kind_tag(error.kind), std::ptr::null_mut()) };
    let message = unsafe { crate::runtime_box_string(&error.message) };
    let no_location = unsafe { crate::reml_adt_new(0, std::ptr::null_mut()) };
    let record = unsafe { crate::runtime_owned_record(vec![kind, message, no_location]) };
    unsafe { crate::reml_result_err_payload(record) }
}

unsafe fn raw_unit_result() -> *mut c_void {
    unsafe { crate::reml_result_ok_payload(std::ptr::null_mut()) }
}

fn raw_flat_layout(size: u64, align: u64, copyable: bool) -> Result<RawTypeLayout, UnsafeError> {
    raw_type_layout_from_v1(RawTypeLayoutV1 {
        schema_version: RAW_TYPE_LAYOUT_SCHEMA_V1,
        size,
        align,
        copyable: u8::from(copyable),
        reserved: [0; 7],
    })
}

unsafe extern "C" fn raw_memory_scope_release_v1(payload: *mut c_void) {
    if payload.is_null() {
        return;
    }
    let scope = unsafe { Box::from_raw(payload.cast::<RawMemoryScopeV1>()) };
    if scope.magic == RAW_MEMORY_SCOPE_MAGIC_V1 {
        let _ = RAW_MEMORY_REGISTRY.revoke(scope.token);
        unsafe { crate::dec_ref(scope.retained_value) };
    }
}

/// Registers a borrow or foreign allocation and returns a token and scope owner.
///
/// `out_scope_owner` is owned. The final `dec_ref` automatically revokes the token.
///
/// # Safety
///
/// `out_token` and `out_scope_owner` must point to valid writable storage for their respective types.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_register_v1(
    base: u64,
    byte_len: u64,
    initialized_len: u64,
    readable: bool,
    writable: bool,
    out_token: *mut RawPointerTokenV1,
    out_scope_owner: *mut *mut c_void,
) -> *mut c_void {
    if out_token.is_null() || out_scope_owner.is_null() {
        return unsafe {
            raw_unsafe_error_result(UnsafeError::new(
                UnsafeErrorKind::NullPointer,
                "raw memory registration output is null",
            ))
        };
    }
    unsafe {
        out_token.write(RawPointerTokenV1 {
            schema_version: 0,
            address: 0,
            allocation_id: 0,
            generation: 0,
        });
        out_scope_owner.write(std::ptr::null_mut());
    }
    let converted = (|| {
        Ok((
            usize::try_from(base).map_err(|_| {
                UnsafeError::new(UnsafeErrorKind::OutOfBounds, "raw base exceeds host width")
            })?,
            usize::try_from(byte_len).map_err(|_| {
                UnsafeError::new(
                    UnsafeErrorKind::OutOfBounds,
                    "raw length exceeds host width",
                )
            })?,
            usize::try_from(initialized_len).map_err(|_| {
                UnsafeError::new(
                    UnsafeErrorKind::OutOfBounds,
                    "raw initialized length exceeds host width",
                )
            })?,
        ))
    })();
    let (base, byte_len, initialized_len) = match converted {
        Ok(values) => values,
        Err(error) => return unsafe { raw_unsafe_error_result(error) },
    };
    let token =
        match RAW_MEMORY_REGISTRY.register(base, byte_len, initialized_len, readable, writable) {
            Ok(token) => token,
            Err(error) => return unsafe { raw_unsafe_error_result(error) },
        };
    let payload = Box::into_raw(Box::new(RawMemoryScopeV1 {
        magic: RAW_MEMORY_SCOPE_MAGIC_V1,
        token,
        retained_value: std::ptr::null_mut(),
        array_storage: None,
    }))
    .cast::<c_void>();
    let owner = unsafe {
        crate::reml_foreign_owner_new(payload, raw_memory_scope_release_v1 as *mut c_void)
    };
    if owner.is_null() {
        unsafe { drop(Box::from_raw(payload.cast::<RawMemoryScopeV1>())) };
        let _ = RAW_MEMORY_REGISTRY.revoke(token);
        return unsafe {
            raw_unsafe_error_result(UnsafeError::new(
                UnsafeErrorKind::MemoryLeak,
                "raw memory scope owner allocation failed",
            ))
        };
    }
    unsafe {
        out_token.write(token.into());
        out_scope_owner.write(owner);
        raw_unit_result()
    }
}

/// Derives a token with the same allocation identity.
///
/// # Safety
///
/// `out_token` must point to valid writable storage for a `RawPointerTokenV1`.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_offset_v1(
    token: RawPointerTokenV1,
    byte_offset: u64,
    out_token: *mut RawPointerTokenV1,
) -> *mut c_void {
    if out_token.is_null() {
        return unsafe {
            raw_unsafe_error_result(UnsafeError::new(
                UnsafeErrorKind::NullPointer,
                "raw offset output is null",
            ))
        };
    }
    let outcome = raw_pointer_token_from_v1(token).and_then(|token| {
        let offset = usize::try_from(byte_offset).map_err(|_| {
            UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw offset exceeds host width",
            )
        })?;
        RAW_MEMORY_REGISTRY.offset(token, offset)
    });
    match outcome {
        Ok(derived) => unsafe {
            out_token.write(derived.into());
            raw_unit_result()
        },
        Err(error) => unsafe { raw_unsafe_error_result(error) },
    }
}

/// Validates the access before dereferencing and writes the checked address only on success.
///
/// # Safety
///
/// `out_address` must point to valid writable storage for a `u64`.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_validate_v1(
    token: RawPointerTokenV1,
    byte_offset: u64,
    element_count: u64,
    layout: RawTypeLayoutV1,
    access: u32,
    require_copy: bool,
    out_address: *mut u64,
) -> *mut c_void {
    if out_address.is_null() {
        return unsafe {
            raw_unsafe_error_result(UnsafeError::new(
                UnsafeErrorKind::NullPointer,
                "raw validation output is null",
            ))
        };
    }
    unsafe { out_address.write(0) };
    let outcome = (|| {
        let token = raw_pointer_token_from_v1(token)?;
        let byte_offset = usize::try_from(byte_offset).map_err(|_| {
            UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw offset exceeds host width",
            )
        })?;
        let element_count = usize::try_from(element_count).map_err(|_| {
            UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw element count exceeds host width",
            )
        })?;
        let layout = raw_type_layout_from_v1(layout)?;
        let access = raw_access_from_v1(access)?;
        RAW_MEMORY_REGISTRY.validate(
            token,
            byte_offset,
            element_count,
            layout,
            access,
            require_copy,
        )
    })();
    match outcome {
        Ok(address) => unsafe {
            out_address.write(u64::try_from(address).unwrap_or(u64::MAX));
            raw_unit_result()
        },
        Err(error) => unsafe { raw_unsafe_error_result(error) },
    }
}

/// Explicitly revokes the token. Revocation after releasing the scope owner returns `Err`.
///
/// # Safety
///
/// The caller must release the returned owned `Result` exactly once.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_revoke_v1(token: RawPointerTokenV1) -> *mut c_void {
    match raw_pointer_token_from_v1(token).and_then(|token| RAW_MEMORY_REGISTRY.revoke(token)) {
        Ok(()) => unsafe { raw_unit_result() },
        Err(error) => unsafe { raw_unsafe_error_result(error) },
    }
}

/// Registers an opaque handle that can be stored in the backend's LLVM `ptr` representation.
///
/// # Safety
///
/// `out_handle` and `out_scope_owner` must point to valid writable storage for pointers.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_register_handle_v1(
    base: u64,
    byte_len: u64,
    initialized_len: u64,
    readable: bool,
    writable: bool,
    out_handle: *mut *mut c_void,
    out_scope_owner: *mut *mut c_void,
) -> *mut c_void {
    unsafe {
        register_raw_handle(
            base, byte_len, initialized_len, readable, writable, None, out_handle, out_scope_owner,
        )
    }
}

/// C 構造体の型名を結び付けた、読み取り専用のハンドルを登録する。
///
/// # Safety
///
/// 型名は静的に確保された `identity_length` バイトの領域を指すこと。
/// 出力ポインタは有効な書き込み先を指すこと。
/// `value_owner` は登録領域を保持している参照カウント付きの構造体を指すこと。
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_register_c_struct_handle_v1(
    base: u64,
    size: u64,
    identity: *const u8,
    identity_length: usize,
    value_owner: *mut c_void,
    out_handle: *mut *mut c_void,
    out_scope_owner: *mut *mut c_void,
) -> *mut c_void {
    let identity = unsafe { std::slice::from_raw_parts(identity, identity_length) };
    unsafe {
        register_raw_handle(
            base, size, size, true, false, Some((identity, value_owner)), out_handle, out_scope_owner,
        )
    }
}

#[allow(clippy::too_many_arguments, reason = "既存の ABI と C 構造体の登録で出力と領域検査を共有する")]
pub(crate) unsafe fn register_raw_handle(
    base: u64,
    byte_len: u64,
    initialized_len: u64,
    readable: bool,
    writable: bool,
    c_struct: Option<(&'static [u8], *mut c_void)>,
    out_handle: *mut *mut c_void,
    out_scope_owner: *mut *mut c_void,
) -> *mut c_void {
    if out_handle.is_null() || out_scope_owner.is_null() {
        return unsafe {
            raw_unsafe_error_result(UnsafeError::new(
                UnsafeErrorKind::NullPointer,
                "raw handle registration output is null",
            ))
        };
    }
    unsafe {
        out_handle.write(std::ptr::null_mut());
        out_scope_owner.write(std::ptr::null_mut());
    }
    let mut token = RawPointerTokenV1 {
        schema_version: 0,
        address: 0,
        allocation_id: 0,
        generation: 0,
    };
    let registered = unsafe {
        reml_raw_memory_register_v1(
            base,
            byte_len,
            initialized_len,
            readable,
            writable,
            &mut token,
            out_scope_owner,
        )
    };
    if unsafe { crate::reml_is_ctor_tag(registered, crate::RESULT_TAG_ERR) } {
        return registered;
    }
    let token = match raw_pointer_token_from_v1(token) {
        Ok(token) => token,
        Err(error) => {
            unsafe {
                crate::dec_ref(registered);
                crate::dec_ref(out_scope_owner.read());
                out_scope_owner.write(std::ptr::null_mut());
            }
            return unsafe { raw_unsafe_error_result(error) };
        }
    };
    if let Some((identity, value_owner)) = c_struct {
        unsafe {
            let scope_owner = out_scope_owner.read();
            let scope = crate::reml_foreign_owner_payload(scope_owner).cast::<RawMemoryScopeV1>();
            crate::inc_ref(value_owner);
            (*scope).retained_value = value_owner;
        }
        RAW_MEMORY_REGISTRY
            .allocations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get_mut(&token.allocation_id)
            .expect("公開前の raw memory 登録")
            .c_struct = Some(identity);
    }
    match raw_pointer_handle_insert(token) {
        Ok(handle) => {
            unsafe { out_handle.write(handle) };
            registered
        }
        Err(error) => {
            unsafe {
                crate::dec_ref(registered);
                crate::dec_ref(out_scope_owner.read());
                out_scope_owner.write(std::ptr::null_mut());
            }
            unsafe { raw_unsafe_error_result(error) }
        }
    }
}

/// Derives an opaque handle with the same provenance.
///
/// # Safety
///
/// `out_handle` must point to valid writable storage for a pointer.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_offset_handle_v1(
    handle: *mut c_void,
    byte_offset: u64,
    out_handle: *mut *mut c_void,
) -> *mut c_void {
    if out_handle.is_null() {
        return unsafe {
            raw_unsafe_error_result(UnsafeError::new(
                UnsafeErrorKind::NullPointer,
                "raw offset handle output is null",
            ))
        };
    }
    unsafe { out_handle.write(std::ptr::null_mut()) };
    let outcome = raw_pointer_handle_resolve(handle).and_then(|token| {
        let byte_offset = usize::try_from(byte_offset).map_err(|_| {
            UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw offset exceeds host width",
            )
        })?;
        RAW_MEMORY_REGISTRY
            .offset(token, byte_offset)
            .and_then(raw_pointer_handle_insert)
    });
    match outcome {
        Ok(derived) => unsafe {
            out_handle.write(derived);
            raw_unit_result()
        },
        Err(error) => unsafe { raw_unsafe_error_result(error) },
    }
}

/// Resolves the opaque handle to its token and validates access without dereferencing the handle.
///
/// # Safety
///
/// `out_address` must point to valid writable storage for a `u64`.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_validate_handle_v1(
    handle: *mut c_void,
    byte_offset: u64,
    element_count: u64,
    layout: RawTypeLayoutV1,
    access: u32,
    require_copy: bool,
    out_address: *mut u64,
) -> *mut c_void {
    if out_address.is_null() {
        return unsafe {
            raw_unsafe_error_result(UnsafeError::new(
                UnsafeErrorKind::NullPointer,
                "raw handle validation output is null",
            ))
        };
    }
    unsafe { out_address.write(0) };
    let outcome = (|| {
        let token = raw_pointer_handle_resolve(handle)?;
        let byte_offset = usize::try_from(byte_offset).map_err(|_| {
            UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw offset exceeds host width",
            )
        })?;
        let element_count = usize::try_from(element_count).map_err(|_| {
            UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw element count exceeds host width",
            )
        })?;
        RAW_MEMORY_REGISTRY.validate(
            token,
            byte_offset,
            element_count,
            raw_type_layout_from_v1(layout)?,
            raw_access_from_v1(access)?,
            require_copy,
        )
    })();
    match outcome {
        Ok(address) => unsafe {
            out_address.write(u64::try_from(address).unwrap_or(u64::MAX));
            raw_unit_result()
        },
        Err(error) => unsafe { raw_unsafe_error_result(error) },
    }
}

pub(crate) fn raw_call_borrow(handle: *mut c_void, size: u64, align: u64) -> Result<usize, UnsafeError> {
    let token = raw_pointer_handle_resolve(handle)?;
    RAW_MEMORY_REGISTRY.validate_call_borrow(token, raw_flat_layout(size, align, true)?)
}

pub(crate) fn raise_ffi_borrow_panic(message: &'static str) {
    extern "C" {
        fn reml_panic_raise(data: *const u8, length: i64);
    }
    // Pass strings with static storage to the panic ABI because it retains them.
    unsafe { reml_panic_raise(message.as_ptr(), message.len() as i64) };
}

/// # Safety
/// The caller must supply a byte in initialized C structure storage.
#[no_mangle]
pub unsafe extern "C" fn reml_c_struct_load_bool_v1(address: *const u8) -> bool {
    let byte = unsafe { address.read() };
    if byte > 1 {
        raise_ffi_borrow_panic("E7201: C 構造体の _Bool フィールドが無効です");
    }
    byte == 1
}

/// C ABIの起動ラッパーが、モジュールの初期化や利用者コードより先に呼ぶ。
#[no_mangle]
pub extern "C" fn reml_capture_c_borrow_grant_v1() {
    C_BORROW_LAUNCH_GRANT.get_or_init(|| {
        let grant = std::env::var(C_BORROW_GRANT_ENV).ok()?;
        let (id, stage) = grant.split_once('@')?;
        (id == C_BORROW_CAPABILITY_ID).then_some(())?;
        CapabilityStage::parse(stage)
    });
}

pub(crate) fn require_c_borrow_grant() -> bool {
    let actual = C_BORROW_LAUNCH_GRANT.get().copied().flatten();
    if actual.is_some_and(|stage| stage >= C_BORROW_REQUIRED_STAGE) {
        return true;
    }

    extern "C" {
        fn reml_panic_raise_capability_denied_v1(
            id: *const c_char,
            required_stage: *const c_char,
            actual_stage: *const c_char,
        );
    }
    fn stage_label(stage: CapabilityStage) -> &'static CStr {
        match stage {
            CapabilityStage::Experimental => c"experimental",
            CapabilityStage::Beta => c"beta",
            CapabilityStage::Stable => c"stable",
        }
    }
    let actual_stage = actual.map_or(std::ptr::null(), |stage| stage_label(stage).as_ptr());
    unsafe {
        reml_panic_raise_capability_denied_v1(
            c"ffi".as_ptr(),
            stage_label(C_BORROW_REQUIRED_STAGE).as_ptr(),
            actual_stage,
        );
    }
    false
}

/// Registers a compiler-owned local `Copy` value for read-only access.
///
/// # Safety
/// The `size` bytes at `base` must be initialized and valid for the returned owner's lifetime.
/// `scope` must be valid writable storage initialized to null by the caller.
/// Pass the same slot to `reml_raw_memory_release_call_borrows_v1` on scope exit.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_register_call_borrow_v1(
    base: u64,
    size: u64,
    scope: *mut *mut c_void,
) -> *mut c_void {
    let mut handle = std::ptr::null_mut();
    let mut owner = std::ptr::null_mut();
    let result = unsafe {
        reml_raw_memory_register_handle_v1(base, size, size, true, false, &mut handle, &mut owner)
    };
    unsafe { crate::dec_ref(result) };
    if handle.is_null() {
        raise_ffi_borrow_panic("E7201: FFI borrowed pointer registration failed");
        return handle;
    }
    unsafe { reml_raw_memory_track_scope_owner_v1(scope, owner) };
    handle
}

/// Transfers ownership of the registered owner to the caller's lexical scope.
///
/// # Safety
/// `scope` must either point to a slot initialized to null or be the valid slot used to register the borrow.
/// `owner` must be null or an unreleased owner returned by registration.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_track_scope_owner_v1(
    scope: *mut *mut c_void,
    owner: *mut c_void,
) {
    if owner.is_null() {
        return;
    }
    let scope = unsafe { &mut *scope.cast::<*mut Vec<*mut c_void>>() };
    if scope.is_null() {
        *scope = Box::into_raw(Box::new(Vec::new()));
    }
    unsafe { (**scope).push(owner) };
}

/// Revokes borrows registered in the scope in reverse registration order.
///
/// # Safety
/// `scope` must either point to a slot initialized to null or be the valid slot used to register the borrow.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_release_call_borrows_v1(scope: *mut *mut c_void) {
    let scope = unsafe { &mut *scope.cast::<*mut Vec<*mut c_void>>() };
    let owners = std::mem::replace(scope, std::ptr::null_mut());
    if !owners.is_null() {
        let owners = unsafe { Box::from_raw(owners) };
        for owner in owners.into_iter().rev() {
            unsafe { crate::dec_ref(owner) };
        }
    }
}

/// Releases a compiler-created handle that was used by one C call.
///
/// # Safety
/// Both arguments must come from the same registration. No alias of the handle may have escaped.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_release_transient_handle_v1(
    handle: *mut c_void,
    owner: *mut c_void,
) {
    let token = RAW_POINTER_HANDLES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(&(handle as usize));
    unsafe { crate::dec_ref(owner) };
    if let Some(token) = token {
        let mut allocations = RAW_MEMORY_REGISTRY
            .allocations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if allocations.get(&token.allocation_id).is_some_and(|allocation| {
            !allocation.live && allocation.generation == token.generation.saturating_add(1)
        }) {
            allocations.remove(&token.allocation_id);
        }
    }
}

/// Resolves a handle owned by a scope on the same thread for a read-only C call.
/// On failure, begins a panic and returns null. The caller must skip the C call on null.
#[no_mangle]
pub extern "C" fn reml_raw_memory_borrow_read_handle_v1(
    handle: *mut c_void,
    size: u64,
    align: u64,
) -> *mut c_void {
    if !require_c_borrow_grant() {
        return std::ptr::null_mut();
    }
    match raw_call_borrow(handle, size, align) {
        Ok(address) => address as *mut c_void,
        Err(error) => {
            let message = match error.kind {
                UnsafeErrorKind::NullPointer => "E7201: FFI borrowed pointer is null",
                UnsafeErrorKind::OutOfBounds => "E7201: FFI borrowed pointer range is unreadable",
                UnsafeErrorKind::InvalidAlignment => "E7201: FFI borrowed pointer is misaligned",
                _ => "E7201: FFI borrowed pointer is expired or belongs to another thread",
            };
            raise_ffi_borrow_panic(message);
            std::ptr::null_mut()
        }
    }
}

/// Validates a read-only C argument and its associated length before the C call.
///
/// # Safety
/// `out_address` must be valid writable storage for one pointer.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_borrow_region_v1(
    handle: *mut c_void,
    length: u64,
    element_size: u64,
    align: u64,
    unit: u32,
    empty: u32,
    writable: bool,
    out_address: *mut *mut c_void,
) -> bool {
    let valid_modes = matches!(unit, 0 | 1) && matches!(empty, 0..=2);
    unsafe { out_address.write(std::ptr::null_mut()) };
    if !require_c_borrow_grant() {
        return false;
    }
    if !valid_modes || (length == 0 && empty == 2) {
        raise_ffi_borrow_panic("E7201: C 領域の長さ契約が一致しません");
        return false;
    }
    if length == 0 && empty == 0 {
        return true;
    }
    let address = (|| {
        let size = if unit == 0 { element_size } else { 1 };
        let count = usize::try_from(length).ok()?;
        let size = usize::try_from(size).ok()?;
        isize::try_from(size.checked_mul(count)?).ok()?;
        let layout = raw_flat_layout(size as u64, align, true).ok()?;
        let token = raw_pointer_handle_resolve(handle).ok()?;
        let address = RAW_MEMORY_REGISTRY.validate_call_region(token, layout, count).ok()?;
        if writable {
            RAW_MEMORY_REGISTRY
                .validate(token, 0, count, layout, RawAccess::Write, true)
                .ok()?;
        }
        Some(address)
    })();
    if let Some(address) = address {
        unsafe { out_address.write(address as *mut c_void) };
        true
    } else {
        raise_ffi_borrow_panic("E7201: C 領域の範囲、初期化状態、または生存期間が無効です");
        false
    }
}

/// 同じ構造体型で登録した領域から、C 呼び出しに使う読み取り専用アドレスを得る。
///
/// # Safety
///
/// `identity` は呼び出し中に読み取れる `identity_length` バイトの領域を指すこと。
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_borrow_c_struct_handle_v1(
    handle: *mut c_void,
    size: u64,
    align: u64,
    identity: *const u8,
    identity_length: usize,
) -> *mut c_void {
    if !require_c_borrow_grant() {
        return std::ptr::null_mut();
    }
    let identity = unsafe { std::slice::from_raw_parts(identity, identity_length) };
    let address = raw_pointer_handle_resolve(handle).and_then(|token| {
        let matches_type = RAW_MEMORY_REGISTRY
            .allocations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&token.allocation_id)
            .is_some_and(|entry| {
                entry.base == token.address
                    && u64::try_from(entry.byte_len) == Ok(size)
                    && entry.c_struct == Some(identity)
            });
        if !matches_type {
            return Err(UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "C 構造体借用の型または配置が一致しません",
            ));
        }
        RAW_MEMORY_REGISTRY.validate_call_borrow(token, raw_flat_layout(size, align, true)?)
    });
    match address {
        Ok(address) => address as *mut c_void,
        Err(_) => {
            raise_ffi_borrow_panic("E7201: C 構造体借用の型、配置、または生存期間が無効です");
            std::ptr::null_mut()
        }
    }
}

/// Resolves the value of a pointer operand used by inline assembly to a machine address.
///
/// A live handle becomes its registered address. Any other value is already an address and is
/// returned unchanged. An expired handle begins a panic and returns null.
#[no_mangle]
pub extern "C" fn reml_raw_memory_asm_address_v1(value: *mut c_void) -> *mut c_void {
    if value as usize & !RAW_POINTER_HANDLE_MASK != RAW_POINTER_HANDLE_PREFIX {
        return value;
    }
    match raw_pointer_handle_resolve(value)
        .and_then(|token| RAW_MEMORY_REGISTRY.validate_range(token, 0, 0))
    {
        Ok(address) => address as *mut c_void,
        Err(_) => {
            raise_ffi_borrow_panic("E7201: inline_asm pointer is expired or belongs to another thread");
            std::ptr::null_mut()
        }
    }
}

/// Converts the underlying address of an opaque handle to an owned `Str` without accessing the pointee.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_debug_repr_handle_v1(handle: *mut c_void) -> *mut c_void {
    let address = raw_pointer_handle_resolve(handle)
        .map(|token| token.address)
        .unwrap_or(handle as usize);
    unsafe { crate::runtime_box_string(&format!("0x{address:x}")) }
}

/// Checks whether a live handle's address satisfies the layout alignment without accessing the pointee.
#[no_mangle]
pub extern "C" fn reml_raw_memory_check_alignment_handle_v1(
    handle: *mut c_void,
    align: u64,
) -> bool {
    let outcome = (|| {
        let token = raw_pointer_handle_resolve(handle)?;
        let align = usize::try_from(align).map_err(|_| {
            UnsafeError::new(
                UnsafeErrorKind::InvalidAlignment,
                "raw alignment exceeds host width",
            )
        })?;
        if align == 0 || !align.is_power_of_two() {
            return Err(UnsafeError::new(
                UnsafeErrorKind::InvalidAlignment,
                "invalid raw alignment",
            ));
        }
        let address = RAW_MEMORY_REGISTRY.validate_range(token, 0, 0)?;
        Ok::<_, UnsafeError>(address.is_multiple_of(align))
    })();
    outcome.unwrap_or(false)
}

/// Checks explicit bounds and the registered allocation range before memory access.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_bounds_check_handle_v1(
    handle: *mut c_void,
    offset: i64,
    lower: u64,
    upper: u64,
) -> *mut c_void {
    let outcome = (|| {
        let token = raw_pointer_handle_resolve(handle)?;
        if lower > upper || offset < 0 {
            return Err(UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "invalid raw bounds range",
            ));
        }
        let position = u64::try_from(offset).map_err(|_| {
            UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw bounds offset is negative",
            )
        })?;
        if position < lower || position >= upper {
            return Err(UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                format!("offset {offset} outside [{lower}, {upper})"),
            ));
        }
        let byte_offset = usize::try_from(position).map_err(|_| {
            UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw bounds offset exceeds host width",
            )
        })?;
        RAW_MEMORY_REGISTRY.validate_range(token, byte_offset, 1)?;
        Ok(())
    })();
    match outcome {
        Ok(()) => unsafe { raw_unit_result() },
        Err(error) => unsafe { raw_unsafe_error_result(error) },
    }
}

/// Validates the opaque handle, reads a `Copy` value, and returns an owned `Result<T, UnsafeError>`.
///
/// `value_kind`: 0=Bool, 1=64-bit integer, 2=64-bit float, 3=opaque raw handle.
/// `reml_raw_memory_is_handle_v1` excludes handle payloads from reference counting.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_read_handle_v1(
    handle: *mut c_void,
    size: u64,
    align: u64,
    copyable: bool,
    value_kind: u32,
) -> *mut c_void {
    let outcome = (|| {
        let token = raw_pointer_handle_resolve(handle)?;
        let layout = raw_flat_layout(size, align, copyable)?;
        let address = RAW_MEMORY_REGISTRY.validate(token, 0, 1, layout, RawAccess::Read, true)?;
        match value_kind {
            0 if layout.size == std::mem::size_of::<bool>() => unsafe {
                Ok(crate::reml_box_bool(u8::from(
                    (address as *const bool).read(),
                )))
            },
            1 if layout.size == std::mem::size_of::<i64>() => unsafe {
                Ok(crate::reml_box_i64((address as *const i64).read()))
            },
            2 if layout.size == std::mem::size_of::<f64>() => unsafe {
                Ok(crate::reml_box_float((address as *const f64).read()))
            },
            3 if layout.size == std::mem::size_of::<*mut c_void>() => unsafe {
                let payload = (address as *const *mut c_void).read();
                if reml_raw_memory_is_handle_v1(payload) {
                    Ok(payload)
                } else {
                    Err(UnsafeError::new(
                        UnsafeErrorKind::UseAfterFree,
                        "raw read pointer carrier is not a registered opaque handle",
                    ))
                }
            },
            _ => Err(UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw read value kind does not match concrete layout",
            )),
        }
    })();
    match outcome {
        Ok(payload) => unsafe { crate::reml_result_ok_payload(payload) },
        Err(error) => unsafe { raw_unsafe_error_result(error) },
    }
}

/// Validates the opaque handle and reads a `Copy` value without requiring alignment.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_read_unaligned_handle_v1(
    handle: *mut c_void,
    size: u64,
    align: u64,
    copyable: bool,
    value_kind: u32,
) -> *mut c_void {
    let outcome = (|| {
        let token = raw_pointer_handle_resolve(handle)?;
        let layout = raw_flat_layout(size, align, copyable)?;
        let address = RAW_MEMORY_REGISTRY.validate_with_alignment(
            token,
            0,
            1,
            layout,
            RawAccess::Read,
            true,
            false,
        )?;
        match value_kind {
            0 if layout.size == std::mem::size_of::<bool>() => unsafe {
                Ok(crate::reml_box_bool(u8::from(
                    (address as *const bool).read_unaligned(),
                )))
            },
            1 if layout.size == std::mem::size_of::<i64>() => unsafe {
                Ok(crate::reml_box_i64(
                    (address as *const i64).read_unaligned(),
                ))
            },
            2 if layout.size == std::mem::size_of::<f64>() => unsafe {
                Ok(crate::reml_box_float(
                    (address as *const f64).read_unaligned(),
                ))
            },
            3 if layout.size == std::mem::size_of::<*mut c_void>() => unsafe {
                let payload = (address as *const *mut c_void).read_unaligned();
                if reml_raw_memory_is_handle_v1(payload) {
                    Ok(payload)
                } else {
                    Err(UnsafeError::new(
                        UnsafeErrorKind::UseAfterFree,
                        "raw unaligned read pointer carrier is not a registered opaque handle",
                    ))
                }
            },
            _ => Err(UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw unaligned read value kind does not match concrete layout",
            )),
        }
    })();
    match outcome {
        Ok(payload) => unsafe { crate::reml_result_ok_payload(payload) },
        Err(error) => unsafe { raw_unsafe_error_result(error) },
    }
}

/// Checks that the opaque handle is live and non-null, then returns it as a non-owning `NonNullPtr` payload.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_require_non_null_handle_v1(
    handle: *mut c_void,
) -> *mut c_void {
    let outcome = raw_pointer_handle_resolve(handle)
        .and_then(|token| RAW_MEMORY_REGISTRY.validate_range(token, 0, 0));
    match outcome {
        Ok(_) => unsafe { crate::reml_result_ok_payload(handle) },
        Err(error) => unsafe { raw_unsafe_error_result(error) },
    }
}

/// Writes the spilled `Copy` value to the validated destination exactly once.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_write_handle_v1(
    dst_handle: *mut c_void,
    value_address: u64,
    size: u64,
    align: u64,
    copyable: bool,
    require_alignment: bool,
) -> *mut c_void {
    let outcome = (|| {
        let dst = raw_pointer_handle_resolve(dst_handle)?;
        let value_address = usize::try_from(value_address).map_err(|_| {
            UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw write value exceeds host width",
            )
        })?;
        validate_non_null_address(value_address, "raw write value")?;
        let layout = raw_flat_layout(size, align, copyable)?;
        let dst_address = RAW_MEMORY_REGISTRY.validate_with_alignment(
            dst,
            0,
            1,
            layout,
            RawAccess::Write,
            true,
            require_alignment,
        )?;
        unsafe {
            std::ptr::copy_nonoverlapping(
                value_address as *const u8,
                dst_address as *mut u8,
                layout.size,
            )
        };
        RAW_MEMORY_REGISTRY.commit_initialized(dst, layout.size)
    })();
    match outcome {
        Ok(()) => unsafe { raw_unit_result() },
        Err(error) => unsafe { raw_unsafe_error_result(error) },
    }
}

/// Validates both opaque handles and copies the bytes of `Copy` values only when validation succeeds.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_copy_handle_v1(
    src_handle: *mut c_void,
    dst_handle: *mut c_void,
    count: u64,
    size: u64,
    align: u64,
    copyable: bool,
    allow_overlap: bool,
) -> *mut c_void {
    let outcome = (|| {
        let src = raw_pointer_handle_resolve(src_handle)?;
        let dst = raw_pointer_handle_resolve(dst_handle)?;
        let count = usize::try_from(count).map_err(|_| {
            UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw copy count exceeds host width",
            )
        })?;
        let layout = raw_flat_layout(size, align, copyable)?;
        let byte_len = layout.size.checked_mul(count).ok_or_else(|| {
            UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw copy byte length overflow",
            )
        })?;
        let src_address =
            RAW_MEMORY_REGISTRY.validate(src, 0, count, layout, RawAccess::Read, true)?;
        let dst_address =
            RAW_MEMORY_REGISTRY.validate(dst, 0, count, layout, RawAccess::Write, true)?;
        if !allow_overlap && byte_len != 0 {
            let src_end = src_address.checked_add(byte_len).ok_or_else(|| {
                UnsafeError::new(UnsafeErrorKind::OutOfBounds, "raw source range overflow")
            })?;
            let dst_end = dst_address.checked_add(byte_len).ok_or_else(|| {
                UnsafeError::new(
                    UnsafeErrorKind::OutOfBounds,
                    "raw destination range overflow",
                )
            })?;
            if src_address < dst_end && dst_address < src_end {
                return Err(UnsafeError::new(
                    UnsafeErrorKind::OutOfBounds,
                    "raw nonoverlapping copy ranges overlap",
                ));
            }
        }
        if byte_len != 0 {
            if allow_overlap {
                unsafe {
                    std::ptr::copy(src_address as *const u8, dst_address as *mut u8, byte_len)
                };
            } else {
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        src_address as *const u8,
                        dst_address as *mut u8,
                        byte_len,
                    )
                };
            }
            RAW_MEMORY_REGISTRY.commit_initialized(dst, byte_len)?;
        }
        Ok(())
    })();
    match outcome {
        Ok(()) => unsafe { raw_unit_result() },
        Err(error) => unsafe { raw_unsafe_error_result(error) },
    }
}

/// Validates the destination and spilled `Copy` value before filling the range.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_fill_handle_v1(
    dst_handle: *mut c_void,
    value_address: u64,
    count: u64,
    size: u64,
    align: u64,
    copyable: bool,
) -> *mut c_void {
    let outcome = (|| {
        let dst = raw_pointer_handle_resolve(dst_handle)?;
        let count = usize::try_from(count).map_err(|_| {
            UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw fill count exceeds host width",
            )
        })?;
        let value_address = usize::try_from(value_address).map_err(|_| {
            UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw fill value exceeds host width",
            )
        })?;
        validate_non_null_address(value_address, "raw fill value")?;
        let layout = raw_flat_layout(size, align, copyable)?;
        let byte_len = layout.size.checked_mul(count).ok_or_else(|| {
            UnsafeError::new(
                UnsafeErrorKind::OutOfBounds,
                "raw fill byte length overflow",
            )
        })?;
        let dst_address =
            RAW_MEMORY_REGISTRY.validate(dst, 0, count, layout, RawAccess::Write, true)?;
        for index in 0..count {
            unsafe {
                std::ptr::copy_nonoverlapping(
                    value_address as *const u8,
                    (dst_address as *mut u8).add(index * layout.size),
                    layout.size,
                )
            };
        }
        if byte_len != 0 {
            RAW_MEMORY_REGISTRY.commit_initialized(dst, byte_len)?;
        }
        Ok(())
    })();
    match outcome {
        Ok(()) => unsafe { raw_unit_result() },
        Err(error) => unsafe { raw_unsafe_error_result(error) },
    }
}

/// Read-only raw pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ptr<T> {
    addr: usize,
    marker: PhantomData<*const T>,
}

impl<T> Ptr<T> {
    /// Creates a null pointer.
    pub fn null() -> Self {
        Self {
            addr: 0,
            marker: PhantomData,
        }
    }

    /// Returns the raw address.
    pub fn addr(&self) -> usize {
        self.addr
    }

    /// Checks whether the pointer is null.
    pub fn is_null(&self) -> bool {
        self.addr == 0
    }
}

/// Writable raw pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MutPtr<T> {
    addr: usize,
    marker: PhantomData<*mut T>,
}

impl<T> MutPtr<T> {
    /// Creates a null pointer.
    pub fn null() -> Self {
        Self {
            addr: 0,
            marker: PhantomData,
        }
    }

    /// Returns the raw address.
    pub fn addr(&self) -> usize {
        self.addr
    }

    /// Checks whether the pointer is null.
    pub fn is_null(&self) -> bool {
        self.addr == 0
    }
}

/// Raw pointer guaranteed to be non-null.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NonNullPtr<T> {
    addr: NonZeroUsize,
    marker: PhantomData<*const T>,
}

impl<T> NonNullPtr<T> {
    /// Returns the raw address.
    pub fn addr(&self) -> usize {
        self.addr.get()
    }
}

/// Bounded pointer view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span<T> {
    /// Pointer to the first element.
    pub ptr: NonNullPtr<T>,
    /// Number of elements.
    pub len: usize,
}

/// Pointer with an audit label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaggedPtr<T> {
    /// Raw pointer.
    pub raw: Ptr<T>,
    /// Optional label.
    pub label: Option<String>,
}

/// Kind of audited operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnsafeOperationType {
    /// Pointer dereference.
    PointerDereference,
    /// Memory allocation.
    MemoryAllocation,
    /// Memory release.
    MemoryDeallocation,
    /// Type reinterpretation.
    TypeTransmutation,
    /// Foreign call.
    ForeignCall,
    /// Custom operation label.
    Custom(String),
}

/// Audited operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsafeOperation {
    /// Kind of operation.
    pub operation_type: UnsafeOperationType,
    /// Address involved in the operation.
    pub memory_address: Option<usize>,
    /// Size of the operation.
    pub size: Option<usize>,
    /// Minimal stack trace.
    pub stack_trace: Vec<CodeLocation>,
}

/// Supplemental audit context.
#[derive(Debug, Clone, Default)]
pub struct UnsafeContext {
    /// The audit ID.
    pub audit_id: Option<String>,
    /// Pointer label.
    pub ptr_label: Option<String>,
    /// Additional metadata.
    pub metadata: Map<String, Value>,
}

/// Gets a raw pointer from a reference.
pub fn addr_of<T>(value: &T) -> Ptr<T> {
    Ptr {
        addr: (value as *const T) as usize,
        marker: PhantomData,
    }
}

/// Gets a mutable raw pointer from a mutable reference.
pub fn addr_of_mut<T>(value: &mut T) -> MutPtr<T> {
    MutPtr {
        addr: (value as *mut T) as usize,
        marker: PhantomData,
    }
}

/// Converts an `Option<NonNullPtr<T>>` to a nullable `Ptr<T>`.
pub fn from_option<T>(value: Option<NonNullPtr<T>>) -> Ptr<T> {
    match value {
        Some(ptr) => Ptr {
            addr: ptr.addr(),
            marker: PhantomData,
        },
        None => Ptr::null(),
    }
}

/// Checks for null and returns a non-null pointer.
pub fn require_non_null<T>(ptr: Ptr<T>) -> Result<NonNullPtr<T>, UnsafeError> {
    NonZeroUsize::new(ptr.addr).map_or_else(
        || {
            Err(UnsafeError::new(
                UnsafeErrorKind::NullPointer,
                format!("null pointer detected: {}", debug_repr(ptr)),
            ))
        },
        |addr| {
            Ok(NonNullPtr {
                addr,
                marker: PhantomData,
            })
        },
    )
}

/// Reinterprets a pointer's type.
///
/// # Safety
///
/// - The caller must ensure that the memory pointed to by `ptr` can be reinterpreted as a `U`.
pub unsafe fn cast<T, U>(ptr: Ptr<T>) -> Ptr<U> {
    Ptr {
        addr: ptr.addr,
        marker: PhantomData,
    }
}

/// Reinterprets a mutable pointer's type.
///
/// # Safety
///
/// - The caller must ensure that the memory pointed to by `ptr` can be reinterpreted for mutable access as a `U`.
pub unsafe fn cast_mut<T, U>(ptr: MutPtr<T>) -> MutPtr<U> {
    MutPtr {
        addr: ptr.addr,
        marker: PhantomData,
    }
}

/// Converts a pointer to an integer.
///
/// # Safety
///
/// - If the integer is later used as a pointer, the caller must manage its validity and lifetime.
pub unsafe fn to_int<T>(ptr: Ptr<T>) -> usize {
    ptr.addr
}

/// Converts an integer address to a pointer.
///
/// # Safety
///
/// - `addr` must be a valid representation of a pointer to `T`.
pub unsafe fn from_int<T>(addr: usize) -> Ptr<T> {
    Ptr {
        addr,
        marker: PhantomData,
    }
}

/// Returns a pointer advanced by a number of elements.
///
/// # Safety
///
/// - The caller must ensure the result is within the same allocation or one past its end.
pub unsafe fn add<T>(ptr: Ptr<T>, count: usize) -> Ptr<T> {
    let elem = std::mem::size_of::<T>().max(1);
    let byte_count = count.saturating_mul(elem);
    Ptr {
        addr: ptr.addr.saturating_add(byte_count),
        marker: PhantomData,
    }
}

/// Advances a mutable pointer by a number of elements.
///
/// # Safety
///
/// - The caller must ensure the result is within the same allocation or one past its end.
pub unsafe fn add_mut<T>(ptr: MutPtr<T>, count: usize) -> MutPtr<T> {
    let elem = std::mem::size_of::<T>().max(1);
    let byte_count = count.saturating_mul(elem);
    MutPtr {
        addr: ptr.addr.saturating_add(byte_count),
        marker: PhantomData,
    }
}

/// Applies a signed offset in elements.
///
/// # Safety
///
/// - The caller must ensure the pointer remains in the same allocation after applying `delta`.
pub unsafe fn offset<T>(ptr: Ptr<T>, delta: isize) -> Ptr<T> {
    let elem = std::mem::size_of::<T>().max(1) as isize;
    byte_offset(ptr, delta.saturating_mul(elem))
}

/// Applies a signed offset in bytes.
///
/// # Safety
///
/// - The caller must ensure the pointer remains in the same allocation after applying `bytes`.
pub unsafe fn byte_offset<T>(ptr: Ptr<T>, bytes: isize) -> Ptr<T> {
    let addr = ptr.addr as isize;
    Ptr {
        addr: addr.saturating_add(bytes).max(0) as usize,
        marker: PhantomData,
    }
}

/// Builds a `Span<T>` from a raw pointer and length.
pub fn span_from_raw_parts<T>(ptr: Ptr<T>, len: usize) -> Result<Span<T>, UnsafeError> {
    let non_null = require_non_null(ptr)?;
    Ok(Span { ptr: non_null, len })
}

/// Splits a `Span<T>` at a boundary.
pub fn span_split_at<T>(span: Span<T>, index: usize) -> Result<(Span<T>, Span<T>), UnsafeError> {
    if index > span.len {
        return Err(UnsafeError::new(
            UnsafeErrorKind::OutOfBounds,
            format!("span index {} out of bounds {}", index, span.len),
        ));
    }
    let base_ptr = NonNullPtr {
        addr: span.ptr.addr,
        marker: PhantomData,
    };
    let left = Span {
        ptr: NonNullPtr {
            addr: span.ptr.addr,
            marker: PhantomData,
        },
        len: index,
    };
    let right_ptr = if index == 0 {
        base_ptr
    } else {
        let addr = span
            .ptr
            .addr()
            .saturating_add(index.saturating_mul(std::mem::size_of::<T>().max(1)));
        NonNullPtr {
            addr: NonZeroUsize::new(addr).expect("non-null span pointer"),
            marker: PhantomData,
        }
    };
    let right = Span {
        ptr: right_ptr,
        len: span.len.saturating_sub(index),
    };
    Ok((left, right))
}

/// Extracts a read-only pointer from a `Span<T>`.
pub fn span_as_ptr<T>(span: Span<T>) -> Ptr<T> {
    Ptr {
        addr: span.ptr.addr(),
        marker: PhantomData,
    }
}

/// Extracts a writable pointer from a `Span<T>`.
pub fn span_as_mut_ptr<T>(span: Span<T>) -> MutPtr<T> {
    MutPtr {
        addr: span.ptr.addr(),
        marker: PhantomData,
    }
}

/// Attaches a label to the pointer.
pub fn tag<T>(ptr: Ptr<T>, label: impl Into<String>) -> TaggedPtr<T> {
    TaggedPtr {
        raw: ptr,
        label: Some(label.into()),
    }
}

/// Formats a pointer as a hexadecimal string.
pub fn debug_repr<T>(ptr: Ptr<T>) -> String {
    format!("0x{:x}", ptr.addr)
}

/// Checks alignment.
pub fn check_alignment<T>(ptr: Ptr<T>) -> bool {
    if ptr.is_null() {
        return false;
    }
    let align = std::mem::align_of::<T>().max(1);
    ptr.addr.is_multiple_of(align)
}

/// Checks whether an offset is within bounds.
pub fn bounds_check(
    ptr: Ptr<u8>,
    offset: isize,
    bounds: (usize, usize),
) -> Result<(), UnsafeError> {
    if ptr.is_null() {
        return Err(UnsafeError::new(
            UnsafeErrorKind::NullPointer,
            "null pointer in bounds_check",
        ));
    }
    let (lower, upper) = bounds;
    let pos = offset;
    if pos < lower as isize || pos >= upper as isize {
        return Err(UnsafeError::new(
            UnsafeErrorKind::OutOfBounds,
            format!("offset {} outside [{}, {})", offset, lower, upper),
        ));
    }
    Ok(())
}

fn validate_non_null_address(addr: usize, operation: &str) -> Result<(), UnsafeError> {
    if addr == 0 {
        Err(UnsafeError::new(
            UnsafeErrorKind::NullPointer,
            format!("null pointer in {operation}"),
        ))
    } else {
        Ok(())
    }
}

fn validate_aligned_address<T>(addr: usize, operation: &str) -> Result<(), UnsafeError> {
    validate_non_null_address(addr, operation)?;
    if !addr.is_multiple_of(std::mem::align_of::<T>().max(1)) {
        return Err(UnsafeError::new(
            UnsafeErrorKind::InvalidAlignment,
            format!("misaligned pointer in {operation}"),
        ));
    }
    Ok(())
}

/// Reads a `Copy` value without requiring alignment.
///
/// # Safety
///
/// The caller must ensure that `ptr` points to readable storage for all bytes of an initialized `T`
/// and that the storage stays unchanged and alive throughout the call.
pub unsafe fn read_unaligned<T: Copy>(ptr: Ptr<T>) -> Result<T, UnsafeError> {
    validate_non_null_address(ptr.addr, "read_unaligned")?;
    // SAFETY: The caller guarantees the range and initialization. This operation explicitly allows unaligned reads.
    Ok(unsafe { std::ptr::read_unaligned(ptr.addr as *const T) })
}

/// Writes an owned value without requiring alignment.
///
/// # Safety
///
/// The caller must ensure that `ptr` points to writable storage for every byte of `T` and that
/// the existing value has been properly dropped or the storage is uninitialized.
pub unsafe fn write_unaligned<T>(ptr: MutPtr<T>, value: T) -> Result<(), UnsafeError> {
    validate_non_null_address(ptr.addr, "write_unaligned")?;
    // SAFETY: The caller guarantees writable storage and observes the destination's initialization requirements.
    unsafe { std::ptr::write_unaligned(ptr.addr as *mut T, value) };
    Ok(())
}

/// Copies a sequence of `Copy` values, allowing overlap.
///
/// # Safety
///
/// The caller must ensure both pointers are valid for `count` elements, the destination is writable,
/// and both pointers have valid provenance if they refer to the same allocation.
pub unsafe fn copy_to<T: Copy>(
    src: Ptr<T>,
    dst: MutPtr<T>,
    count: usize,
) -> Result<(), UnsafeError> {
    if count == 0 {
        return Ok(());
    }
    validate_aligned_address::<T>(src.addr, "copy_to source")?;
    validate_aligned_address::<T>(dst.addr, "copy_to destination")?;
    // SAFETY: The caller guarantees valid ranges, and `copy` permits overlap.
    unsafe { std::ptr::copy(src.addr as *const T, dst.addr as *mut T, count) };
    Ok(())
}

/// Copies a sequence of `Copy` values between disjoint ranges.
///
/// # Safety
///
/// The caller must ensure both pointers are valid for `count` elements, the destination is writable,
/// and the source and destination ranges are disjoint.
pub unsafe fn copy_nonoverlapping<T: Copy>(
    src: Ptr<T>,
    dst: MutPtr<T>,
    count: usize,
) -> Result<(), UnsafeError> {
    if count == 0 {
        return Ok(());
    }
    validate_aligned_address::<T>(src.addr, "copy_nonoverlapping source")?;
    validate_aligned_address::<T>(dst.addr, "copy_nonoverlapping destination")?;
    // SAFETY: The caller guarantees valid, nonoverlapping ranges.
    unsafe { std::ptr::copy_nonoverlapping(src.addr as *const T, dst.addr as *mut T, count) };
    Ok(())
}

/// Fills the destination range with a `Copy` value.
///
/// # Safety
///
/// The caller must ensure that `dst` is writable for `count` elements and must handle
/// the drop obligations of any existing values first.
pub unsafe fn fill<T: Copy>(dst: MutPtr<T>, value: T, count: usize) -> Result<(), UnsafeError> {
    if count == 0 {
        return Ok(());
    }
    validate_aligned_address::<T>(dst.addr, "fill destination")?;
    for index in 0..count {
        // SAFETY: The caller guarantees that the entire range is writable, and `T` implements `Copy`.
        unsafe { std::ptr::write((dst.addr as *mut T).add(index), value) };
    }
    Ok(())
}

/// Runs an audited unsafe block.
pub fn audited_unsafe_block<T>(operation: impl Into<String>, f: impl FnOnce() -> T) -> T {
    let operation = operation.into();
    let op = UnsafeOperation {
        operation_type: UnsafeOperationType::Custom(operation.clone()),
        memory_address: None,
        size: None,
        stack_trace: Vec::new(),
    };
    let context = UnsafeContext::default();
    log_unsafe_operation(op, context);
    f()
}

/// Records an unsafe operation in the audit log.
pub fn log_unsafe_operation(op: UnsafeOperation, context: UnsafeContext) {
    let mut metadata = context.metadata;
    metadata.insert(
        "event.kind".into(),
        Value::String(
            AuditEventKind::Custom("unsafe.operation".into())
                .as_str()
                .into_owned(),
        ),
    );
    metadata.insert("operation".into(), Value::String(operation_label(&op)));
    metadata.insert(
        "audit_id".into(),
        Value::String(context.audit_id.unwrap_or_else(|| {
            format!(
                "unsafe-{}",
                OffsetDateTime::now_utc().unix_timestamp_nanos()
            )
        })),
    );
    if let Some(label) = context.ptr_label {
        metadata.insert("ptr_label".into(), Value::String(label));
    }
    if let Some(address) = op.memory_address {
        metadata.insert(
            "address".into(),
            Value::Number(serde_json::Number::from(address as u64)),
        );
    }
    if let Some(size) = op.size {
        metadata.insert(
            "size".into(),
            Value::Number(serde_json::Number::from(size as u64)),
        );
    }
    let envelope = AuditEnvelope::from_parts(metadata, None, None, Some("interop.c.raw".into()));
    let event = AuditEvent::new(
        OffsetDateTime::now_utc().unix_timestamp_nanos().to_string(),
        envelope,
    );
    CORE_UNSAFE_AUDIT_EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(event);
}

fn operation_label(op: &UnsafeOperation) -> String {
    match &op.operation_type {
        UnsafeOperationType::PointerDereference => "pointer_dereference".to_string(),
        UnsafeOperationType::MemoryAllocation => "memory_allocation".to_string(),
        UnsafeOperationType::MemoryDeallocation => "memory_deallocation".to_string(),
        UnsafeOperationType::TypeTransmutation => "type_transmutation".to_string(),
        UnsafeOperationType::ForeignCall => "foreign_call".to_string(),
        UnsafeOperationType::Custom(value) => value.clone(),
    }
}

/// Drains the `std.interop.c.Raw` audit events.
pub fn take_unsafe_audit_events() -> Vec<AuditEvent> {
    CORE_UNSAFE_AUDIT_EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .drain(..)
        .collect()
}

#[cfg(test)]
mod raw_memory_registry_tests {
    use std::ffi::c_void;

    use super::{
        reml_raw_memory_bounds_check_handle_v1, reml_raw_memory_check_alignment_handle_v1,
        reml_raw_memory_copy_handle_v1, reml_raw_memory_debug_repr_handle_v1,
        reml_raw_memory_fill_handle_v1, reml_raw_memory_offset_handle_v1,
        reml_raw_memory_offset_v1, reml_raw_memory_read_handle_v1,
        reml_raw_memory_read_unaligned_handle_v1, reml_raw_memory_register_handle_v1,
        reml_raw_memory_register_v1, reml_raw_memory_require_non_null_handle_v1,
        reml_raw_memory_validate_handle_v1, reml_raw_memory_validate_v1,
        reml_raw_memory_write_handle_v1, RawAccess, RawMemoryRegistry, RawPointerToken,
        RawPointerTokenV1, RawTypeLayout, RawTypeLayoutV1, UnsafeErrorKind, RAW_ACCESS_READ_V1,
        RAW_POINTER_TOKEN_SCHEMA_V1,
    };

    #[test]
    fn c_call_borrows_check_registered_thread_lifetime_and_bounds() {
        let registry = RawMemoryRegistry::new();
        let value: i32 = 42;
        let address = &value as *const i32 as usize;
        let token = registry.register(address, 4, 4, true, false).unwrap();
        let layout = RawTypeLayout::of::<i32>(true);
        assert_eq!(
            registry.validate_call_borrow(token, layout).unwrap(),
            address
        );
        assert_eq!(
            registry
                .validate_call_borrow(token, RawTypeLayout::of::<u64>(true))
                .unwrap_err()
                .kind,
            UnsafeErrorKind::OutOfBounds
        );
        let foreign_thread = std::thread::scope(|scope| {
            scope
                .spawn(|| registry.validate_call_borrow(token, layout))
                .join()
                .unwrap()
        });
        assert_eq!(
            foreign_thread.unwrap_err().kind,
            UnsafeErrorKind::UseAfterFree
        );
        registry.revoke(token).unwrap();
        assert_eq!(
            registry
                .validate_call_borrow(token, layout)
                .unwrap_err()
                .kind,
            UnsafeErrorKind::UseAfterFree
        );
    }

    #[test]
    fn c_region_borrows_require_an_initialized_range() {
        let registry = RawMemoryRegistry::new();
        let data = [1_u16, 2, 3, 0];
        let address = data.as_ptr() as usize;
        let token = registry.register(address, 8, 6, true, false).unwrap();
        let layout = RawTypeLayout::of::<u16>(true);
        assert_eq!(registry.validate_call_region(token, layout, 0).unwrap(), address);
        assert_eq!(registry.validate_call_region(token, layout, 3).unwrap(), address);
        for size in [4, 5, usize::MAX] {
            assert_eq!(
                registry.validate_call_region(token, layout, size).unwrap_err().kind,
                UnsafeErrorKind::OutOfBounds,
            );
        }
        let misaligned = registry.offset(token, 1).unwrap();
        assert_eq!(
            registry.validate_call_region(misaligned, layout, 0).unwrap_err().kind,
            UnsafeErrorKind::InvalidAlignment,
        );
    }

    #[test]
    fn c_call_revokes_all_borrows_in_the_same_scope() {
        let values = [11_i32, 31];
        let mut scope = std::ptr::null_mut();
        let handles = values.each_ref().map(|value| unsafe {
            super::reml_raw_memory_register_call_borrow_v1(
                value as *const i32 as usize as u64,
                4,
                &mut scope,
            )
        });
        for (handle, value) in handles.into_iter().zip(&values) {
            assert_eq!(
                super::raw_call_borrow(handle, 4, 4).unwrap(),
                value as *const i32 as usize,
            );
        }
        unsafe { super::reml_raw_memory_release_call_borrows_v1(&mut scope) };
        assert!(scope.is_null());
        for handle in handles {
            assert_eq!(
                super::raw_call_borrow(handle, 4, 4).unwrap_err().kind,
                UnsafeErrorKind::UseAfterFree,
            );
        }
        unsafe { super::reml_raw_memory_release_call_borrows_v1(&mut scope) };
    }

    #[test]
    fn assembly_operands_resolve_handles_and_keep_addresses() {
        let value = 42_i32;
        let address = &value as *const i32 as usize;
        let plain = address as *mut std::ffi::c_void;
        assert_eq!(super::reml_raw_memory_asm_address_v1(plain), plain);
        assert!(super::reml_raw_memory_asm_address_v1(std::ptr::null_mut()).is_null());

        let mut handle = std::ptr::null_mut();
        let mut owner = std::ptr::null_mut();
        let result = unsafe {
            reml_raw_memory_register_handle_v1(
                address as u64,
                4,
                4,
                true,
                false,
                &mut handle,
                &mut owner,
            )
        };
        assert_ne!(handle, plain);
        assert_eq!(super::reml_raw_memory_asm_address_v1(handle), plain);
        unsafe {
            crate::dec_ref(result);
            super::reml_raw_memory_release_transient_handle_v1(handle, owner);
        }
    }

    #[test]
    fn transient_c_borrow_cleanup_removes_the_registration() {
        let value = 42_i32;
        let mut handle = std::ptr::null_mut();
        let mut owner = std::ptr::null_mut();
        let result = unsafe {
            reml_raw_memory_register_handle_v1(
                &value as *const i32 as usize as u64,
                4,
                4,
                true,
                false,
                &mut handle,
                &mut owner,
            )
        };
        let token = super::raw_pointer_handle_resolve(handle).unwrap();
        unsafe {
            crate::dec_ref(result);
            super::reml_raw_memory_release_transient_handle_v1(handle, owner);
        }
        assert!(super::raw_pointer_handle_resolve(handle).is_err());
        assert!(!super::RAW_MEMORY_REGISTRY
            .allocations
            .lock()
            .unwrap()
            .contains_key(&token.allocation_id));
    }

    #[test]
    fn typed_descriptor_checks_range_permissions_initialization_and_alignment_first() {
        let registry = RawMemoryRegistry::new();
        let token = registry
            .register(0x1000, 32, 16, true, false)
            .expect("valid borrowed allocation");
        let i64_layout = RawTypeLayout::of::<i64>(true);

        assert_eq!(
            registry
                .validate(token, 8, 1, i64_layout, RawAccess::Read, true)
                .expect("initialized aligned read"),
            0x1008
        );
        assert_eq!(
            registry
                .validate(token, 16, 1, i64_layout, RawAccess::Read, true)
                .expect_err("uninitialized bytes must fail")
                .kind,
            UnsafeErrorKind::OutOfBounds
        );
        assert_eq!(
            registry
                .validate(token, 0, 1, i64_layout, RawAccess::Write, true)
                .expect_err("readonly allocation must fail")
                .kind,
            UnsafeErrorKind::OutOfBounds
        );
        let misaligned = RawPointerToken {
            address: token.address + 1,
            ..token
        };
        assert_eq!(
            registry
                .validate(misaligned, 0, 1, i64_layout, RawAccess::Read, true)
                .expect_err("misaligned access must fail")
                .kind,
            UnsafeErrorKind::InvalidAlignment
        );
    }

    #[test]
    fn derived_tokens_with_revoked_generations_are_rejected() {
        let registry = RawMemoryRegistry::new();
        let token = registry
            .register(0x2000, 16, 16, true, true)
            .expect("valid mutable allocation");
        let derived = registry.offset(token, 8).expect("in-range derived token");
        registry.revoke(token).expect("first revoke");

        assert_eq!(
            registry
                .validate(
                    derived,
                    0,
                    1,
                    RawTypeLayout::of::<u64>(true),
                    RawAccess::Read,
                    true,
                )
                .expect_err("stale token must fail")
                .kind,
            UnsafeErrorKind::UseAfterFree
        );
        assert_eq!(
            registry
                .revoke(token)
                .expect_err("double revoke must fail")
                .kind,
            UnsafeErrorKind::DoubleFree
        );
    }

    #[test]
    fn descriptor_rejects_copy_witness_mismatches_and_byte_length_overflow() {
        let registry = RawMemoryRegistry::new();
        let token = registry
            .register(0x3000, 64, 64, true, true)
            .expect("valid allocation");
        let missing_copy = RawTypeLayout {
            size: 8,
            align: 8,
            copyable: false,
        };
        assert_eq!(
            registry
                .validate(token, 0, 1, missing_copy, RawAccess::Read, true)
                .expect_err("Copy witness is mandatory")
                .kind,
            UnsafeErrorKind::InvalidAlignment
        );
        assert_eq!(
            registry
                .validate(
                    token,
                    0,
                    usize::MAX,
                    RawTypeLayout::of::<u64>(true),
                    RawAccess::Read,
                    true,
                )
                .expect_err("byte count overflow must fail")
                .kind,
            UnsafeErrorKind::OutOfBounds
        );
    }

    #[test]
    fn versioned_abi_revokes_on_scope_release_and_returns_owned_unsafe_errors() {
        assert_eq!(std::mem::size_of::<RawPointerTokenV1>(), 32);
        assert_eq!(std::mem::size_of::<RawTypeLayoutV1>(), 32);

        let values = [11_u64, 22_u64];
        let mut token = RawPointerTokenV1 {
            schema_version: 0,
            address: 0,
            allocation_id: 0,
            generation: 0,
        };
        let mut scope_owner: *mut c_void = std::ptr::null_mut();
        let registered = unsafe {
            reml_raw_memory_register_v1(
                values.as_ptr() as usize as u64,
                std::mem::size_of_val(&values) as u64,
                std::mem::size_of_val(&values) as u64,
                true,
                false,
                &mut token,
                &mut scope_owner,
            )
        };
        assert!(unsafe { crate::reml_is_ctor_tag(registered, crate::RESULT_TAG_OK) });
        assert_eq!(token.schema_version, RAW_POINTER_TOKEN_SCHEMA_V1);
        assert!(!scope_owner.is_null());
        unsafe { crate::dec_ref(registered) };

        let mut derived = token;
        let offset = unsafe {
            reml_raw_memory_offset_v1(token, std::mem::size_of::<u64>() as u64, &mut derived)
        };
        assert!(unsafe { crate::reml_is_ctor_tag(offset, crate::RESULT_TAG_OK) });
        unsafe { crate::dec_ref(offset) };

        let layout = RawTypeLayoutV1 {
            schema_version: 1,
            size: std::mem::size_of::<u64>() as u64,
            align: std::mem::align_of::<u64>() as u64,
            copyable: 1,
            reserved: [0; 7],
        };
        let mut address = 0;
        let valid = unsafe {
            reml_raw_memory_validate_v1(
                derived,
                0,
                1,
                layout,
                RAW_ACCESS_READ_V1,
                true,
                &mut address,
            )
        };
        assert!(unsafe { crate::reml_is_ctor_tag(valid, crate::RESULT_TAG_OK) });
        assert_eq!(address, values[1..].as_ptr() as usize as u64);
        unsafe { crate::dec_ref(valid) };

        // The final drop of the scope owner revokes the registered token.
        unsafe { crate::dec_ref(scope_owner) };
        address = u64::MAX;
        let stale = unsafe {
            reml_raw_memory_validate_v1(
                derived,
                0,
                1,
                layout,
                RAW_ACCESS_READ_V1,
                true,
                &mut address,
            )
        };
        assert!(unsafe { crate::reml_is_ctor_tag(stale, crate::RESULT_TAG_ERR) });
        assert_eq!(address, 0);
        let error = unsafe { crate::reml_adt_payload(stale) };
        assert_eq!(
            unsafe { crate::reml_get_type_tag(error) },
            crate::REML_TAG_RECORD
        );
        let kind = crate::net_field_ptr(error, 0);
        assert!(unsafe { crate::reml_is_ctor_tag(kind, 3) });
        unsafe { crate::dec_ref(stale) };
    }

    #[test]
    fn opaque_handles_reject_stale_generations_without_dereferencing_released_owners() {
        let values = [3_u32, 5_u32];
        let mut handle: *mut c_void = std::ptr::null_mut();
        let mut scope_owner: *mut c_void = std::ptr::null_mut();
        let registered = unsafe {
            reml_raw_memory_register_handle_v1(
                values.as_ptr() as usize as u64,
                std::mem::size_of_val(&values) as u64,
                std::mem::size_of_val(&values) as u64,
                true,
                false,
                &mut handle,
                &mut scope_owner,
            )
        };
        assert!(unsafe { crate::reml_is_ctor_tag(registered, crate::RESULT_TAG_OK) });
        assert!(!handle.is_null());
        assert!(!scope_owner.is_null());
        unsafe { crate::dec_ref(registered) };

        let mut derived: *mut c_void = std::ptr::null_mut();
        let offset = unsafe {
            reml_raw_memory_offset_handle_v1(
                handle,
                std::mem::size_of::<u32>() as u64,
                &mut derived,
            )
        };
        assert!(unsafe { crate::reml_is_ctor_tag(offset, crate::RESULT_TAG_OK) });
        assert!(!derived.is_null());
        unsafe { crate::dec_ref(offset) };

        let layout = RawTypeLayoutV1 {
            schema_version: 1,
            size: std::mem::size_of::<u32>() as u64,
            align: std::mem::align_of::<u32>() as u64,
            copyable: 1,
            reserved: [0; 7],
        };
        let mut address = 0;
        let valid = unsafe {
            reml_raw_memory_validate_handle_v1(
                derived,
                0,
                1,
                layout,
                RAW_ACCESS_READ_V1,
                true,
                &mut address,
            )
        };
        assert!(unsafe { crate::reml_is_ctor_tag(valid, crate::RESULT_TAG_OK) });
        assert_eq!(address, values[1..].as_ptr() as usize as u64);
        unsafe { crate::dec_ref(valid) };

        unsafe { crate::dec_ref(scope_owner) };
        address = u64::MAX;
        let stale = unsafe {
            reml_raw_memory_validate_handle_v1(
                derived,
                0,
                1,
                layout,
                RAW_ACCESS_READ_V1,
                true,
                &mut address,
            )
        };
        assert!(unsafe { crate::reml_is_ctor_tag(stale, crate::RESULT_TAG_ERR) });
        assert_eq!(address, 0);
        let error = unsafe { crate::reml_adt_payload(stale) };
        let kind = crate::net_field_ptr(error, 0);
        assert!(unsafe { crate::reml_is_ctor_tag(kind, 3) });
        unsafe { crate::dec_ref(stale) };
    }

    #[test]
    fn opaque_handle_alignment_and_bounds_checks_precede_memory_access() {
        let values = [13_u32, 21_u32];
        let mut handle: *mut c_void = std::ptr::null_mut();
        let mut scope_owner: *mut c_void = std::ptr::null_mut();
        let registered = unsafe {
            reml_raw_memory_register_handle_v1(
                values.as_ptr() as usize as u64,
                std::mem::size_of_val(&values) as u64,
                std::mem::size_of_val(&values) as u64,
                true,
                false,
                &mut handle,
                &mut scope_owner,
            )
        };
        assert!(unsafe { crate::reml_is_ctor_tag(registered, crate::RESULT_TAG_OK) });
        unsafe { crate::dec_ref(registered) };

        let debug = unsafe { reml_raw_memory_debug_repr_handle_v1(handle) };
        let raw = unsafe { crate::reml_unbox_string(debug) };
        let text = unsafe {
            String::from_utf8_lossy(std::slice::from_raw_parts(raw.data, raw.length as usize))
                .into_owned()
        };
        assert_eq!(text, format!("0x{:x}", values.as_ptr() as usize));
        unsafe { crate::dec_ref(debug) };

        let layout = RawTypeLayoutV1 {
            schema_version: 1,
            size: std::mem::size_of::<u32>() as u64,
            align: std::mem::align_of::<u32>() as u64,
            copyable: 1,
            reserved: [0; 7],
        };
        assert!(reml_raw_memory_check_alignment_handle_v1(
            handle,
            layout.align
        ));
        let mut misaligned: *mut c_void = std::ptr::null_mut();
        let offset = unsafe { reml_raw_memory_offset_handle_v1(handle, 1, &mut misaligned) };
        assert!(unsafe { crate::reml_is_ctor_tag(offset, crate::RESULT_TAG_OK) });
        unsafe { crate::dec_ref(offset) };
        assert!(!reml_raw_memory_check_alignment_handle_v1(
            misaligned,
            layout.align
        ));

        let within = unsafe { reml_raw_memory_bounds_check_handle_v1(handle, 3, 0, 4) };
        assert!(unsafe { crate::reml_is_ctor_tag(within, crate::RESULT_TAG_OK) });
        unsafe { crate::dec_ref(within) };
        let outside_allocation = unsafe { reml_raw_memory_bounds_check_handle_v1(handle, 8, 0, 9) };
        assert!(unsafe { crate::reml_is_ctor_tag(outside_allocation, crate::RESULT_TAG_ERR) });
        unsafe { crate::dec_ref(outside_allocation) };

        unsafe { crate::dec_ref(scope_owner) };
        assert!(!reml_raw_memory_check_alignment_handle_v1(
            handle,
            layout.align
        ));
        let stale = unsafe { reml_raw_memory_bounds_check_handle_v1(handle, 0, 0, 1) };
        assert!(unsafe { crate::reml_is_ctor_tag(stale, crate::RESULT_TAG_ERR) });
        let error = unsafe { crate::reml_adt_payload(stale) };
        let kind = crate::net_field_ptr(error, 0);
        assert!(unsafe { crate::reml_is_ctor_tag(kind, 3) });
        unsafe { crate::dec_ref(stale) };
    }

    #[test]
    fn opaque_handle_reads_copies_and_fills_validate_all_ranges_before_commit() {
        unsafe fn register(
            base: *mut i64,
            len: usize,
            initialized_len: usize,
            writable: bool,
        ) -> (*mut c_void, *mut c_void) {
            let mut handle = std::ptr::null_mut();
            let mut owner = std::ptr::null_mut();
            let registered = unsafe {
                reml_raw_memory_register_handle_v1(
                    base as usize as u64,
                    (len * std::mem::size_of::<i64>()) as u64,
                    initialized_len as u64,
                    true,
                    writable,
                    &mut handle,
                    &mut owner,
                )
            };
            assert!(unsafe { crate::reml_is_ctor_tag(registered, crate::RESULT_TAG_OK) });
            unsafe { crate::dec_ref(registered) };
            (handle, owner)
        }

        let mut source = [11_i64, 22_i64];
        let mut destination = [0_i64, 0_i64];
        let (src, src_owner) = unsafe {
            register(
                source.as_mut_ptr(),
                source.len(),
                std::mem::size_of_val(&source),
                false,
            )
        };
        let (dst, dst_owner) =
            unsafe { register(destination.as_mut_ptr(), destination.len(), 0, true) };

        let read = unsafe { reml_raw_memory_read_handle_v1(src, 8, 8, true, 1) };
        assert!(unsafe { crate::reml_is_ctor_tag(read, crate::RESULT_TAG_OK) });
        assert_eq!(
            unsafe { crate::reml_unbox_i64(crate::reml_adt_payload(read)) },
            11
        );
        unsafe { crate::dec_ref(read) };

        let mut handle_value = [src];
        let (handle_slot, handle_slot_owner) = unsafe {
            register(
                handle_value.as_mut_ptr().cast::<i64>(),
                1,
                std::mem::size_of_val(&handle_value),
                false,
            )
        };
        let pointer_read = unsafe {
            reml_raw_memory_read_handle_v1(
                handle_slot,
                std::mem::size_of::<*mut c_void>() as u64,
                std::mem::align_of::<*mut c_void>() as u64,
                true,
                3,
            )
        };
        assert!(unsafe { crate::reml_is_ctor_tag(pointer_read, crate::RESULT_TAG_OK) });
        assert_eq!(unsafe { crate::reml_adt_payload(pointer_read) }, src);
        unsafe {
            crate::inc_ref(src);
            crate::dec_ref(src);
            crate::dec_ref(pointer_read);
        }

        let copied = unsafe { reml_raw_memory_copy_handle_v1(src, dst, 2, 8, 8, true, false) };
        assert!(unsafe { crate::reml_is_ctor_tag(copied, crate::RESULT_TAG_OK) });
        unsafe { crate::dec_ref(copied) };
        assert_eq!(destination, source);
        let initialized = unsafe { reml_raw_memory_read_handle_v1(dst, 8, 8, true, 1) };
        assert!(unsafe { crate::reml_is_ctor_tag(initialized, crate::RESULT_TAG_OK) });
        unsafe { crate::dec_ref(initialized) };

        let value = 7_i64;
        let filled = unsafe {
            reml_raw_memory_fill_handle_v1(
                dst,
                (&value as *const i64) as usize as u64,
                2,
                8,
                8,
                true,
            )
        };
        assert!(unsafe { crate::reml_is_ctor_tag(filled, crate::RESULT_TAG_OK) });
        unsafe { crate::dec_ref(filled) };
        assert_eq!(destination, [7, 7]);

        let mut moving = [1_i64, 2_i64, 3_i64];
        let (moving_handle, moving_owner) = unsafe {
            register(
                moving.as_mut_ptr(),
                moving.len(),
                std::mem::size_of_val(&moving),
                true,
            )
        };
        let mut derived = std::ptr::null_mut();
        let offset = unsafe { reml_raw_memory_offset_handle_v1(moving_handle, 8, &mut derived) };
        assert!(unsafe { crate::reml_is_ctor_tag(offset, crate::RESULT_TAG_OK) });
        unsafe { crate::dec_ref(offset) };
        let overlap =
            unsafe { reml_raw_memory_copy_handle_v1(moving_handle, derived, 2, 8, 8, true, false) };
        assert!(unsafe { crate::reml_is_ctor_tag(overlap, crate::RESULT_TAG_ERR) });
        unsafe { crate::dec_ref(overlap) };
        assert_eq!(moving, [1, 2, 3]);
        let moved =
            unsafe { reml_raw_memory_copy_handle_v1(moving_handle, derived, 2, 8, 8, true, true) };
        assert!(unsafe { crate::reml_is_ctor_tag(moved, crate::RESULT_TAG_OK) });
        unsafe { crate::dec_ref(moved) };
        assert_eq!(moving, [1, 1, 2]);

        let mut uninitialized = [0_i64];
        let (uninitialized_handle, uninitialized_owner) =
            unsafe { register(uninitialized.as_mut_ptr(), 1, 0, true) };
        let rejected =
            unsafe { reml_raw_memory_read_handle_v1(uninitialized_handle, 8, 8, true, 1) };
        assert!(unsafe { crate::reml_is_ctor_tag(rejected, crate::RESULT_TAG_ERR) });
        unsafe { crate::dec_ref(rejected) };

        unsafe {
            crate::dec_ref(src_owner);
            crate::dec_ref(dst_owner);
            crate::dec_ref(moving_owner);
            crate::dec_ref(uninitialized_owner);
            crate::dec_ref(handle_slot_owner);
        }
    }

    #[test]
    fn opaque_handle_checks_and_unaligned_access_preserve_generation_and_commit_rules() {
        unsafe fn register(
            base: *mut u8,
            byte_len: usize,
            initialized_len: usize,
            writable: bool,
        ) -> (*mut c_void, *mut c_void) {
            let mut handle = std::ptr::null_mut();
            let mut owner = std::ptr::null_mut();
            let registered = unsafe {
                reml_raw_memory_register_handle_v1(
                    base as usize as u64,
                    byte_len as u64,
                    initialized_len as u64,
                    true,
                    writable,
                    &mut handle,
                    &mut owner,
                )
            };
            assert!(unsafe { crate::reml_is_ctor_tag(registered, crate::RESULT_TAG_OK) });
            unsafe { crate::dec_ref(registered) };
            (handle, owner)
        }

        let source_value = 0x0102_0304_0506_0708_i64;
        // 先頭を 8 バイト境界に固定し、add(1) が必ず非整列になるようにする。
        #[repr(align(8))]
        struct Aligned([u8; 9]);
        let mut aligned_storage = Aligned([0_u8; 9]);
        let unaligned_source = &mut aligned_storage.0;
        unaligned_source[1..].copy_from_slice(&source_value.to_ne_bytes());
        let (src, src_owner) =
            unsafe { register(unaligned_source.as_mut_ptr().add(1), 8, 8, false) };
        let promoted = unsafe { reml_raw_memory_require_non_null_handle_v1(src) };
        assert!(unsafe { crate::reml_is_ctor_tag(promoted, crate::RESULT_TAG_OK) });
        assert_eq!(unsafe { crate::reml_adt_payload(promoted) }, src);
        unsafe { crate::dec_ref(promoted) };

        let read = unsafe { reml_raw_memory_read_unaligned_handle_v1(src, 8, 8, true, 1) };
        assert!(unsafe { crate::reml_is_ctor_tag(read, crate::RESULT_TAG_OK) });
        assert_eq!(
            unsafe { crate::reml_unbox_i64(crate::reml_adt_payload(read)) },
            source_value
        );
        unsafe { crate::dec_ref(read) };
        let aligned_read = unsafe { reml_raw_memory_read_handle_v1(src, 8, 8, true, 1) };
        assert!(unsafe { crate::reml_is_ctor_tag(aligned_read, crate::RESULT_TAG_ERR) });
        unsafe { crate::dec_ref(aligned_read) };

        let mut aligned_destination = 0_i64;
        let (aligned_dst, aligned_owner) =
            unsafe { register((&mut aligned_destination as *mut i64).cast(), 8, 0, true) };
        let value = 41_i64;
        let written = unsafe {
            reml_raw_memory_write_handle_v1(
                aligned_dst,
                (&value as *const i64) as usize as u64,
                8,
                8,
                true,
                true,
            )
        };
        assert!(unsafe { crate::reml_is_ctor_tag(written, crate::RESULT_TAG_OK) });
        assert_eq!(aligned_destination, value);
        unsafe { crate::dec_ref(written) };

        let mut unaligned_destination = [0_u8; 9];
        let (unaligned_dst, unaligned_owner) =
            unsafe { register(unaligned_destination.as_mut_ptr().add(1), 8, 0, true) };
        let unaligned_written = unsafe {
            reml_raw_memory_write_handle_v1(
                unaligned_dst,
                (&value as *const i64) as usize as u64,
                8,
                8,
                true,
                false,
            )
        };
        assert!(unsafe { crate::reml_is_ctor_tag(unaligned_written, crate::RESULT_TAG_OK) });
        assert_eq!(&unaligned_destination[1..], &value.to_ne_bytes());
        unsafe { crate::dec_ref(unaligned_written) };

        unsafe { crate::dec_ref(src_owner) };
        let stale = unsafe { reml_raw_memory_require_non_null_handle_v1(src) };
        assert!(unsafe { crate::reml_is_ctor_tag(stale, crate::RESULT_TAG_ERR) });
        unsafe {
            crate::dec_ref(stale);
            crate::dec_ref(aligned_owner);
            crate::dec_ref(unaligned_owner);
        }
    }
}
