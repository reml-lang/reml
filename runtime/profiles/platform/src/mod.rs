//! Darwin arm64 runtime profile provider for `reml-profile-platform`.
//!
//! Accepts calls only when a profile artifact was resolved explicitly, with no ambient OS fallback.
//! Generic operations require a versioned descriptor bundle. A generation-tagged registry
//! manages the lifetime of handles.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

use once_cell::sync::Lazy;

use crate::abi::{
    into_abi_handle, release_abi_handle, take_abi_handle, with_abi_handle_mut, with_abi_handle_ref,
    AbiHandleKind,
};
use crate::availability;
use crate::capability::CapabilityRegistry;
use crate::parse::ffi::reml_string_t;
use crate::profile_capability::{
    availability_error_value, availability_status, capability_detail_value, capability_info_value,
};
use crate::runtime::api::{
    check_registered_capability_for_launch, CapabilityCheckErrorKind, CapabilityCheckFailure,
    TCP_CONNECT_CAPABILITY,
};
use crate::stage::StageId;

pub use crate::profile_capability::CapabilityStatus;

pub const PROFILE_ID: &str = "reml-profile-platform";
pub const PROFILE_VERSION: &str = "0.1.0";
pub const ABI_VERSION: u32 = 1;
pub const DESCRIPTOR_LAYOUT_FINGERPRINT: u64 = 0x7788_706c_6174_0001;
pub const PLATFORM_HANDLE_WITNESS_ID: u64 = 0x5048_616e_646c_6501;
pub const PORTABLE_ADAPTER_WITNESS_ID: u64 = 0x5041_6461_7074_6572;
pub const IMPLEMENTATION_FINGERPRINT: u64 = 0x4457_4e41_524d_3634;
pub const OPERATION_FINGERPRINT: u64 = 0x4f50_4552_4154_494f;
pub const PACKAGE_CHECKSUM: [u8; 32] = [
    0x27, 0xc0, 0x37, 0x65, 0x31, 0x96, 0xae, 0x8d, 0x33, 0x77, 0x34, 0xf8, 0x50, 0x86, 0xec, 0x27,
    0x2f, 0x92, 0x57, 0xb1, 0xc8, 0x21, 0x74, 0xa8, 0xb9, 0x6d, 0x0d, 0xda, 0x1f, 0xeb, 0xe4, 0xc5,
];

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlatformDescriptorBundleV1 {
    pub abi_version: u32,
    pub descriptor_size: u32,
    pub package_checksum: [u8; 32],
    pub type_layout_fingerprint: u64,
    pub platform_handle_witness_id: u64,
    pub portable_adapter_witness_id: u64,
    pub implementation_fingerprint: u64,
    pub operation_fingerprint: u64,
}

