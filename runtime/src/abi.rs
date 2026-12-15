//! Shared input decoders and panic sanitization for the C ABI boundary.
//!
//! Centralizes conversion from raw pointers to safe Rust values for ABI exports.
//! The decoder checks null pointers, lengths, and UTF-8 where applicable. The ABI caller
//! must guarantee that the pointer itself is valid.

use std::borrow::Cow;
use std::collections::HashMap;
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

use once_cell::sync::Lazy;

/// Version of the checked ABI envelope and handle header.
pub(crate) const ABI_VERSION_V1: u32 = reml_contracts::execution::EXECUTION_RUNTIME_ABI_VERSION;
const ABI_HANDLE_MAGIC: u64 = 0x5245_4D4C_4142_4931;

/// Stable error codes that can cross the ABI boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AbiErrorCode {
    /// Negative length.
    NegativeLength,
    /// Nonzero length paired with a null pointer.
    NullWithNonZeroLength,
    /// The ABI length cannot be represented as a `usize`.
    LengthOverflow,
    /// The strict UTF-8 decoder found invalid bytes.
    InvalidUtf8,
    /// A panic was caught inside an ABI entry point.
    Panic,
    /// Null handle.
    NullHandle,
    /// Incorrect handle magic.
    HandleMagicMismatch,
    /// Incompatible handle ABI version.
    HandleVersionMismatch,
    /// Incorrect handle type.
    HandleTypeMismatch,
    /// The API implementation is unavailable with these build features.
    #[cfg_attr(feature = "numeric", allow(dead_code))]
    FeatureUnavailable,
    /// The raw slice pointer is misaligned for the element type.
    MisalignedPointer,
    /// The checked handle generation differs from that of the current owner.
    HandleGenerationMismatch,
    /// The checked handle has already been released.
    HandleReleased,
    /// The iterator input uses an unrecognized ABI handle format.
    InvalidIteratorInput,
    /// The checked numeric API received an invalid payload type.
    #[cfg_attr(
        not(feature = "numeric"),
        expect(dead_code, reason = "reserved stable checked-numeric error code")
    )]
    NumericInvalidInput,
    /// The checked numeric API calculation failed for a semantic reason.
    #[cfg_attr(
        not(feature = "numeric"),
        expect(dead_code, reason = "reserved stable checked-numeric error code")
    )]
    NumericComputationFailed,
}

impl AbiErrorCode {
    /// Returns the stable code for diagnostics and error envelopes.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::NegativeLength => "runtime.abi.negative_length",
            Self::NullWithNonZeroLength => "runtime.abi.null_with_nonzero_length",
            Self::LengthOverflow => "runtime.abi.length_overflow",
            Self::InvalidUtf8 => "runtime.abi.invalid_utf8",
            Self::Panic => "runtime.abi.panic",
            Self::NullHandle => "runtime.abi.null_handle",
            Self::HandleMagicMismatch => "runtime.abi.handle_magic_mismatch",
            Self::HandleVersionMismatch => "runtime.abi.handle_version_mismatch",
            Self::HandleTypeMismatch => "runtime.abi.handle_type_mismatch",
            Self::FeatureUnavailable => "runtime.feature.unavailable",
            Self::MisalignedPointer => "runtime.abi.misaligned_pointer",
            Self::HandleGenerationMismatch => "runtime.abi.handle_generation_mismatch",
            Self::HandleReleased => "runtime.abi.handle_released",
            Self::InvalidIteratorInput => "runtime.abi.invalid_iterator_input",
            Self::NumericInvalidInput => "runtime.numeric.invalid_input",
            Self::NumericComputationFailed => "runtime.numeric.computation_failed",
        }
    }
}

/// ABI error that retains neither pointer addresses nor panic payloads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AbiError {
    code: AbiErrorCode,
}

impl AbiError {
    const fn new(code: AbiErrorCode) -> Self {
        Self { code }
    }

