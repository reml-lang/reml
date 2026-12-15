//! GPUプロファイルの提供元選択、デバイスの所有権、送信と終了。

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use once_cell::sync::Lazy;
use reml_contracts::stdlib::v3::{GraphicsProfileProvider, GPU_CONFORMANCE_MASK, GPU_SYSTEM_MASK};

use crate::profile_graphics::{selected_provider, AvailabilityFailure};

mod compute;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod metal;

const DEVICE_ID: &str = "reml-conformance-gpu-0";
const DEVICE_NAME: &str = "Reml deterministic conformance GPU";
const COMMAND_CODEC: &str = "reml.gpu.noop/1";
const MAX_COMMAND_BYTES: usize = 1_048_576;
const MAX_IN_FLIGHT: usize = 64;

static LIVE_VALUES: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GpuDeviceInfo {
    pub id: String,
    pub name: String,
    pub backend: String,
    pub command_codecs: Vec<String>,
    pub max_command_bytes: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeviceLimits {
    pub max_command_bytes: usize,
    pub max_in_flight_submissions: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommandBuffer {
    pub codec: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum GpuErrorKind {
    ProviderMissing = 0,
    Unsupported = 1,
    Unavailable = 2,
    Denied = 3,
    InvalidDescriptor = 4,
    InvalidLimits = 5,
    InvalidCommands = 6,
    Busy = 7,
    Timeout = 8,
    Closed = 9,
    ProviderFailure = 10,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GpuError {
    pub kind: GpuErrorKind,
    pub code: &'static str,
    pub message: &'static str,
    pub context: BTreeMap<String, String>,
}

impl GpuError {
    fn new(kind: GpuErrorKind, code: &'static str, message: &'static str) -> Self {
        Self {
            kind,
            code,
            message,
            context: BTreeMap::new(),
        }
    }
}

#[derive(Debug)]
struct DeviceState {
    backend: DeviceBackend,
    closed: bool,
    max_command_bytes: usize,
    max_in_flight: usize,
    in_flight: usize,
}

#[derive(Debug)]
enum DeviceBackend {
    Conformance,
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    Metal(metal::Device),
}

#[derive(Debug)]
pub struct GpuDevice(Arc<Mutex<DeviceState>>);

#[derive(Debug)]
pub struct Submission(SubmissionState);

#[derive(Debug)]
enum SubmissionState {
    Conformance {
        device: Option<Arc<Mutex<DeviceState>>>,
        outcome: Result<(), GpuError>,
    },
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    Metal(Arc<metal::Completion>),
}

fn release_in_flight(device: &Mutex<DeviceState>) {
    let mut device = device
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    device.in_flight -= 1;
}

impl Drop for Submission {
    fn drop(&mut self) {
        if let SubmissionState::Conformance {
            device: Some(device),
            ..
        } = &self.0
        {
            release_in_flight(device);
        }
    }
}

fn conformance_device() -> GpuDeviceInfo {
    GpuDeviceInfo {
        id: DEVICE_ID.into(),
        name: DEVICE_NAME.into(),
        backend: "deterministic-in-process".into(),
        command_codecs: vec![COMMAND_CODEC.into()],
        max_command_bytes: MAX_COMMAND_BYTES,
    }
}

pub fn devices() -> Result<Vec<GpuDeviceInfo>, GpuError> {
    list_devices(GraphicsProfileProvider::Conformance)
}

fn list_devices(provider: GraphicsProfileProvider) -> Result<Vec<GpuDeviceInfo>, GpuError> {
    match provider {
        GraphicsProfileProvider::Conformance => Ok(vec![conformance_device()]),
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        GraphicsProfileProvider::System => Ok(metal::devices()),
        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        GraphicsProfileProvider::System => {
            Err(availability_error(AvailabilityFailure::Unsupported))
        }
    }
}

pub fn open(info: &GpuDeviceInfo, limits: DeviceLimits) -> Result<GpuDevice, GpuError> {
    open_device(GraphicsProfileProvider::Conformance, info, limits)
}

fn invalid_descriptor() -> GpuError {
    GpuError::new(
        GpuErrorKind::InvalidDescriptor,
        "profile.gpu.invalid_descriptor",
        "指定された提供元の現在の列挙結果に一致するデバイスがありません。",
    )
}

fn open_device(
    provider: GraphicsProfileProvider,
    info: &GpuDeviceInfo,
    limits: DeviceLimits,
) -> Result<GpuDevice, GpuError> {
    if provider == GraphicsProfileProvider::Conformance && *info != conformance_device() {
        return Err(invalid_descriptor());
    }
    if limits.max_command_bytes == 0
        || limits.max_command_bytes > MAX_COMMAND_BYTES
        || limits.max_in_flight_submissions == 0
        || limits.max_in_flight_submissions > MAX_IN_FLIGHT
    {
        return Err(GpuError::new(
            GpuErrorKind::InvalidLimits,
            "profile.gpu.invalid_limits",
            "device limits exceed the provider bounds",
        ));
    }
    let backend = match provider {
        GraphicsProfileProvider::Conformance => DeviceBackend::Conformance,
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        GraphicsProfileProvider::System => DeviceBackend::Metal(metal::open(info)?),
        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        GraphicsProfileProvider::System => {
            return Err(availability_error(AvailabilityFailure::Unsupported))
        }
    };
    Ok(GpuDevice(Arc::new(Mutex::new(DeviceState {
        backend,
        closed: false,
        max_command_bytes: limits.max_command_bytes,
        max_in_flight: limits.max_in_flight_submissions,
        in_flight: 0,
    }))))
}

pub fn submit(device: &mut GpuDevice, commands: &CommandBuffer) -> Result<Submission, GpuError> {
    let mut state = device
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if state.closed {
        return Err(GpuError::new(
            GpuErrorKind::Closed,
            "profile.gpu.closed",
            "device is closed",
        ));
    }
    if commands.codec != COMMAND_CODEC
        || commands.bytes.len() > state.max_command_bytes
        || commands.bytes.iter().any(|&byte| byte != 0)
    {
        return Err(GpuError::new(
            GpuErrorKind::InvalidCommands,
            "profile.gpu.invalid_commands",
            "command buffer codec, size, or payload is invalid",
        ));
    }
    if state.in_flight >= state.max_in_flight {
        return Err(GpuError::new(
            GpuErrorKind::Busy,
            "profile.gpu.busy",
            "in-flight submission limit reached",
        ));
    }
    let submission = match &state.backend {
        DeviceBackend::Conformance => {
            state.in_flight += 1;
            SubmissionState::Conformance {
                device: Some(Arc::clone(&device.0)),
                outcome: Ok(()),
            }
        }
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        DeviceBackend::Metal(backend) => {
            let pending = backend.prepare()?;
            state.in_flight += 1;
            drop(state);
            SubmissionState::Metal(pending.commit(Arc::clone(&device.0)))
        }
    };
    Ok(Submission(submission))
}

pub fn wait(submission: &mut Submission, expired: bool) -> Result<(), GpuError> {
    match &mut submission.0 {
        SubmissionState::Conformance { device, outcome } => {
            if device.is_some() && expired {
                return Err(timeout());
            }
            if let Some(device) = device.take() {
                release_in_flight(&device);
            }
            outcome.clone()
        }
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        SubmissionState::Metal(completion) => {
            if expired {
                return completion.ready().unwrap_or_else(|| Err(timeout()));
            }
            completion.wait(std::ptr::null_mut())
        }
    }
}

fn timeout() -> GpuError {
    GpuError::new(
        GpuErrorKind::Timeout,
        "profile.gpu.timeout",
        "deadline expired before completion",
    )
}

pub fn close(device: GpuDevice) -> Result<(), GpuError> {
    mark_device_closed(&device);
    Ok(())
}

fn mark_device_closed(device: &GpuDevice) -> usize {
    let mut state = device
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    state.closed = true;
    state.in_flight
}

#[derive(Debug)]
enum GpuAbiValue {
    Device(GpuDevice),
    Submission(Submission),
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    Buffer(compute::GpuBuffer),
}

static ABI_OWNERS: Lazy<Mutex<BTreeMap<usize, usize>>> = Lazy::new(|| Mutex::new(BTreeMap::new()));

extern "C" fn release_abi_value(payload: *mut c_void) {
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
        drop(unsafe { Box::from_raw(payload.cast::<GpuAbiValue>()) });
        LIVE_VALUES.fetch_sub(1, Ordering::Relaxed);
    }
}

fn abi_value(value: GpuAbiValue) -> *mut c_void {
    let payload = Box::into_raw(Box::new(value)).cast::<c_void>();
    let owner = unsafe { crate::reml_foreign_owner_new(payload, release_abi_value as *mut c_void) };
    if owner.is_null() {
        drop(unsafe { Box::from_raw(payload.cast::<GpuAbiValue>()) });
        return std::ptr::null_mut();
    }
    ABI_OWNERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(owner as usize, payload as usize);
    LIVE_VALUES.fetch_add(1, Ordering::Relaxed);
    owner
}

unsafe fn take_value(pointer: *mut c_void) -> Option<GpuAbiValue> {
    let payload = ABI_OWNERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&(pointer as usize))?;
    unsafe { crate::dec_ref(pointer) };
    LIVE_VALUES.fetch_sub(1, Ordering::Relaxed);
    Some(*unsafe { Box::from_raw(payload as *mut GpuAbiValue) })
}

unsafe fn with_value_mut<R>(
    pointer: *mut c_void,
    operation: impl FnOnce(&mut GpuAbiValue) -> R,
) -> Option<R> {
    let owners = ABI_OWNERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let payload = *owners.get(&(pointer as usize))?;
    Some(operation(unsafe { &mut *(payload as *mut GpuAbiValue) }))
}

unsafe fn string(value: *mut c_void) -> Option<String> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_STRING {
        return None;
    }
    Some(unsafe { crate::runtime_string_from_abi(crate::reml_unbox_string(value)) })
}

unsafe fn int(value: *mut c_void) -> Option<usize> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_INT {
        return None;
    }
    usize::try_from(unsafe { crate::reml_unbox_i64(value) }).ok()
}