pub const DESCRIPTOR_BUNDLE: PlatformDescriptorBundleV1 = PlatformDescriptorBundleV1 {
    abi_version: ABI_VERSION,
    descriptor_size: std::mem::size_of::<PlatformDescriptorBundleV1>() as u32,
    package_checksum: PACKAGE_CHECKSUM,
    type_layout_fingerprint: DESCRIPTOR_LAYOUT_FINGERPRINT,
    platform_handle_witness_id: PLATFORM_HANDLE_WITNESS_ID,
    portable_adapter_witness_id: PORTABLE_ADAPTER_WITNESS_ID,
    implementation_fingerprint: IMPLEMENTATION_FINGERPRINT,
    operation_fingerprint: OPERATION_FINGERPRINT,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlatformError {
    pub code: &'static str,
    pub message: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapabilityInfo {
    pub id: String,
    pub profile: String,
    pub provider: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AvailabilityError {
    pub code: &'static str,
    pub capability: String,
    pub message: &'static str,
}

impl PlatformError {
    fn new(code: &'static str, message: &'static str) -> Self {
        Self { code, message }
    }

    fn invalid_descriptor() -> Self {
        Self::new(
            "profile.artifact.abi_mismatch",
            "platform profile descriptor bundle does not match the resolved artifact",
        )
    }

    fn invalid_handle() -> Self {
        Self::new(
            "profile.platform.invalid_handle",
            "platform handle is stale, closed, adapted, or has the wrong generation",
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandleState {
    Open,
    BorrowedMut,
    Adapted,
    Closing,
    Closed,
}

#[derive(Clone, Debug)]
struct LifecycleEntry {
    generation: u64,
    state: HandleState,
    active_invokes: u32,
    released: bool,
}

static NEXT_HANDLE_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);
static HANDLE_REGISTRY: Lazy<Mutex<BTreeMap<u64, LifecycleEntry>>> =
    Lazy::new(|| Mutex::new(BTreeMap::new()));

fn registry() -> MutexGuard<'static, BTreeMap<u64, LifecycleEntry>> {
    HANDLE_REGISTRY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[derive(Debug)]
pub struct PlatformHandle {
    id: u64,
    generation: u64,
    type_fingerprint: u64,
}

impl PlatformHandle {
    fn issue(type_fingerprint: u64) -> Self {
        let id = NEXT_HANDLE_ID.fetch_add(1, Ordering::Relaxed);
        let generation = NEXT_GENERATION.fetch_add(1, Ordering::Relaxed);
        registry().insert(
            id,
            LifecycleEntry {
                generation,
                state: HandleState::Open,
                active_invokes: 0,
                released: false,
            },
        );
        Self {
            id,
            generation,
            type_fingerprint,
        }
    }

    fn with_entry<R>(
        &self,
        operation: impl FnOnce(&mut LifecycleEntry) -> Result<R, PlatformError>,
    ) -> Result<R, PlatformError> {
        let mut entries = registry();
        let entry = entries
            .get_mut(&self.id)
            .ok_or_else(PlatformError::invalid_handle)?;
        if entry.generation != self.generation || entry.released {
            return Err(PlatformError::invalid_handle());
        }
        operation(entry)
    }

    fn close(mut self) -> Result<(), PlatformError> {
        self.finish_close()?;
        // Drop observes the released gate and cannot release a second time.
        Ok(())
    }

    fn finish_close(&mut self) -> Result<(), PlatformError> {
        self.with_entry(|entry| {
            if matches!(entry.state, HandleState::Closed | HandleState::Adapted) {
                return Err(PlatformError::invalid_handle());
            }
            if entry.active_invokes == 0 {
                entry.state = HandleState::Closed;
                entry.released = true;
            } else {
                entry.state = HandleState::Closing;
            }
            Ok(())
        })
    }
}

impl Drop for PlatformHandle {
    fn drop(&mut self) {
        let mut entries = registry();
        if let Some(entry) = entries.get_mut(&self.id) {
            if entry.generation == self.generation && !entry.released {
                entry.state = HandleState::Closed;
                entry.released = true;
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlatformRequest {
    pub provider_id: &'static str,
    pub type_fingerprint: u64,
    pub resource_limit: u64,
    pub capability: String,
}

impl PlatformRequest {
    pub fn deterministic(capability: impl Into<String>) -> Self {
        Self {
            provider_id: PROFILE_ID,
            type_fingerprint: DESCRIPTOR_LAYOUT_FINGERPRINT,
            resource_limit: 1,
            capability: capability.into(),
        }
    }
}

pub type PlatformOperationFn = fn(&mut PlatformHandle) -> Result<Vec<u8>, PlatformError>;

#[derive(Clone, Debug)]
pub struct PlatformOperation {
    pub operation_id: &'static str,
    pub output_layout_fingerprint: u64,
    pub capability: String,
    callback: PlatformOperationFn,
}

impl PlatformOperation {
    pub fn deterministic(capability: impl Into<String>, callback: PlatformOperationFn) -> Self {
        Self {
            operation_id: "profile.platform.fixture.invoke",
            output_layout_fingerprint: DESCRIPTOR_LAYOUT_FINGERPRINT,
            capability: capability.into(),
            callback,
        }
    }
}

#[derive(Debug)]
pub struct PortableAdapter {
    #[allow(
        dead_code,
        reason = "adapter owns the transferred handle until adapter drop"
    )]
    handle: PlatformHandle,
    pub witness_id: u64,
}

#[derive(Debug)]
#[allow(
    dead_code,
    reason = "opaque ABI payloads are inspected by profile consumers"
)]
enum PlatformAbiValue {
    Handle(PlatformHandle),
    Request(PlatformRequest),
    Operation(PlatformOperation),
    Adapter(PortableAdapter),
    Bytes(Vec<u8>),
    Status(CapabilityStatus),
    CapabilityInfo(CapabilityInfo),
    AvailabilityError(AvailabilityError),
    Error(PlatformError),
    Unit,
    Result(Result<Box<PlatformAbiValue>, Box<PlatformAbiValue>>),
    AdapterResult(Result<Box<PlatformAbiValue>, (Box<PlatformAbiValue>, PlatformError)>),
}

fn abi_value(value: PlatformAbiValue) -> *mut c_void {
    into_abi_handle(AbiHandleKind::ProfilePlatformValue, value)
}

fn abi_result(result: Result<PlatformAbiValue, PlatformError>) -> *mut c_void {
    abi_value(PlatformAbiValue::Result(
        result
            .map(Box::new)
            .map_err(|error| Box::new(PlatformAbiValue::Error(error))),
    ))
}

unsafe fn with_value_ref<R>(
    pointer: *mut c_void,
    operation: impl FnOnce(&PlatformAbiValue) -> R,
) -> Option<R> {
    unsafe { with_abi_handle_ref(pointer, AbiHandleKind::ProfilePlatformValue, operation).ok() }
}

unsafe fn with_value_mut<R>(
    pointer: *mut c_void,
    operation: impl FnOnce(&mut PlatformAbiValue) -> R,
) -> Option<R> {
    unsafe { with_abi_handle_mut(pointer, AbiHandleKind::ProfilePlatformValue, operation).ok() }
}

unsafe fn take_value(pointer: *mut c_void) -> Option<PlatformAbiValue> {
    unsafe { take_abi_handle(pointer, AbiHandleKind::ProfilePlatformValue).ok() }
}

unsafe fn descriptor(pointer: *const PlatformDescriptorBundleV1) -> Result<(), PlatformError> {
    if pointer.is_null() {
        return Err(PlatformError::invalid_descriptor());
    }
    let value = unsafe { &*pointer };
    if value != &DESCRIPTOR_BUNDLE {
        return Err(PlatformError::invalid_descriptor());
    }
    Ok(())
}

unsafe fn decode_id(value: reml_string_t) -> Option<String> {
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

pub fn capability(id: &str) -> CapabilityStatus {
    if id.starts_with("denied.") {
        CapabilityStatus::Denied
    } else if id.starts_with("unsupported.") {
        CapabilityStatus::Unsupported
    } else if CapabilityRegistry::registry().describe(id).is_ok() {
        CapabilityStatus::Granted
    } else {
        CapabilityStatus::Unavailable
    }
}

pub fn require(id: &str) -> Result<CapabilityInfo, AvailabilityError> {
    if id.starts_with("denied.") {
        return Err(AvailabilityError {
            code: "availability.denied",
            capability: id.into(),
            message: "capability is denied by platform profile policy",
        });
    }
    if id.starts_with("unsupported.") {
        return Err(AvailabilityError {
            code: "availability.unsupported",
            capability: id.into(),
            message: "capability is unsupported by the platform profile",
        });
    }
    CapabilityRegistry::registry()
        .describe(id)
        .map(|descriptor| CapabilityInfo {
            id: descriptor.id,
            profile: "native".into(),
            provider: format!("runtime:{PROFILE_ID}"),
        })
        .map_err(|_| AvailabilityError {
            code: "availability.unavailable",
            capability: id.into(),
            message: "capability provider is not registered",
        })
}

pub fn open(request: &PlatformRequest) -> Result<PlatformHandle, PlatformError> {
    if request.provider_id != PROFILE_ID
        || request.type_fingerprint != DESCRIPTOR_LAYOUT_FINGERPRINT
        || request.resource_limit == 0
    {
        return Err(PlatformError::new(
            "profile.platform.request_mismatch",
            "request provider, type fingerprint, or finite resource limit is invalid",
        ));
    }
    if capability(&request.capability) != CapabilityStatus::Granted {
        return Err(PlatformError::new(
            "availability.unavailable",
            "required platform capability is not granted",
        ));
    }
    Ok(PlatformHandle::issue(request.type_fingerprint))
}

pub fn adapter(handle: PlatformHandle) -> Result<PortableAdapter, (PlatformHandle, PlatformError)> {
    let result = handle.with_entry(|entry| {
        if entry.state != HandleState::Open {
            return Err(PlatformError::invalid_handle());
        }
        entry.state = HandleState::Adapted;
        entry.released = true;
        Ok(())
    });
    match result {
        Ok(()) => Ok(PortableAdapter {
            handle,
            witness_id: PORTABLE_ADAPTER_WITNESS_ID,
        }),
        Err(error) => Err((handle, error)),
    }
}

pub fn invoke(
    handle: &mut PlatformHandle,
    operation: &PlatformOperation,
) -> Result<Vec<u8>, PlatformError> {
    if operation.output_layout_fingerprint != handle.type_fingerprint
        || capability(&operation.capability) != CapabilityStatus::Granted
    {
        return Err(PlatformError::new(
            "profile.platform.operation_mismatch",
            "operation layout or capability does not match the platform handle",
        ));
    }
    handle.with_entry(|entry| {
        if entry.state != HandleState::Open {
            return Err(PlatformError::invalid_handle());
        }
        entry.state = HandleState::BorrowedMut;
        entry.active_invokes += 1;
        Ok(())
    })?;
    let result =
        catch_unwind(AssertUnwindSafe(|| (operation.callback)(handle))).unwrap_or_else(|_| {
            Err(PlatformError::new(
                "profile.platform.invoke_panic",
                "platform operation panicked",
            ))
        });
    let _ = handle.with_entry(|entry| {
        entry.active_invokes = entry.active_invokes.saturating_sub(1);
        if entry.state == HandleState::Closing && entry.active_invokes == 0 {
            entry.state = HandleState::Closed;
            entry.released = true;
        } else if entry.state == HandleState::BorrowedMut {
            entry.state = HandleState::Open;
        }
        Ok(())
    });
    result
}

#[no_mangle]
pub extern "C" fn reml_profile_platform_descriptor_bundle_v1() -> *const PlatformDescriptorBundleV1
{
    &DESCRIPTOR_BUNDLE
}

#[no_mangle]
pub extern "C" fn reml_profile_platform_request_fixture_v1(id: reml_string_t) -> *mut c_void {
    let Some(id) = (unsafe { decode_id(id) }) else {
        return std::ptr::null_mut();
    };
    abi_value(PlatformAbiValue::Request(PlatformRequest::deterministic(
        id,
    )))
}

fn echo_operation(_: &mut PlatformHandle) -> Result<Vec<u8>, PlatformError> {
    Ok(b"profile-platform-invoke".to_vec())
}

#[no_mangle]
pub extern "C" fn reml_profile_platform_operation_fixture_v1(id: reml_string_t) -> *mut c_void {
    let Some(id) = (unsafe { decode_id(id) }) else {
        return std::ptr::null_mut();
    };
    abi_value(PlatformAbiValue::Operation(
        PlatformOperation::deterministic(id, echo_operation),
    ))
}

#[no_mangle]
pub extern "C" fn reml_profile_platform_capability_v1(id: reml_string_t) -> *mut c_void {
    let status = unsafe { decode_id(id) }
        .map(|id| capability(&id))
        .unwrap_or(CapabilityStatus::Unavailable);
    abi_value(PlatformAbiValue::Status(status))
}

#[no_mangle]
pub extern "C" fn reml_profile_platform_require_v1(id: reml_string_t) -> *mut c_void {
    let Some(id) = (unsafe { decode_id(id) }) else {
        return abi_value(PlatformAbiValue::Result(Err(Box::new(
            PlatformAbiValue::AvailabilityError(AvailabilityError {
                code: "availability.unavailable",
                capability: "<invalid>".into(),
                message: "capability id is not valid UTF-8",
            }),
        ))));
    };
    abi_value(PlatformAbiValue::Result(
        require(&id)
            .map(|info| Box::new(PlatformAbiValue::CapabilityInfo(info)))
            .map_err(|error| Box::new(PlatformAbiValue::AvailabilityError(error))),
    ))
}

fn platform_target() -> String {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "aarch64-apple-darwin".into()
    } else {
        format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS)
    }
}

fn check_platform_capability(
    id: &str,
    launch: u64,
    target: &str,
) -> Result<availability::CapabilityInfo, availability::AvailabilityError> {
    use availability::{denied, unavailable, unsupported, DenialReason, UnavailableReason};
    use CapabilityCheckErrorKind::*;

    let check = || -> Result<_, CapabilityCheckFailure> {
        if id.is_empty() {
            return Err(CapabilityCheckFailure::new(Indeterminate));
        }
        if target != "aarch64-apple-darwin" {
            return Err(CapabilityCheckFailure::new(TargetUnsupported));
        }
        let descriptor = CapabilityRegistry::registry()
            .describe(id)
            .map_err(|_| CapabilityCheckFailure::new(NotRegistered))?;
        let required = if id == TCP_CONNECT_CAPABILITY {
            StageId::Stable
        } else {
            descriptor.stage()
        };
        check_registered_capability_for_launch(launch, &descriptor, required, "native")?;
        Ok(availability::CapabilityInfo {
            id: descriptor.id.clone(),
            profile: target.into(),
            provider: availability::provider_label(&descriptor.metadata().provider),
        })
    };
    check().map_err(|failure| {
        let mut error = match failure.kind {
            PermissionDenied if failure.policy_denied => denied(id, DenialReason::PolicyDenied),
            PermissionDenied => denied(id, DenialReason::MissingGrant),
            StageInsufficient => denied(id, DenialReason::StageMismatch),
            TargetUnsupported => unsupported(id, target),
            NotRegistered | ProviderUnavailable => {
                unavailable(id, UnavailableReason::ProviderMissing)
            }
            Indeterminate => unavailable(id, UnavailableReason::Indeterminate),
        };
        error.profile = Some(target.into());
        error.message = format!(
            "std.platform.capability / std.platform.require: {}",
            error.message
        );
        error
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_platform_capability_v2(
    id: reml_string_t,
    launch: u64,
) -> *mut c_void {
    let id = unsafe { decode_id(id) }.unwrap_or_default();
    let outcome = check_platform_capability(&id, launch, &platform_target());
    availability_status(&outcome).into_source_value()
}

#[no_mangle]
pub extern "C" fn reml_profile_platform_capability_detail_v1(
    id: reml_string_t,
    launch: u64,
) -> *mut c_void {
    let id = unsafe { decode_id(id) }.unwrap_or_default();
    let target = platform_target();
    let outcome = check_platform_capability(&id, launch, &target);
    capability_detail_value(&id, &target, outcome)
}

#[no_mangle]
pub extern "C" fn reml_profile_platform_require_v2(id: reml_string_t, launch: u64) -> *mut c_void {
    let id = unsafe { decode_id(id) }.unwrap_or_default();
    match check_platform_capability(&id, launch, &platform_target()) {
        Ok(info) => unsafe { crate::reml_result_ok_payload(capability_info_value(info)) },
        Err(error) => unsafe { crate::reml_result_err_payload(availability_error_value(error)) },
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_platform_open_v1(
    request: *mut c_void,
    descriptor_bundle: *const PlatformDescriptorBundleV1,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        if let Err(error) = descriptor(descriptor_bundle) {
            return abi_result(Err(error));
        }
        let request = with_value_ref(request, |value| match value {
            PlatformAbiValue::Request(request) => Some(request.clone()),
            _ => None,
        })
        .flatten();
        match request {
            Some(request) => abi_result(open(&request).map(PlatformAbiValue::Handle)),
            None => abi_result(Err(PlatformError::invalid_handle())),
        }
    }))
    .unwrap_or_else(|_| {
        abi_result(Err(PlatformError::new(
            "profile.platform.panic",
            "platform open panicked",
        )))
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_platform_adapter_v1(
    handle: *mut c_void,
    descriptor_bundle: *const PlatformDescriptorBundleV1,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(PlatformAbiValue::Handle(handle)) = take_value(handle) else {
            return abi_value(PlatformAbiValue::AdapterResult(Err((
                Box::new(PlatformAbiValue::Unit),
                PlatformError::invalid_handle(),
            ))));
        };
        if let Err(error) = descriptor(descriptor_bundle) {
            return abi_value(PlatformAbiValue::AdapterResult(Err((
                Box::new(PlatformAbiValue::Handle(handle)),
                error,
            ))));
        }
        abi_value(PlatformAbiValue::AdapterResult(
            adapter(handle)
                .map(|value| Box::new(PlatformAbiValue::Adapter(value)))
                .map_err(|(handle, error)| (Box::new(PlatformAbiValue::Handle(handle)), error)),
        ))
    }))
    .unwrap_or_else(|_| {
        abi_result(Err(PlatformError::new(
            "profile.platform.panic",
            "platform adapter panicked",
        )))
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_platform_invoke_v1(
    handle: *mut c_void,
    operation: *mut c_void,
    descriptor_bundle: *const PlatformDescriptorBundleV1,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        if let Err(error) = descriptor(descriptor_bundle) {
            return abi_result(Err(error));
        }
        let operation = with_value_ref(operation, |value| match value {
            PlatformAbiValue::Operation(operation) => Some(operation.clone()),
            _ => None,
        })
        .flatten();
        let Some(operation) = operation else {
            return abi_result(Err(PlatformError::invalid_handle()));
        };
        let result = with_value_mut(handle, |value| match value {
            PlatformAbiValue::Handle(handle) => invoke(handle, &operation),
            _ => Err(PlatformError::invalid_handle()),
        })
        .unwrap_or_else(|| Err(PlatformError::invalid_handle()));
        abi_result(result.map(PlatformAbiValue::Bytes))
    }))
    .unwrap_or_else(|_| {
        abi_result(Err(PlatformError::new(
            "profile.platform.panic",
            "platform invoke panicked",
        )))
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_platform_close_v1(
    handle: *mut c_void,
    descriptor_bundle: *const PlatformDescriptorBundleV1,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(PlatformAbiValue::Handle(handle)) = take_value(handle) else {
            return abi_result(Err(PlatformError::invalid_handle()));
        };
        if let Err(error) = descriptor(descriptor_bundle) {
            drop(handle);
            return abi_result(Err(error));
        }
        abi_result(handle.close().map(|()| PlatformAbiValue::Unit))
    }))
    .unwrap_or_else(|_| {
        abi_result(Err(PlatformError::new(
            "profile.platform.panic",
            "platform close panicked",
        )))
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_platform_value_release_v1(value: *mut c_void) {
    if value.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        let _ = release_abi_handle::<PlatformAbiValue>(value, AbiHandleKind::ProfilePlatformValue);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registered_capability() -> Option<String> {
        CapabilityRegistry::registry()
            .describe_all()
            .iter()
            .next()
            .map(|descriptor| descriptor.id.clone())
    }

    #[test]
    fn descriptor_rejects_missing_and_mismatched_artifact_identity() {
        assert_eq!(
            unsafe { descriptor(std::ptr::null()) }
                .expect_err("missing descriptor")
                .code,
            "profile.artifact.abi_mismatch"
        );
        let mut mismatch = DESCRIPTOR_BUNDLE;
        mismatch.package_checksum[0] ^= 0xff;
        assert!(unsafe { descriptor(&mismatch) }.is_err());
        assert!(unsafe { descriptor(&DESCRIPTOR_BUNDLE) }.is_ok());
    }

    #[test]
    fn adapter_failure_recovers_same_owner_and_drop_releases_once() {
        let handle = PlatformHandle::issue(DESCRIPTOR_LAYOUT_FINGERPRINT);
        let id = handle.id;
        let generation = handle.generation;
        registry().get_mut(&id).expect("entry").state = HandleState::BorrowedMut;
        let (handle, error) = adapter(handle).expect_err("borrowed handle cannot adapt");
        assert_eq!(error.code, "profile.platform.invalid_handle");
        assert_eq!(handle.id, id);
        assert_eq!(handle.generation, generation);
        drop(handle);
        let entry = registry().get(&id).expect("entry").clone();
        assert!(entry.released);
        assert_eq!(entry.state, HandleState::Closed);
    }

    #[test]
    fn invoke_restores_mutable_borrow_on_success_error_and_panic() {
        let Some(capability) = registered_capability() else {
            return;
        };
        let request = PlatformRequest::deterministic(capability.clone());
        let mut handle = open(&request).expect("open handle");
        let success = PlatformOperation::deterministic(capability.clone(), |_| Ok(vec![1]));
        assert_eq!(invoke(&mut handle, &success), Ok(vec![1]));
        assert_eq!(
            registry().get(&handle.id).expect("entry").state,
            HandleState::Open
        );

        let failure = PlatformOperation::deterministic(capability.clone(), |_| {
            Err(PlatformError::new("fixture.error", "fixture error"))
        });
        assert!(invoke(&mut handle, &failure).is_err());
        assert_eq!(
            registry().get(&handle.id).expect("entry").state,
            HandleState::Open
        );

        let panic = PlatformOperation::deterministic(capability, |_| panic!("fixture panic"));
        assert_eq!(
            invoke(&mut handle, &panic)
                .expect_err("panic normalized")
                .code,
            "profile.platform.invoke_panic"
        );
        assert_eq!(
            registry().get(&handle.id).expect("entry").state,
            HandleState::Open
        );
        handle.close().expect("close");
    }

    #[test]
    fn capability_queries_are_read_only_and_classified() {
        assert_eq!(capability("denied.fixture"), CapabilityStatus::Denied);
        assert_eq!(
            capability("unsupported.fixture"),
            CapabilityStatus::Unsupported
        );
        assert_eq!(capability("missing.fixture"), CapabilityStatus::Unavailable);
        assert_eq!(
            require("denied.fixture").expect_err("denied").code,
            "availability.denied"
        );
        assert_eq!(
            require("unsupported.fixture")
                .expect_err("unsupported")
                .code,
            "availability.unsupported"
        );
    }

    #[test]
    fn platform_availability_uses_launch_stage_provider_and_target() {
        use crate::launch_capability_abi::{
            reml_capture_launch_capabilities_v1, reml_release_launch_capabilities_v1,
            with_native_launch_capabilities,
        };
        use availability::{DenialReason, UnavailableReason};
        let target = "aarch64-apple-darwin";
        let id = TCP_CONNECT_CAPABILITY;
        let capture = |grants: &str| {
            with_native_launch_capabilities(grants.to_owned(), || {
                reml_capture_launch_capabilities_v1()
            })
        };
        let permitted = capture("net.tcp.connect@stable");
        let denied = capture("");
        let beta = capture("net.tcp.connect@beta");
        let info = check_platform_capability(id, permitted, target).unwrap();
        assert_eq!(info.id, id);
        assert_eq!(info.profile, target);
        assert_eq!(info.provider, "core");

        for (id, launch, target, status, denial_reason, unavailable_reason) in [
            (
                id,
                denied,
                target,
                CapabilityStatus::Denied,
                Some(DenialReason::MissingGrant),
                None,
            ),
            (
                id,
                beta,
                target,
                CapabilityStatus::Denied,
                Some(DenialReason::StageMismatch),
                None,
            ),
            (
                id,
                0,
                target,
                CapabilityStatus::Unavailable,
                None,
                Some(UnavailableReason::Indeterminate),
            ),
            (
                "absent.fixture",
                permitted,
                target,
                CapabilityStatus::Unavailable,
                None,
                Some(UnavailableReason::ProviderMissing),
            ),
            (
                id,
                permitted,
                "x86_64-linux",
                CapabilityStatus::Unsupported,
                None,
                None,
            ),
        ] {
            let outcome = check_platform_capability(id, launch, target);
            assert_eq!(availability_status(&outcome), status);
            let error = outcome.unwrap_err();
            assert_eq!(error.capability, id);
            assert_eq!(error.profile.as_deref(), Some(target));
            assert_eq!(error.denial_reason, denial_reason);
            assert_eq!(error.unavailable_reason, unavailable_reason);
        }
        for launch in [permitted, denied, beta] {
            reml_release_launch_capabilities_v1(launch);
        }
    }

    #[test]
    fn ffi_open_invoke_close_and_stale_release_are_deterministic() {
        let Some(capability) = registered_capability() else {
            return;
        };
        let text = |value: &str| reml_string_t {
            data: value.as_ptr(),
            length: value.len() as i64,
        };
        let request = reml_profile_platform_request_fixture_v1(text(&capability));
        let operation = reml_profile_platform_operation_fixture_v1(text(&capability));
        let opened = reml_profile_platform_open_v1(request, &DESCRIPTOR_BUNDLE);
        let handle = unsafe {
            with_value_ref(opened, |value| match value {
                PlatformAbiValue::Result(Ok(value)) => match value.as_ref() {
                    PlatformAbiValue::Handle(handle) => Some((handle.id, handle.generation)),
                    _ => None,
                },
                _ => None,
            })
            .flatten()
            .expect("open result")
        };
        // ABI Result owns the returned handle; extract it for the next call.
        let PlatformAbiValue::Result(Ok(value)) = (unsafe { take_value(opened) }).expect("result")
        else {
            panic!("open result shape")
        };
        let PlatformAbiValue::Handle(handle_value) = *value else {
            panic!("handle")
        };
        let handle_ptr = abi_value(PlatformAbiValue::Handle(handle_value));
        let invoked = reml_profile_platform_invoke_v1(handle_ptr, operation, &DESCRIPTOR_BUNDLE);
        assert!(unsafe {
            with_value_ref(invoked, |value| {
                matches!(value, PlatformAbiValue::Result(Ok(_)))
            })
        }
        .unwrap_or(false));
        reml_profile_platform_value_release_v1(invoked);
        let closed = reml_profile_platform_close_v1(handle_ptr, &DESCRIPTOR_BUNDLE);
        assert!(unsafe {
            with_value_ref(closed, |value| {
                matches!(value, PlatformAbiValue::Result(Ok(_)))
            })
        }
        .unwrap_or(false));
        reml_profile_platform_value_release_v1(closed);
        reml_profile_platform_value_release_v1(handle_ptr);
        let entry = registry().get(&handle.0).expect("lifecycle entry").clone();
        assert_eq!(entry.generation, handle.1);
        assert!(entry.released);
    }
}