    /// Returns the stable error code.
    pub(crate) const fn code(self) -> AbiErrorCode {
        self.code
    }

    /// Creates an error without a payload from a code the caller already determined.
    #[cfg_attr(feature = "numeric", allow(dead_code))]
    pub(crate) const fn from_code(code: AbiErrorCode) -> Self {
        Self::new(code)
    }
}

/// Borrowed string returned by the checked ABI.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AbiStringRef {
    /// UTF-8 bytes owned by the runtime's static storage.
    pub data: *const u8,
    /// Length in bytes.
    pub length: i64,
}

impl AbiStringRef {
    const fn from_static(value: &'static str) -> Self {
        Self {
            data: value.as_ptr(),
            length: value.len() as i64,
        }
    }

    const fn empty() -> Self {
        Self::from_static("")
    }
}

/// Common envelope for checked ABI operations that return pointers.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AbiResult {
    /// envelope ABI version.
    pub abi_version: u32,
    /// Status code. Zero means success, and one means error.
    pub status: u32,
    /// Owned or borrowed pointer on success, according to the entry point's contract.
    pub value: *mut c_void,
    /// Stable error code borrowed from the runtime's static storage on error.
    pub error_code: AbiStringRef,
}

impl AbiResult {
    /// Wraps a successful pointer result.
    pub(crate) const fn ok(value: *mut c_void) -> Self {
        Self {
            abi_version: ABI_VERSION_V1,
            status: 0,
            value,
            error_code: AbiStringRef::empty(),
        }
    }

    /// Wraps an error without a payload.
    pub(crate) const fn error(error: AbiError) -> Self {
        Self {
            abi_version: ABI_VERSION_V1,
            status: 1,
            value: std::ptr::null_mut(),
            error_code: AbiStringRef::from_static(error.code().as_str()),
        }
    }

    /// Normalizes both panics and ordinary errors into the same envelope.
    pub(crate) fn caught(result: Result<Result<*mut c_void, AbiError>, AbiError>) -> Self {
        match result {
            Ok(Ok(value)) => Self::ok(value),
            Ok(Err(error)) | Err(error) => Self::error(error),
        }
    }
}

/// Checked ABI envelope for an `f64` result.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AbiF64Result {
    /// envelope ABI version.
    pub abi_version: u32,
    /// Status code. Zero means success, and one means error.
    pub status: u32,
    /// Result on success. This field is meaningless on error.
    pub value: f64,
    /// Stable error code borrowed from the runtime's static storage on error.
    pub error_code: AbiStringRef,
}

/// Owned opaque handle reference with a generation number.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AbiOwnedHandle {
    /// Pointer to the opaque allocation.
    pub pointer: *mut c_void,
    /// Allocation generation, used to detect reuse of a stale pointer.
    pub generation: u64,
}

/// Checked ABI envelope for an owned handle with a generation number.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AbiOwnedHandleResult {
    /// envelope ABI version.
    pub abi_version: u32,
    /// Status code. Zero means success, and one means error.
    pub status: u32,
    /// Owned handle on success.
    pub handle: AbiOwnedHandle,
    /// Stable error code borrowed from the runtime's static storage on error.
    pub error_code: AbiStringRef,
}

impl AbiOwnedHandleResult {
    pub(crate) const fn ok(handle: AbiOwnedHandle) -> Self {
        Self {
            abi_version: ABI_VERSION_V1,
            status: 0,
            handle,
            error_code: AbiStringRef::empty(),
        }
    }

    pub(crate) const fn error(error: AbiError) -> Self {
        Self {
            abi_version: ABI_VERSION_V1,
            status: 1,
            handle: AbiOwnedHandle {
                pointer: std::ptr::null_mut(),
                generation: 0,
            },
            error_code: AbiStringRef::from_static(error.code().as_str()),
        }
    }

    pub(crate) fn caught(result: Result<Result<AbiOwnedHandle, AbiError>, AbiError>) -> Self {
        match result {
            Ok(Ok(handle)) => Self::ok(handle),
            Ok(Err(error)) | Err(error) => Self::error(error),
        }
    }
}