unsafe fn device_info(value: *mut c_void) -> Option<GpuDeviceInfo> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_RECORD {
        return None;
    }
    let codecs = unsafe { crate::reml_field_access(value, c"command_codecs".as_ptr()) };
    if codecs.is_null() || unsafe { crate::reml_get_type_tag(codecs) } != crate::REML_TAG_LIST {
        return None;
    }
    let command_codecs = unsafe { crate::runtime_collect_ptr_list(codecs) }
        .into_iter()
        .map(|codec| unsafe { string(codec) })
        .collect::<Option<Vec<_>>>()?;
    Some(GpuDeviceInfo {
        id: unsafe { string(crate::reml_field_access(value, c"id".as_ptr())) }?,
        name: unsafe { string(crate::reml_field_access(value, c"name".as_ptr())) }?,
        backend: unsafe { string(crate::reml_field_access(value, c"backend".as_ptr())) }?,
        command_codecs,
        max_command_bytes: unsafe {
            int(crate::reml_field_access(
                value,
                c"max_command_bytes".as_ptr(),
            ))
        }?,
    })
}

unsafe fn limits(value: *mut c_void) -> Option<DeviceLimits> {
    Some(DeviceLimits {
        max_command_bytes: unsafe {
            int(crate::reml_field_access(
                value,
                c"max_command_bytes".as_ptr(),
            ))
        }?,
        max_in_flight_submissions: unsafe {
            int(crate::reml_field_access(
                value,
                c"max_in_flight_submissions".as_ptr(),
            ))
        }?,
    })
}

unsafe fn command_buffer(value: *mut c_void) -> Option<CommandBuffer> {
    Some(CommandBuffer {
        codec: unsafe { string(crate::reml_field_access(value, c"codec".as_ptr())) }?,
        bytes: unsafe {
            crate::net_bytes_from_value(crate::reml_field_access(value, c"bytes".as_ptr())).ok()
        }?,
    })
}

unsafe fn error_value(error: GpuError) -> *mut c_void {
    unsafe {
        crate::profile_graphics::error_record(
            error.kind as i32,
            error.code,
            error.message,
            error.context,
        )
    }
}

unsafe fn result<T>(value: Result<T, GpuError>, ok: impl FnOnce(T) -> *mut c_void) -> *mut c_void {
    match value {
        Ok(value) => unsafe { crate::reml_result_ok_payload(ok(value)) },
        Err(error) => unsafe { crate::reml_result_err_payload(error_value(error)) },
    }
}

fn boundary_error() -> *mut c_void {
    unsafe { crate::reml_result_err_payload(error_value(invalid_boundary_value())) }
}

fn invalid_boundary_value() -> GpuError {
    GpuError::new(
        GpuErrorKind::ProviderFailure,
        "profile.gpu.provider_failure",
        "invalid profile.gpu ABI value",
    )
}