impl AbiF64Result {
    #[cfg_attr(not(feature = "numeric"), allow(dead_code))]
    pub(crate) const fn ok(value: f64) -> Self {
        Self {
            abi_version: ABI_VERSION_V1,
            status: 0,
            value,
            error_code: AbiStringRef::empty(),
        }
    }

    pub(crate) const fn error(error: AbiError) -> Self {
        Self {
            abi_version: ABI_VERSION_V1,
            status: 1,
            value: 0.0,
            error_code: AbiStringRef::from_static(error.code().as_str()),
        }
    }
}

/// Checked ABI envelope for an optional `f64` result.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AbiOptionalF64Result {
    /// envelope ABI version.
    pub abi_version: u32,
    /// Status code. Zero means success, and one means error.
    pub status: u32,
    /// Option tag on success. Zero means None, and one means Some.
    pub has_value: u32,
    /// Result when `has_value=1`. This field is meaningless for None or on error.
    pub value: f64,
    /// Stable error code borrowed from the runtime's static storage on error.
    pub error_code: AbiStringRef,
}

impl AbiOptionalF64Result {
    #[cfg_attr(not(feature = "numeric"), allow(dead_code))]
    pub(crate) const fn ok(value: Option<f64>) -> Self {
        match value {
            Some(value) => Self {
                abi_version: ABI_VERSION_V1,
                status: 0,
                has_value: 1,
                value,
                error_code: AbiStringRef::empty(),
            },
            None => Self {
                abi_version: ABI_VERSION_V1,
                status: 0,
                has_value: 0,
                value: 0.0,
                error_code: AbiStringRef::empty(),
            },
        }
    }

    pub(crate) const fn error(error: AbiError) -> Self {
        Self {
            abi_version: ABI_VERSION_V1,
            status: 1,
            has_value: 0,
            value: 0.0,
            error_code: AbiStringRef::from_static(error.code().as_str()),
        }
    }
}

/// Checked ABI envelope that returns a linear regression record with a fixed layout.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AbiLinearModelResult {
    /// envelope ABI version.
    pub abi_version: u32,
    /// Status code. Zero means success, and one means error.
    pub status: u32,
    /// Slope of the regression line.
    pub slope: f64,
    /// Intercept of the regression line.
    pub intercept: f64,
    /// Coefficient of determination.
    pub r_squared: f64,
    /// Stable error code borrowed from the runtime's static storage on error.
    pub error_code: AbiStringRef,
}

impl AbiLinearModelResult {
    #[cfg_attr(not(feature = "numeric"), allow(dead_code))]
    pub(crate) const fn ok(slope: f64, intercept: f64, r_squared: f64) -> Self {
        Self {
            abi_version: ABI_VERSION_V1,
            status: 0,
            slope,
            intercept,
            r_squared,
            error_code: AbiStringRef::empty(),
        }
    }

    pub(crate) const fn error(error: AbiError) -> Self {
        Self {
            abi_version: ABI_VERSION_V1,
            status: 1,
            slope: 0.0,
            intercept: 0.0,
            r_squared: 0.0,
            error_code: AbiStringRef::from_static(error.code().as_str()),
        }
    }
}

/// Handle type tag for the checked diagnostics pilot.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AbiHandleKind {
    DiagnosticBuilder = 1,
    Diagnostic = 2,
    OfficialDbValue = 3,
    ProfileHostValue = 4,
    ProfileWebValue = 5,
    OfficialArchiveValue = 6,
    OfficialEncodeValue = 7,
    StdEncodeCodecValue = 8,
    ProfilePlatformValue = 9,
}

#[repr(C)]
struct AbiHandle<T> {
    magic: u64,
    abi_version: u32,
    kind: u32,
    value: T,
}