fn availability_error(failure: AvailabilityFailure) -> GpuError {
    let (kind, code) = match failure {
        AvailabilityFailure::ProviderMissing => (
            GpuErrorKind::ProviderMissing,
            "profile.gpu.provider_missing",
        ),
        AvailabilityFailure::Unsupported => (GpuErrorKind::Unsupported, "profile.gpu.unsupported"),
        AvailabilityFailure::Unavailable => (GpuErrorKind::Unavailable, "profile.gpu.unavailable"),
        AvailabilityFailure::Denied => (GpuErrorKind::Denied, "profile.gpu.denied"),
    };
    let mut error = GpuError::new(kind, code, failure.message());
    if kind == GpuErrorKind::Denied {
        error.context.insert("capability".into(), "gpu".into());
    }
    error
}

fn guarded(
    launch: u64,
    operation: impl FnOnce(GraphicsProfileProvider) -> *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        let failure = match selected_provider(launch, reml_contracts::stdlib::v3::PROFILE_GPU_ID, "gpu")
        {
            Ok(GPU_CONFORMANCE_MASK) => return operation(GraphicsProfileProvider::Conformance),
            Ok(GPU_SYSTEM_MASK) => return operation(GraphicsProfileProvider::System),
            Ok(_) => AvailabilityFailure::Unavailable,
            Err(failure) => failure,
        };
        unsafe { result::<()>(Err(availability_error(failure)), |_| std::ptr::null_mut()) }
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_gpu_devices_v2"]
pub extern "C" fn devices_v2(launch: u64) -> *mut c_void {
    guarded(launch, |provider| devices_for_abi(provider, Some(launch)))
}

#[export_name = "reml_profile_gpu_open_v2"]
pub extern "C" fn open_v2(info: *mut c_void, requested: *mut c_void, launch: u64) -> *mut c_void {
    guarded(launch, |provider| {
        open_for_abi(provider, info, requested, Some(launch))
    })
}

unsafe extern "C" {
    fn reml_native_task_poll_cancellation_v1() -> bool;
}

extern "C" fn close_device_scope(owner: *mut c_void) {
    // 本体の借用と処理中のSubmissionとは別に、スコープが所有する参照を解放する。
    let device = unsafe {
        with_value_mut(owner, |value| match value {
            GpuAbiValue::Device(device) => Some(GpuDevice(Arc::clone(&device.0))),
            _ => None,
        })
    };
    if let Some(Some(device)) = device {
        mark_device_closed(&device);
    }
    unsafe { crate::dec_ref(owner) };
}

#[export_name = "reml_profile_gpu_with_device_v1"]
pub extern "C" fn with_device_v1(
    info: *mut c_void,
    requested: *mut c_void,
    body: *mut c_void,
    launch: u64,
) -> *mut c_void {
    guarded(launch, |provider| unsafe {
        if reml_native_task_poll_cancellation_v1() {
            return std::ptr::null_mut();
        }
        if body.is_null() || crate::reml_get_type_tag(body) != crate::REML_TAG_CLOSURE {
            return boundary_error();
        }
        let device = match open_abi_device(provider, info, requested, Some(launch)) {
            Ok(device) => device,
            Err(error) => return crate::reml_result_err_payload(error_value(error)),
        };
        run_device_scope(device, body)
    })
}

fn run_device_scope(device: GpuDevice, body: *mut c_void) -> *mut c_void {
    let owner = abi_value(GpuAbiValue::Device(device));
    if owner.is_null() {
        return boundary_error();
    }
    unsafe {
        // 処理系が効果の継続を破棄した場合も、スコープの終了処理を実行する。
        let mut cleanup = std::mem::MaybeUninit::uninit();
        crate::reml_effect_defer_push(cleanup.as_mut_ptr(), close_device_scope, owner);
        let before = crate::reml_panic_generation();
        let outcome = crate::reml_call_propagating(body, 1, [owner].as_mut_ptr());
        crate::reml_effect_defer_pop(cleanup.as_mut_ptr());
        close_device_scope(owner);
        if crate::reml_panic_generation() != before || reml_native_task_poll_cancellation_v1() {
            crate::dec_ref(outcome);
            return std::ptr::null_mut();
        }
        if !crate::reml_is_ctor_tag(outcome, crate::RESULT_TAG_OK)
            && !crate::reml_is_ctor_tag(outcome, crate::RESULT_TAG_ERR)
        {
            crate::dec_ref(outcome);
            return boundary_error();
        }
        outcome
    }
}

#[export_name = "reml_profile_gpu_devices_v1"]
pub extern "C" fn devices_v1() -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        devices_for_abi(GraphicsProfileProvider::Conformance, None)
    }))
    .unwrap_or_else(|_| boundary_error())
}

static DESCRIPTORS: Lazy<Mutex<BTreeMap<usize, (u64, GpuDeviceInfo)>>> =
    Lazy::new(|| Mutex::new(BTreeMap::new()));

extern "C" fn release_descriptor(record: *mut c_void) -> i32 {
    DESCRIPTORS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&(record as usize));
    0
}

fn devices_for_abi(provider: GraphicsProfileProvider, launch: Option<u64>) -> *mut c_void {
    let items = match list_devices(provider) {
        Ok(items) => items,
        Err(error) => return unsafe { crate::reml_result_err_payload(error_value(error)) },
    };
    let mut records = Vec::with_capacity(items.len());
    for item in items {
        let record = unsafe {
            let codecs = crate::runtime_owned_list(
                item.command_codecs
                    .iter()
                    .map(|codec| crate::runtime_box_string(codec))
                    .collect(),
            );
            crate::profile_graphics::named_record(
                vec![
                    crate::runtime_box_string(&item.id),
                    crate::runtime_box_string(&item.name),
                    crate::runtime_box_string(&item.backend),
                    codecs,
                    crate::reml_box_i64(item.max_command_bytes as i64),
                ],
                b"id\x1fname\x1fbackend\x1fcommand_codecs\x1fmax_command_bytes",
            )
        };
        records.push(record);
        if let Some(launch) = launch {
            // レコードの最終解放まで、値の一致だけでは代用できない生成元を保持する。
            if !unsafe { crate::reml_object_register_finalizer(record, record, release_descriptor) }
            {
                for record in records {
                    unsafe { crate::dec_ref(record) };
                }
                return boundary_error();
            }
            DESCRIPTORS
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert(record as usize, (launch, item));
        }
    }
    unsafe { crate::reml_result_ok_payload(crate::runtime_owned_list(records)) }
}

#[export_name = "reml_profile_gpu_open_v1"]
pub extern "C" fn open_v1(info: *mut c_void, requested: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        open_for_abi(GraphicsProfileProvider::Conformance, info, requested, None)
    }))
    .unwrap_or_else(|_| boundary_error())
}

fn open_for_abi(
    provider: GraphicsProfileProvider,
    descriptor: *mut c_void,
    requested: *mut c_void,
    launch: Option<u64>,
) -> *mut c_void {
    unsafe {
        result(
            open_abi_device(provider, descriptor, requested, launch),
            |device| abi_value(GpuAbiValue::Device(device)),
        )
    }
}

fn open_abi_device(
    provider: GraphicsProfileProvider,
    descriptor: *mut c_void,
    requested: *mut c_void,
    launch: Option<u64>,
) -> Result<GpuDevice, GpuError> {
    unsafe {
        let expected = if let Some(launch) = launch {
            let descriptors = DESCRIPTORS
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let Some((_, info)) = descriptors
                .get(&(descriptor as usize))
                .filter(|(owner, _)| *owner == launch)
            else {
                return Err(invalid_descriptor());
            };
            Some(info.clone())
        } else {
            None
        };
        let Some(info) = device_info(descriptor)
            .filter(|info| expected.as_ref().is_none_or(|expected| expected == info))
        else {
            return Err(invalid_descriptor());
        };
        let requested = limits(requested).ok_or_else(invalid_boundary_value)?;
        open_device(provider, &info, requested)
    }
}

#[export_name = "reml_profile_gpu_submit_v1"]
pub extern "C" fn submit_v1(device: *mut c_void, commands: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(commands) = command_buffer(commands) else {
            return boundary_error();
        };
        let outcome = with_value_mut(device, |value| match value {
            GpuAbiValue::Device(device) => submit(device, &commands),
            _ => Err(GpuError::new(
                GpuErrorKind::Closed,
                "profile.gpu.closed",
                "device handle is invalid",
            )),
        })
        .unwrap_or_else(|| {
            Err(GpuError::new(
                GpuErrorKind::Closed,
                "profile.gpu.closed",
                "device handle is invalid",
            ))
        });
        result(outcome, |submission| {
            abi_value(GpuAbiValue::Submission(submission))
        })
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_gpu_wait_v1"]
pub extern "C" fn wait_v1(submission: *mut c_void, deadline: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(GpuAbiValue::Submission(mut submission)) = take_value(submission) else {
            return boundary_error();
        };
        result(wait_until(&mut submission, deadline), |()| {
            std::ptr::null_mut()
        })
    }))
    .unwrap_or_else(|_| boundary_error())
}