/// Maps external checked-v1 handle tokens to allocations that only the runtime dereferences.
/// A token is distinct from an allocation address and is never reused within the process, preventing allocator ABA.
static ABI_HANDLE_OWNERS: Lazy<Mutex<HashMap<usize, usize>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));
static NEXT_ABI_HANDLE_TOKEN: AtomicUsize = AtomicUsize::new(1);

fn lock_abi_handle_owners() -> MutexGuard<'static, HashMap<usize, usize>> {
    ABI_HANDLE_OWNERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Transfers an owned Rust value to a versioned ABI handle.
pub(crate) fn into_abi_handle<T>(kind: AbiHandleKind, value: T) -> *mut c_void {
    let allocation = Box::into_raw(Box::new(AbiHandle {
        magic: ABI_HANDLE_MAGIC,
        abi_version: ABI_VERSION_V1,
        kind: kind as u32,
        value,
    })) as usize;
    let token = NEXT_ABI_HANDLE_TOKEN
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
            (current < usize::MAX).then_some(current + 1)
        })
        .expect("checked ABI handle token space exhausted");
    lock_abi_handle_owners().insert(token, allocation);
    token as *mut c_void
}

unsafe fn validate_handle_header<T>(
    pointer: *mut c_void,
    expected: AbiHandleKind,
    owners: &HashMap<usize, usize>,
) -> Result<*mut AbiHandle<T>, AbiError> {
    if pointer.is_null() {
        return Err(AbiError::new(AbiErrorCode::NullHandle));
    }
    let allocation = owners
        .get(&(pointer as usize))
        .copied()
        .ok_or_else(|| AbiError::new(AbiErrorCode::HandleReleased))?;
    let handle = allocation as *mut AbiHandle<T>;
    if unsafe { (*handle).magic } != ABI_HANDLE_MAGIC {
        return Err(AbiError::new(AbiErrorCode::HandleMagicMismatch));
    }
    if unsafe { (*handle).abi_version } != ABI_VERSION_V1 {
        return Err(AbiError::new(AbiErrorCode::HandleVersionMismatch));
    }
    if unsafe { (*handle).kind } != expected as u32 {
        return Err(AbiError::new(AbiErrorCode::HandleTypeMismatch));
    }
    Ok(handle)
}

/// Checks the version and type, then mutably borrows the handle's value for the duration of the call.
pub(crate) unsafe fn with_abi_handle_mut<T, R>(
    pointer: *mut c_void,
    expected: AbiHandleKind,
    operation: impl FnOnce(&mut T) -> R,
) -> Result<R, AbiError> {
    let owners = lock_abi_handle_owners();
    let handle = unsafe { validate_handle_header::<T>(pointer, expected, &owners)? };
    Ok(operation(unsafe { &mut (*handle).value }))
}

/// Checks the version and type, then borrows the handle's value for the duration of the call.
pub(crate) unsafe fn with_abi_handle_ref<T, R>(
    pointer: *mut c_void,
    expected: AbiHandleKind,
    operation: impl FnOnce(&T) -> R,
) -> Result<R, AbiError> {
    let owners = lock_abi_handle_owners();
    let handle = unsafe { validate_handle_header::<T>(pointer, expected, &owners)? };
    Ok(operation(unsafe { &(*handle).value }))
}

/// Consumes an owned handle once and returns its inner value.
pub(crate) unsafe fn take_abi_handle<T>(
    pointer: *mut c_void,
    expected: AbiHandleKind,
) -> Result<T, AbiError> {
    let mut owners = lock_abi_handle_owners();
    let handle = unsafe { validate_handle_header::<T>(pointer, expected, &owners)? };
    owners.remove(&(pointer as usize));
    Ok(unsafe { Box::from_raw(handle) }.value)
}

/// Consumes and releases an owned handle once.
pub(crate) unsafe fn release_abi_handle<T>(
    pointer: *mut c_void,
    expected: AbiHandleKind,
) -> Result<(), AbiError> {
    drop(unsafe { take_abi_handle::<T>(pointer, expected)? });
    Ok(())
}