fn wait_until(submission: &mut Submission, deadline: *mut c_void) -> Result<(), GpuError> {
    start_wait(submission, deadline).finish(deadline)
}

fn invalid_deadline() -> GpuError {
    GpuError::new(
        GpuErrorKind::ProviderFailure,
        "profile.gpu.invalid_deadline",
        "現在の時計ではこの期限を利用できません。",
    )
}

enum SubmissionWait {
    Ready(Result<(), GpuError>),
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    Metal(Arc<metal::Completion>),
}

impl SubmissionWait {
    fn finish(self, _deadline: *mut c_void) -> Result<(), GpuError> {
        match self {
            Self::Ready(result) => result,
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            Self::Metal(completion) => completion.wait(_deadline),
        }
    }
}

fn start_wait(submission: &mut Submission, deadline: *mut c_void) -> SubmissionWait {
    let expired = match crate::p50_deadline_gate(deadline) {
        crate::P50DeadlineGate::Open => false,
        crate::P50DeadlineGate::Expired => true,
        crate::P50DeadlineGate::Invalid => return SubmissionWait::Ready(Err(invalid_deadline())),
    };
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    if let SubmissionState::Metal(completion) = &submission.0 {
        // ABI所有表のロックを解放してから期限まで待機する。
        return SubmissionWait::Metal(Arc::clone(completion));
    }
    SubmissionWait::Ready(wait(submission, expired))
}