#[cfg(test)]
#[allow(dead_code)]
pub(crate) unsafe fn overwrite_abi_handle_version<T>(pointer: *mut c_void, version: u32) {
    let owners = lock_abi_handle_owners();
    assert!(
        owners.contains_key(&(pointer as usize)),
        "test handle must be live"
    );
    let handle = *owners.get(&(pointer as usize)).unwrap() as *mut AbiHandle<T>;
    unsafe { (*handle).abi_version = version };
}

#[cfg(test)]
#[allow(dead_code)]
pub(crate) unsafe fn overwrite_abi_handle_kind<T>(pointer: *mut c_void, kind: AbiHandleKind) {
    let owners = lock_abi_handle_owners();
    assert!(
        owners.contains_key(&(pointer as usize)),
        "test handle must be live"
    );
    let handle = *owners.get(&(pointer as usize)).unwrap() as *mut AbiHandle<T>;
    unsafe { (*handle).kind = kind as u32 };
}

/// Decoder for borrowed UTF-8 string input.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AbiStrInput {
    data: *const u8,
    length: i64,
}

impl AbiStrInput {
    /// Wraps a C ABI pointer and length in a decoder.
    pub(crate) const fn new(data: *const u8, length: i64) -> Self {
        Self { data, length }
    }

    /// Validates and decodes the input as a byte slice.
    ///
    /// # Safety
    ///
    /// If `data` is non-null and `length > 0`, the caller must ensure that the allocation
    /// remains readable for `length` bytes throughout decoding.
    pub(crate) unsafe fn decode_bytes(&self) -> Result<&[u8], AbiError> {
        if self.length < 0 {
            return Err(AbiError::new(AbiErrorCode::NegativeLength));
        }
        let length = usize::try_from(self.length)
            .map_err(|_| AbiError::new(AbiErrorCode::LengthOverflow))?;
        if length == 0 {
            return Ok(&[]);
        }
        if self.data.is_null() {
            return Err(AbiError::new(AbiErrorCode::NullWithNonZeroLength));
        }
        Ok(unsafe { std::slice::from_raw_parts(self.data, length) })
    }

    /// Decodes the input as strict UTF-8.
    ///
    /// # Safety
    ///
    /// The caller must satisfy the same pointer validity contract as [`Self::decode_bytes`].
    pub(crate) unsafe fn decode_utf8(&self) -> Result<&str, AbiError> {
        let bytes = unsafe { self.decode_bytes()? };
        std::str::from_utf8(bytes).map_err(|_| AbiError::new(AbiErrorCode::InvalidUtf8))
    }

    /// Decodes lossy UTF-8 for legacy compatibility entry points.
    ///
    /// Preserves pointer and length errors, replacing only invalid UTF-8 sequences
    /// with the replacement character.
    ///
    /// # Safety
    ///
    /// The caller must satisfy the same pointer validity contract as [`Self::decode_bytes`].
    pub(crate) unsafe fn decode_utf8_lossy(&self) -> Result<Cow<'_, str>, AbiError> {
        Ok(String::from_utf8_lossy(unsafe { self.decode_bytes()? }))
    }
}

/// Validates a pointer and length as a typed slice.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AbiSliceInput<T> {
    data: *const T,
    length: i64,
}

impl<T> AbiSliceInput<T> {
    /// Wraps a C ABI pointer and length in a decoder.
    pub(crate) const fn new(data: *const T, length: i64) -> Self {
        Self { data, length }
    }

    /// Validates and decodes the input as a slice.
    ///
    /// # Safety
    ///
    /// If `data` is non-null and `length > 0`, the caller must ensure that the pointer is aligned for `T`
    /// and that the allocation remains readable for `length` elements throughout decoding.
    pub(crate) unsafe fn decode(&self) -> Result<&[T], AbiError> {
        if self.length < 0 {
            return Err(AbiError::new(AbiErrorCode::NegativeLength));
        }
        let length = usize::try_from(self.length)
            .map_err(|_| AbiError::new(AbiErrorCode::LengthOverflow))?;
        if length == 0 {
            return Ok(&[]);
        }
        if self.data.is_null() {
            return Err(AbiError::new(AbiErrorCode::NullWithNonZeroLength));
        }
        if !(self.data as usize).is_multiple_of(std::mem::align_of::<T>()) {
            return Err(AbiError::new(AbiErrorCode::MisalignedPointer));
        }
        let byte_length = std::mem::size_of::<T>()
            .checked_mul(length)
            .ok_or_else(|| AbiError::new(AbiErrorCode::LengthOverflow))?;
        if byte_length > isize::MAX as usize {
            return Err(AbiError::new(AbiErrorCode::LengthOverflow));
        }
        Ok(unsafe { std::slice::from_raw_parts(self.data, length) })
    }
}