#[export_name = "reml_profile_gpu_wait_v2"]
pub extern "C" fn wait_v2(submission: *mut c_void, deadline: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let closed = || {
            GpuError::new(
                GpuErrorKind::Closed,
                "profile.gpu.closed",
                "送信済み処理のハンドルが無効です。",
            )
        };
        let pending = with_value_mut(submission, |value| match value {
            GpuAbiValue::Submission(submission) => Ok(start_wait(submission, deadline)),
            _ => Err(closed()),
        })
        .unwrap_or_else(|| Err(closed()));
        let outcome = pending.and_then(|pending| pending.finish(deadline));
        result(outcome, |()| std::ptr::null_mut())
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_gpu_close_v1"]
pub extern "C" fn close_v1(device: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(GpuAbiValue::Device(device)) = take_value(device) else {
            return boundary_error();
        };
        if mark_device_closed(&device) == 0 {
            result(Ok(()), |()| std::ptr::null_mut())
        } else {
            result::<()>(Err(GpuError::new(
                GpuErrorKind::Busy,
                "profile.gpu.busy",
                "device closed with in-flight submissions; runtime retained cleanup responsibility",
            )), |_| std::ptr::null_mut())
        }
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_gpu_close_v2"]
pub extern "C" fn close_v2(device: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(GpuAbiValue::Device(device)) = take_value(device) else {
            return boundary_error();
        };
        result(close(device), |()| std::ptr::null_mut())
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_gpu_value_release_v1"]
pub extern "C" fn value_release_v1(value: *mut c_void) -> bool {
    if !ABI_OWNERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .contains_key(&(value as usize))
    {
        return false;
    }
    unsafe { crate::dec_ref(value) };
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_device_closes_on_ok_and_err_and_preserves_body_result() {
        unsafe extern "C" {
            fn reml_closure_new(env: *mut c_void, entry: *const c_void) -> *mut c_void;
        }
        extern "C" fn body(
            outcome: *mut c_void,
            _argc: i64,
            argv: *mut *mut c_void,
        ) -> *mut c_void {
            unsafe {
                let owner = *argv;
                let active = with_value_mut(
                    owner,
                    |value| matches!(value, GpuAbiValue::Device(device) if !device.0.lock().unwrap().closed),
                );
                if active == Some(true) {
                    crate::inc_ref(outcome);
                    outcome
                } else {
                    std::ptr::null_mut()
                }
            }
        }
        let info = devices().unwrap().remove(0);
        let limits = DeviceLimits {
            max_command_bytes: 16,
            max_in_flight_submissions: 1,
        };
        unsafe {
            for outcome in [
                crate::reml_result_ok_payload(crate::reml_box_i64(7)),
                crate::reml_result_err_payload(error_value(invalid_descriptor())),
            ] {
                let device = open(&info, limits).unwrap();
                let state = Arc::clone(&device.0);
                let callback = reml_closure_new(outcome, body as *const c_void);
                let actual = run_device_scope(device, callback);
                assert_eq!(actual, outcome);
                assert!(state.lock().unwrap().closed);
                assert_eq!(Arc::strong_count(&state), 1);
                crate::dec_ref(actual);
                crate::dec_ref(callback);
                crate::dec_ref(outcome);
            }
        }
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn descriptor_from_another_launch_or_from_legacy_abi_is_rejected() {
        let capture = || {
            crate::launch_capability_abi::with_native_launch_capabilities(
                "gpu@experimental".to_owned(),
                || {
                    crate::launch_capability_abi::reml_capture_graphics_launch_v1(
                        GPU_CONFORMANCE_MASK,
                    )
                },
            )
        };
        let owner_launch = capture();
        let other_launch = capture();
        let local = devices_v2(owner_launch);
        let legacy = devices_v1();
        unsafe {
            let requested = crate::profile_graphics::named_record(
                vec![crate::reml_box_i64(16), crate::reml_box_i64(1)],
                b"max_command_bytes\x1fmax_in_flight_submissions",
            );
            for (list, launch) in [(local, other_launch), (legacy, owner_launch)] {
                let descriptor = crate::runtime_collect_ptr_list(crate::reml_adt_payload(list))[0];
                let error = open_v2(descriptor, requested, launch);
                assert!(crate::reml_is_ctor_tag(error, 1));
                let kind =
                    crate::reml_field_access(crate::reml_adt_payload(error), c"kind".as_ptr());
                assert!(crate::reml_is_ctor_tag(
                    kind,
                    GpuErrorKind::InvalidDescriptor as i32
                ));
                crate::dec_ref(error);
            }
            let descriptor = crate::runtime_collect_ptr_list(crate::reml_adt_payload(local))[0];
            let descriptor_address = descriptor as usize;
            assert!(DESCRIPTORS
                .lock()
                .unwrap()
                .contains_key(&descriptor_address));
            crate::dec_ref(local);
            assert!(!DESCRIPTORS
                .lock()
                .unwrap()
                .contains_key(&descriptor_address));
            crate::dec_ref(legacy);
            crate::dec_ref(requested);
        }
        crate::launch_capability_abi::reml_release_launch_capabilities_v1(owner_launch);
        crate::launch_capability_abi::reml_release_launch_capabilities_v1(other_launch);
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    #[ignore = "MetalデバイスのあるmacOS arm64実機で実行する"]
    fn metal_completion_releases_device_after_the_last_submission_owner_is_dropped() {
        let provider = GraphicsProfileProvider::System;
        let info = list_devices(provider).unwrap().remove(0);
        let mut device = open_device(
            provider,
            &info,
            DeviceLimits {
                max_command_bytes: 16,
                max_in_flight_submissions: 1,
            },
        )
        .unwrap();
        let lease = Arc::downgrade(&device.0);
        let submission = submit(
            &mut device,
            &CommandBuffer {
                codec: COMMAND_CODEC.into(),
                bytes: Vec::new(),
            },
        )
        .unwrap();
        close(device).unwrap();
        drop(submission);
        let limit = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while lease.strong_count() != 0 && std::time::Instant::now() < limit {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(lease.strong_count(), 0);
    }

    #[test]
    fn gpu_timeout_preserves_submission_and_in_flight_slot_for_retry() {
        let info = devices().unwrap().remove(0);
        let mut device = open(
            &info,
            DeviceLimits {
                max_command_bytes: 16,
                max_in_flight_submissions: 1,
            },
        )
        .unwrap();
        let mut submission = submit(
            &mut device,
            &CommandBuffer {
                codec: COMMAND_CODEC.into(),
                bytes: vec![],
            },
        )
        .unwrap();
        assert_eq!(
            submit(
                &mut device,
                &CommandBuffer {
                    codec: COMMAND_CODEC.into(),
                    bytes: vec![]
                }
            )
            .unwrap_err()
            .kind,
            GpuErrorKind::Busy
        );
        assert_eq!(
            wait(&mut submission, true).unwrap_err().kind,
            GpuErrorKind::Timeout
        );
        let commands = CommandBuffer {
            codec: COMMAND_CODEC.into(),
            bytes: vec![],
        };
        assert_eq!(
            submit(&mut device, &commands).unwrap_err().kind,
            GpuErrorKind::Busy
        );
        wait(&mut submission, false).unwrap();
        let mut next = submit(
            &mut device,
            &CommandBuffer {
                codec: COMMAND_CODEC.into(),
                bytes: vec![],
            },
        )
        .unwrap();
        wait(&mut submission, true).unwrap();
        assert_eq!(
            submit(&mut device, &commands).unwrap_err().kind,
            GpuErrorKind::Busy
        );
        wait(&mut next, false).unwrap();
        close(device).unwrap();
    }

    #[test]
    fn closing_busy_gpu_device_consumes_it_and_submission_cleans_up() {
        let info = devices().unwrap().remove(0);
        let mut device = open(
            &info,
            DeviceLimits {
                max_command_bytes: 16,
                max_in_flight_submissions: 1,
            },
        )
        .unwrap();
        let mut submission = submit(
            &mut device,
            &CommandBuffer {
                codec: COMMAND_CODEC.into(),
                bytes: vec![],
            },
        )
        .unwrap();
        let weak_device = Arc::downgrade(&device.0);
        close(device).unwrap();
        assert!(weak_device.upgrade().unwrap().lock().unwrap().closed);
        assert_eq!(
            wait(&mut submission, true).unwrap_err().kind,
            GpuErrorKind::Timeout
        );
        wait(&mut submission, false).unwrap();
        assert!(weak_device.upgrade().is_none());
        drop(submission);
    }

    #[test]
    fn provider_failure_releases_lease_and_survives_a_repeated_wait() {
        let info = devices().unwrap().remove(0);
        let mut device = open(
            &info,
            DeviceLimits {
                max_command_bytes: 16,
                max_in_flight_submissions: 1,
            },
        )
        .unwrap();
        let mut submission = submit(
            &mut device,
            &CommandBuffer {
                codec: COMMAND_CODEC.into(),
                bytes: vec![],
            },
        )
        .unwrap();
        match &mut submission.0 {
            SubmissionState::Conformance { outcome, .. } => {
                *outcome = Err(GpuError::new(
                    GpuErrorKind::ProviderFailure,
                    "profile.gpu.provider_failure",
                    "provider did not complete the command",
                ));
            }
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            SubmissionState::Metal(_) => panic!("仮想提供元の送信が必要です"),
        }
        let weak_device = Arc::downgrade(&device.0);
        let device = abi_value(GpuAbiValue::Device(device));
        let closed = close_v2(device);
        unsafe {
            assert!(crate::reml_is_ctor_tag(closed, 0));
            crate::dec_ref(closed);
        }
        assert!(!value_release_v1(device));
        let submission = abi_value(GpuAbiValue::Submission(submission));
        let expired = crate::p50_deadline_owner(std::time::Duration::ZERO);
        for (deadline, expected) in [
            (expired, GpuErrorKind::Timeout),
            (std::ptr::null_mut(), GpuErrorKind::ProviderFailure),
            (expired, GpuErrorKind::ProviderFailure),
        ] {
            let result = wait_v2(submission, deadline);
            unsafe {
                assert!(crate::reml_is_ctor_tag(result, 1));
                let error = crate::reml_adt_payload(result);
                let kind = crate::reml_field_access(error, c"kind".as_ptr());
                assert!(crate::reml_is_ctor_tag(kind, expected as i32));
                crate::dec_ref(result);
            }
        }
        unsafe { crate::dec_ref(expired) };
        assert!(weak_device.upgrade().is_none());
        assert!(value_release_v1(submission));
    }

    #[test]
    fn opaque_gpu_abi_owner_is_released_once() {
        let baseline = LIVE_VALUES.load(Ordering::Relaxed);
        let info = devices().unwrap().remove(0);
        let device = open(
            &info,
            DeviceLimits {
                max_command_bytes: 16,
                max_in_flight_submissions: 1,
            },
        )
        .unwrap();
        let owner = abi_value(GpuAbiValue::Device(device));
        assert_eq!(LIVE_VALUES.load(Ordering::Relaxed), baseline + 1);
        assert!(value_release_v1(owner));
        assert!(!value_release_v1(owner));
        assert_eq!(LIVE_VALUES.load(Ordering::Relaxed), baseline);
    }
}