/// Converts a panic to an ABI error without exposing its payload.
pub(crate) fn catch_abi_unwind<T>(f: impl FnOnce() -> T) -> Result<T, AbiError> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|_| AbiError::new(AbiErrorCode::Panic))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use proptest::prelude::*;

    use super::{
        catch_abi_unwind, into_abi_handle, release_abi_handle, AbiErrorCode, AbiF64Result,
        AbiHandleKind, AbiLinearModelResult, AbiOptionalF64Result, AbiOwnedHandle,
        AbiOwnedHandleResult, AbiResult, AbiSliceInput, AbiStrInput, AbiStringRef,
    };

    static TEST_HANDLE_DROPS: AtomicUsize = AtomicUsize::new(0);

    struct DropProbe;

    impl Drop for DropProbe {
        fn drop(&mut self) {
            TEST_HANDLE_DROPS.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn checked_handle_releases_payload_once_and_never_reuses_token() {
        TEST_HANDLE_DROPS.store(0, Ordering::SeqCst);
        let first = into_abi_handle(AbiHandleKind::DiagnosticBuilder, DropProbe);
        assert!(unsafe {
            release_abi_handle::<DropProbe>(first, AbiHandleKind::DiagnosticBuilder)
        }
        .is_ok());
        assert_eq!(TEST_HANDLE_DROPS.load(Ordering::SeqCst), 1);

        let replacement = into_abi_handle(AbiHandleKind::DiagnosticBuilder, DropProbe);
        assert_ne!(first, replacement);
        let stale =
            unsafe { release_abi_handle::<DropProbe>(first, AbiHandleKind::DiagnosticBuilder) }
                .expect_err("stale token must not release replacement");
        assert_eq!(stale.code(), AbiErrorCode::HandleReleased);
        assert_eq!(TEST_HANDLE_DROPS.load(Ordering::SeqCst), 1);
        assert!(unsafe {
            release_abi_handle::<DropProbe>(replacement, AbiHandleKind::DiagnosticBuilder)
        }
        .is_ok());
        assert_eq!(TEST_HANDLE_DROPS.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn null_zero_length_is_valid_empty_string() {
        let input = AbiStrInput::new(std::ptr::null(), 0);
        assert_eq!(unsafe { input.decode_utf8() }.expect("empty"), "");
    }

    #[test]
    fn null_nonzero_and_negative_length_are_rejected() {
        let null = AbiStrInput::new(std::ptr::null(), 1);
        assert_eq!(
            unsafe { null.decode_bytes() }
                .expect_err("null error")
                .code(),
            AbiErrorCode::NullWithNonZeroLength
        );
        let negative = AbiStrInput::new(std::ptr::null(), -1);
        assert_eq!(
            unsafe { negative.decode_bytes() }
                .expect_err("negative error")
                .code(),
            AbiErrorCode::NegativeLength
        );
    }

    #[test]
    fn strict_and_lossy_utf8_policies_are_distinct() {
        let invalid = [0xff];
        let input = AbiStrInput::new(invalid.as_ptr(), 1);
        assert_eq!(
            unsafe { input.decode_utf8() }
                .expect_err("strict error")
                .code(),
            AbiErrorCode::InvalidUtf8
        );
        assert_eq!(unsafe { input.decode_utf8_lossy() }.expect("lossy"), "�");
    }

    #[test]
    fn panic_is_sanitized_to_stable_code() {
        let error =
            catch_abi_unwind(|| panic!("secret panic payload")).expect_err("panic must be caught");
        assert_eq!(error.code(), AbiErrorCode::Panic);
        assert_eq!(error.code().as_str(), "runtime.abi.panic");
    }

    #[test]
    fn slice_rejects_null_nonzero_and_decodes_aligned_values() {
        let null = AbiSliceInput::<u32>::new(std::ptr::null(), 1);
        assert_eq!(
            unsafe { null.decode() }
                .expect_err("null slice error")
                .code(),
            AbiErrorCode::NullWithNonZeroLength
        );

        let values = [1_u32, 2, 3];
        let input = AbiSliceInput::new(values.as_ptr(), values.len() as i64);
        assert_eq!(unsafe { input.decode() }.expect("slice"), &values);
    }

    #[test]
    fn slice_rejects_misaligned_pointer_before_dereference() {
        let bytes = [0_u8; 8];
        let misaligned = unsafe { bytes.as_ptr().add(1) }.cast::<u32>();
        let input = AbiSliceInput::new(misaligned, 1);
        assert_eq!(
            unsafe { input.decode() }
                .expect_err("misaligned slice error")
                .code(),
            AbiErrorCode::MisalignedPointer
        );
    }

    proptest! {
        #[test]
        fn every_negative_string_length_is_rejected(length in i64::MIN..=-1_i64) {
            let input = AbiStrInput::new(std::ptr::null(), length);
            prop_assert_eq!(
                unsafe { input.decode_bytes() }.expect_err("negative length").code(),
                AbiErrorCode::NegativeLength
            );
        }

        #[test]
        fn strict_utf8_decoder_matches_standard_validation(bytes in prop::collection::vec(any::<u8>(), 0..4096)) {
            let input = AbiStrInput::new(bytes.as_ptr(), bytes.len() as i64);
            let decoded = unsafe { input.decode_utf8() };
            prop_assert_eq!(decoded.is_ok(), std::str::from_utf8(&bytes).is_ok());
        }
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn checked_v1_layout_matches_native_c_header() {
        use std::mem::{align_of, offset_of, size_of};

        assert_eq!(
            (size_of::<AbiStringRef>(), align_of::<AbiStringRef>()),
            (16, 8)
        );
        assert_eq!((size_of::<AbiResult>(), align_of::<AbiResult>()), (32, 8));
        assert_eq!(
            (size_of::<AbiF64Result>(), align_of::<AbiF64Result>()),
            (32, 8)
        );
        assert_eq!(
            (
                size_of::<AbiOptionalF64Result>(),
                align_of::<AbiOptionalF64Result>()
            ),
            (40, 8)
        );
        assert_eq!(
            (size_of::<AbiOwnedHandle>(), align_of::<AbiOwnedHandle>()),
            (16, 8)
        );
        assert_eq!(
            (
                size_of::<AbiOwnedHandleResult>(),
                align_of::<AbiOwnedHandleResult>()
            ),
            (40, 8)
        );
        assert_eq!(
            (
                size_of::<AbiLinearModelResult>(),
                align_of::<AbiLinearModelResult>()
            ),
            (48, 8)
        );
        assert_eq!(offset_of!(AbiOwnedHandleResult, handle), 8);
        assert_eq!(offset_of!(AbiOwnedHandleResult, error_code), 24);
        assert_eq!(offset_of!(AbiLinearModelResult, slope), 8);
        assert_eq!(offset_of!(AbiLinearModelResult, error_code), 32);
    }
}
