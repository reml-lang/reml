//! Deterministic in-process provider for `reml-profile-host`.
//!
//! Grants only the capabilities listed in an explicit manifest, with no ambient OS privileges.
//! The fixture exercises finite limits, provider identity, and the lifecycle
//! of grants and host resources.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::abi::{
    into_abi_handle, release_abi_handle, take_abi_handle, with_abi_handle_mut, with_abi_handle_ref,
    AbiHandleKind,
};
use crate::availability::{
    denied, unavailable, unsupported, AvailabilityError, DenialReason, UnavailableReason,
};
use crate::parse::ffi::reml_string_t;
use crate::profile_capability::{availability_status, capability_detail_value};
use crate::runtime::std_concurrency_runtime::ResourceLimitSet;

mod source_abi;
pub use source_abi::*;

pub use crate::profile_capability::CapabilityStatus;

static NEXT_HOST_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_GRANT_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_EVENT_LOOP_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResourceLimit {
    pub maximum_units: u64,
}

impl ResourceLimit {
    pub fn bounded(maximum_units: u64) -> Result<Self, HostError> {
        if maximum_units == 0 {
            return Err(HostError::new(HostErrorKind::QuotaExceeded));
        }
        Ok(Self { maximum_units })
    }
}

#[derive(Clone, Debug, PartialEq)]
enum ManifestLimit {
    Legacy(ResourceLimit),
    Source(ResourceLimitSet),
    Invalid,
}

impl ManifestLimit {
    fn validate(&self) -> Result<(), HostError> {
        let bounded = match self {
            Self::Legacy(limit) => limit.maximum_units > 0,
            Self::Source(limits) => {
                (limits.cpu.is_some() || limits.memory.is_some())
                    && limits.cpu.as_ref().is_none_or(|cpu| cpu.has_finite_bound())
                    && limits
                        .memory
                        .as_ref()
                        .is_none_or(|memory| memory.has_finite_bound())
            }
            Self::Invalid => return Err(HostError::new(HostErrorKind::HostFailure)),
        };
        if bounded {
            Ok(())
        } else {
            Err(HostError::new(HostErrorKind::QuotaExceeded))
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CapabilityManifest {
    requirements: BTreeMap<String, ManifestLimit>,
}

impl CapabilityManifest {
    pub fn require(&self, id: impl Into<String>, limit: ResourceLimit) -> Self {
        self.with_limit(id.into(), ManifestLimit::Legacy(limit))
    }

    fn with_limit(&self, id: String, limit: ManifestLimit) -> Self {
        let mut next = self.clone();
        next.requirements.insert(id, limit);
        next
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum HostErrorKind {
    Denied = 0,
    Unsupported = 1,
    Unavailable = 2,
    QuotaExceeded = 3,
    Timeout = 4,
    HostFailure = 5,
    CleanupFailed = 6,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostError {
    pub kind: HostErrorKind,
    pub message: &'static str,
}

impl HostError {
    fn new(kind: HostErrorKind) -> Self {
        let message = match kind {
            HostErrorKind::Denied => "profile.host.denied",
            HostErrorKind::Unsupported => "profile.host.unsupported",
            HostErrorKind::Unavailable => "profile.host.unavailable",
            HostErrorKind::QuotaExceeded => "profile.host.quota_exceeded",
            HostErrorKind::Timeout => "profile.host.timeout",
            HostErrorKind::HostFailure => "profile.host.failure",
            HostErrorKind::CleanupFailed => "profile.host.cleanup_failed",
        };
        Self { kind, message }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct CapabilityGrant {
    host_id: u64,
    grant_id: u64,
    capability: String,
}

#[derive(Debug, PartialEq)]
pub struct Host {
    id: u64,
    requirements: BTreeMap<String, ManifestLimit>,
    grants: BTreeMap<u64, String>,
}

impl Host {
    pub fn query(&self, id: &str) -> CapabilityStatus {
        availability_status(&self.check(id))
    }

    fn check(&self, id: &str) -> Result<(), AvailabilityError> {
        let mut error = if id.is_empty() {
            unavailable(id, UnavailableReason::Indeterminate)
        } else if id.starts_with("denied.") {
            denied(id, DenialReason::PolicyDenied)
        } else if !supported_capabilities().contains(id) {
            unsupported(id, "reml-profile-host")
        } else if self.grants.values().any(|capability| capability == id) {
            return Ok(());
        } else if self.requirements.contains_key(id) {
            denied(id, DenialReason::MissingGrant)
        } else {
            denied(id, DenialReason::PolicyDenied)
        };
        error.profile = Some("reml-profile-host".into());
        Err(error)
    }

    pub fn request(&mut self, id: &str) -> Result<CapabilityGrant, HostError> {
        if id.starts_with("denied.") {
            return Err(HostError::new(HostErrorKind::Denied));
        }
        if !supported_capabilities().contains(id) {
            return Err(HostError::new(HostErrorKind::Unsupported));
        }
        let limit = self
            .requirements
            .get(id)
            .ok_or_else(|| HostError::new(HostErrorKind::Denied))?;
        limit.validate()?;
        let grant_id = NEXT_GRANT_ID.fetch_add(1, Ordering::Relaxed);
        self.grants.insert(grant_id, id.to_string());
        Ok(CapabilityGrant {
            host_id: self.id,
            grant_id,
            capability: id.to_string(),
        })
    }

    pub fn revoke(&mut self, grant: CapabilityGrant) -> Result<(), HostError> {
        if grant.host_id != self.id || self.grants.get(&grant.grant_id) != Some(&grant.capability) {
            return Err(HostError::new(HostErrorKind::HostFailure));
        }
        self.grants.remove(&grant.grant_id);
        Ok(())
    }

    pub fn shutdown(self) -> Result<(), HostError> {
        if self.grants.is_empty() {
            Ok(())
        } else {
            Err(HostError::new(HostErrorKind::CleanupFailed))
        }
    }
}

pub fn instantiate(manifest: CapabilityManifest) -> Result<Host, HostError> {
    for (id, limit) in &manifest.requirements {
        if id.starts_with("denied.") {
            return Err(HostError::new(HostErrorKind::Denied));
        }
        if !supported_capabilities().contains(id.as_str()) {
            return Err(HostError::new(HostErrorKind::Unsupported));
        }
        limit.validate()?;
    }
    Ok(Host {
        id: NEXT_HOST_ID.fetch_add(1, Ordering::Relaxed),
        requirements: manifest.requirements,
        grants: BTreeMap::new(),
    })
}

fn supported_capabilities() -> BTreeSet<&'static str> {
    ["clock", "network", "storage"].into_iter().collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventLoopOptions {
    pub maximum_queue: u64,
    pub maximum_steps: u64,
}

impl EventLoopOptions {
    pub fn bounded() -> Self {
        Self {
            maximum_queue: 256,
            maximum_steps: 4096,
        }
    }

    pub fn new(maximum_queue: u64, maximum_steps: u64) -> Result<Self, HostError> {
        if maximum_queue == 0 || maximum_steps == 0 {
            return Err(HostError::new(HostErrorKind::QuotaExceeded));
        }
        Ok(Self {
            maximum_queue,
            maximum_steps,
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct EventLoop {
    id: u64,
    pub maximum_queue: u64,
    pub remaining_steps: u64,
    queue: VecDeque<HostMessageOwner>,
    suspended_generation: Option<u64>,
    next_suspend_generation: u64,
}

pub fn event_loop(options: EventLoopOptions) -> EventLoop {
    EventLoop {
        id: NEXT_EVENT_LOOP_ID.fetch_add(1, Ordering::Relaxed),
        maximum_queue: options.maximum_queue,
        remaining_steps: options.maximum_steps,
        queue: VecDeque::new(),
        suspended_generation: None,
        next_suspend_generation: 1,
    }
}

#[derive(Debug, PartialEq, Eq)]
struct HostMessageOwner(usize);

impl Drop for HostMessageOwner {
    fn drop(&mut self) {
        unsafe { crate::dec_ref(self.0 as *mut c_void) };
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct SuspendToken {
    loop_id: u64,
    generation: u64,
}

impl EventLoop {
    fn consume_step(&mut self) -> Result<(), HostError> {
        if self.remaining_steps == 0 {
            return Err(HostError::new(HostErrorKind::QuotaExceeded));
        }
        self.remaining_steps -= 1;
        Ok(())
    }

    fn post(&mut self, message: &mut Option<HostMessageOwner>) -> Result<(), HostError> {
        self.consume_step()?;
        if self.queue.len() >= usize::try_from(self.maximum_queue).unwrap_or(usize::MAX) {
            return Err(HostError::new(HostErrorKind::QuotaExceeded));
        }
        self.queue.push_back(
            message
                .take()
                .ok_or_else(|| HostError::new(HostErrorKind::HostFailure))?,
        );
        Ok(())
    }

    fn receive(&mut self, cancellation: *mut c_void) -> Result<HostMessageOwner, HostError> {
        self.consume_step()?;
        if self.suspended_generation.is_some() {
            return Err(HostError::new(HostErrorKind::Unavailable));
        }
        if !cancellation.is_null() {
            let Some(token) = crate::p50_cancellation_from_value(cancellation) else {
                return Err(HostError::new(HostErrorKind::HostFailure));
            };
            if token.is_cancelled() {
                return Err(HostError::new(HostErrorKind::Timeout));
            }
        }
        self.queue
            .pop_front()
            .ok_or_else(|| HostError::new(HostErrorKind::Unavailable))
    }

    fn suspend(&mut self) -> Result<SuspendToken, HostError> {
        self.consume_step()?;
        if self.suspended_generation.is_some() {
            return Err(HostError::new(HostErrorKind::HostFailure));
        }
        let generation = self.next_suspend_generation;
        self.next_suspend_generation = self.next_suspend_generation.saturating_add(1);
        self.suspended_generation = Some(generation);
        Ok(SuspendToken {
            loop_id: self.id,
            generation,
        })
    }

    fn resume(&mut self, token: SuspendToken) -> Result<(), HostError> {
        self.consume_step()?;
        if token.loop_id != self.id || self.suspended_generation != Some(token.generation) {
            return Err(HostError::new(HostErrorKind::HostFailure));
        }
        self.suspended_generation = None;
        Ok(())
    }
}

// Keep payloads in opaque handles until the ABI consumer's decoding API is defined.
// Some variants are deliberately readable only by Rust fixture tests.
#[allow(
    dead_code,
    reason = "opaque profile ABI payload is decoded by the provider consumer"
)]
#[derive(Debug)]
enum ProfileHostAbiValue {
    Manifest(CapabilityManifest),
    Host(Host),
    Grant(CapabilityGrant),
    Status(CapabilityStatus),
    ResourceLimit(ResourceLimit),
    EventLoopOptions(EventLoopOptions),
    EventLoop(EventLoop),
    Message(HostMessageOwner),
    SuspendToken(SuspendToken),
    Result(Result<Box<ProfileHostAbiValue>, HostError>),
    Unit,
}

fn abi_value(value: ProfileHostAbiValue) -> *mut c_void {
    into_abi_handle(AbiHandleKind::ProfileHostValue, value)
}

fn abi_result(result: Result<ProfileHostAbiValue, HostError>) -> *mut c_void {
    abi_value(ProfileHostAbiValue::Result(result.map(Box::new)))
}

unsafe fn with_value_ref<R>(
    pointer: *mut c_void,
    operation: impl FnOnce(&ProfileHostAbiValue) -> R,
) -> Option<R> {
    unsafe { with_abi_handle_ref(pointer, AbiHandleKind::ProfileHostValue, operation).ok() }
}

unsafe fn with_value_mut<R>(
    pointer: *mut c_void,
    operation: impl FnOnce(&mut ProfileHostAbiValue) -> R,
) -> Option<R> {
    unsafe { with_abi_handle_mut(pointer, AbiHandleKind::ProfileHostValue, operation).ok() }
}

unsafe fn take_value(pointer: *mut c_void) -> Option<ProfileHostAbiValue> {
    unsafe { take_abi_handle(pointer, AbiHandleKind::ProfileHostValue).ok() }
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

#[no_mangle]
pub extern "C" fn reml_profile_host_capability_manifest_v1() -> *mut c_void {
    abi_value(ProfileHostAbiValue::Manifest(CapabilityManifest::default()))
}

#[no_mangle]
pub extern "C" fn reml_profile_host_resource_limit_v1(maximum_units: u64) -> *mut c_void {
    match ResourceLimit::bounded(maximum_units) {
        Ok(value) => abi_value(ProfileHostAbiValue::ResourceLimit(value)),
        Err(error) => abi_result(Err(error)),
    }
}

#[no_mangle]
pub extern "C" fn reml_profile_host_event_loop_options_bounded_v1() -> *mut c_void {
    abi_value(ProfileHostAbiValue::EventLoopOptions(
        EventLoopOptions::bounded(),
    ))
}

#[no_mangle]
pub extern "C" fn reml_profile_host_capability_require_v1(
    manifest: *mut c_void,
    id: reml_string_t,
    limits: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(id) = decode_id(id) else {
            return abi_result(Err(HostError::new(HostErrorKind::HostFailure)));
        };
        let Some(manifest) = with_value_ref(manifest, |value| match value {
            ProfileHostAbiValue::Manifest(value) => Some(value.clone()),
            _ => None,
        })
        .flatten() else {
            return abi_result(Err(HostError::new(HostErrorKind::HostFailure)));
        };
        let Some(limit) = with_value_ref(limits, |value| match value {
            ProfileHostAbiValue::ResourceLimit(value) => Some(*value),
            _ => None,
        })
        .flatten() else {
            return abi_result(Err(HostError::new(HostErrorKind::HostFailure)));
        };
        abi_value(ProfileHostAbiValue::Manifest(manifest.require(id, limit)))
    }))
    .unwrap_or_else(|_| abi_result(Err(HostError::new(HostErrorKind::HostFailure))))
}

#[no_mangle]
pub extern "C" fn reml_profile_host_capability_instantiate_v1(
    manifest: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(ProfileHostAbiValue::Manifest(manifest)) = take_value(manifest) else {
            return abi_result(Err(HostError::new(HostErrorKind::HostFailure)));
        };
        abi_result(instantiate(manifest).map(ProfileHostAbiValue::Host))
    }))
    .unwrap_or_else(|_| abi_result(Err(HostError::new(HostErrorKind::HostFailure))))
}

#[no_mangle]
pub extern "C" fn reml_profile_host_capability_query_v1(
    host: *mut c_void,
    id: reml_string_t,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(id) = decode_id(id) else {
            return abi_value(ProfileHostAbiValue::Status(CapabilityStatus::Unavailable));
        };
        let status = with_value_ref(host, |value| match value {
            ProfileHostAbiValue::Host(value) => Some(value.query(&id)),
            _ => None,
        })
        .flatten()
        .unwrap_or(CapabilityStatus::Unavailable);
        abi_value(ProfileHostAbiValue::Status(status))
    }))
    .unwrap_or_else(|_| abi_value(ProfileHostAbiValue::Status(CapabilityStatus::Unavailable)))
}

fn query_availability(
    host: *mut c_void,
    id: reml_string_t,
) -> (String, String, Result<(), AvailabilityError>) {
    let id = unsafe { decode_id(id) }.unwrap_or_default();
    let (target, outcome) = unsafe {
        with_value_ref(host, |value| match value {
            ProfileHostAbiValue::Host(host) => Some((format!("host:{}", host.id), host.check(&id))),
            _ => None,
        })
    }
    .flatten()
    .unwrap_or_else(|| {
        let mut error = unavailable(&id, UnavailableReason::Indeterminate);
        error.profile = Some("reml-profile-host".into());
        ("host:unknown".into(), Err(error))
    });
    (id, target, outcome)
}

#[no_mangle]
pub extern "C" fn reml_profile_host_capability_query_v2(
    host: *mut c_void,
    id: reml_string_t,
) -> *mut c_void {
    let (_, _, outcome) = query_availability(host, id);
    availability_status(&outcome).into_source_value()
}

#[no_mangle]
pub extern "C" fn reml_profile_host_capability_query_detail_v1(
    host: *mut c_void,
    id: reml_string_t,
) -> *mut c_void {
    let (id, target, outcome) = query_availability(host, id);
    capability_detail_value(&id, &target, outcome)
}

#[no_mangle]
pub extern "C" fn reml_profile_host_capability_request_v1(
    host: *mut c_void,
    id: reml_string_t,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(id) = decode_id(id) else {
            return abi_result(Err(HostError::new(HostErrorKind::HostFailure)));
        };
        let result = with_value_mut(host, |value| match value {
            ProfileHostAbiValue::Host(value) => value.request(&id),
            _ => Err(HostError::new(HostErrorKind::HostFailure)),
        })
        .unwrap_or_else(|| Err(HostError::new(HostErrorKind::HostFailure)));
        abi_result(result.map(ProfileHostAbiValue::Grant))
    }))
    .unwrap_or_else(|_| abi_result(Err(HostError::new(HostErrorKind::HostFailure))))
}

#[no_mangle]
pub extern "C" fn reml_profile_host_capability_revoke_v1(
    host: *mut c_void,
    grant: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(ProfileHostAbiValue::Grant(grant)) = take_value(grant) else {
            return abi_result(Err(HostError::new(HostErrorKind::HostFailure)));
        };
        let result = with_value_mut(host, |value| match value {
            ProfileHostAbiValue::Host(value) => value.revoke(grant),
            _ => Err(HostError::new(HostErrorKind::HostFailure)),
        })
        .unwrap_or_else(|| Err(HostError::new(HostErrorKind::HostFailure)));
        abi_result(result.map(|()| ProfileHostAbiValue::Unit))
    }))
    .unwrap_or_else(|_| abi_result(Err(HostError::new(HostErrorKind::HostFailure))))
}

#[no_mangle]
pub extern "C" fn reml_profile_host_capability_shutdown_v1(host: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(ProfileHostAbiValue::Host(host)) = take_value(host) else {
            return abi_result(Err(HostError::new(HostErrorKind::HostFailure)));
        };
        abi_result(host.shutdown().map(|()| ProfileHostAbiValue::Unit))
    }))
    .unwrap_or_else(|_| abi_result(Err(HostError::new(HostErrorKind::HostFailure))))
}

#[no_mangle]
pub extern "C" fn reml_profile_host_event_loop_v1(options: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(options) = with_value_ref(options, |value| match value {
            ProfileHostAbiValue::EventLoopOptions(value) => Some(*value),
            _ => None,
        })
        .flatten() else {
            return std::ptr::null_mut();
        };
        abi_value(ProfileHostAbiValue::EventLoop(event_loop(options)))
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "C" fn reml_profile_host_event_post_v1(
    event_loop: *mut c_void,
    message: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        if message.is_null() {
            return abi_result(Err(HostError::new(HostErrorKind::HostFailure)));
        }
        let mut message = Some(HostMessageOwner(message as usize));
        let result = with_value_mut(event_loop, |value| match value {
            ProfileHostAbiValue::EventLoop(event_loop) => event_loop.post(&mut message),
            _ => Err(HostError::new(HostErrorKind::HostFailure)),
        })
        .unwrap_or_else(|| Err(HostError::new(HostErrorKind::HostFailure)));
        drop(message);
        abi_result(result.map(|()| ProfileHostAbiValue::Unit))
    }))
    .unwrap_or_else(|_| abi_result(Err(HostError::new(HostErrorKind::HostFailure))))
}

#[no_mangle]
pub extern "C" fn reml_profile_host_event_receive_v1(
    event_loop: *mut c_void,
    cancellation: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let result = with_value_mut(event_loop, |value| match value {
            ProfileHostAbiValue::EventLoop(event_loop) => event_loop.receive(cancellation),
            _ => Err(HostError::new(HostErrorKind::HostFailure)),
        })
        .unwrap_or_else(|| Err(HostError::new(HostErrorKind::HostFailure)));
        abi_result(result.map(ProfileHostAbiValue::Message))
    }))
    .unwrap_or_else(|_| abi_result(Err(HostError::new(HostErrorKind::HostFailure))))
}

#[no_mangle]
pub extern "C" fn reml_profile_host_event_suspend_v1(event_loop: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let result = with_value_mut(event_loop, |value| match value {
            ProfileHostAbiValue::EventLoop(event_loop) => event_loop.suspend(),
            _ => Err(HostError::new(HostErrorKind::HostFailure)),
        })
        .unwrap_or_else(|| Err(HostError::new(HostErrorKind::HostFailure)));
        abi_result(result.map(ProfileHostAbiValue::SuspendToken))
    }))
    .unwrap_or_else(|_| abi_result(Err(HostError::new(HostErrorKind::HostFailure))))
}

#[no_mangle]
pub extern "C" fn reml_profile_host_event_resume_v1(
    event_loop: *mut c_void,
    token: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(ProfileHostAbiValue::SuspendToken(token)) = take_value(token) else {
            return abi_result(Err(HostError::new(HostErrorKind::HostFailure)));
        };
        let result = with_value_mut(event_loop, |value| match value {
            ProfileHostAbiValue::EventLoop(event_loop) => event_loop.resume(token),
            _ => Err(HostError::new(HostErrorKind::HostFailure)),
        })
        .unwrap_or_else(|| Err(HostError::new(HostErrorKind::HostFailure)));
        abi_result(result.map(|()| ProfileHostAbiValue::Unit))
    }))
    .unwrap_or_else(|_| abi_result(Err(HostError::new(HostErrorKind::HostFailure))))
}

#[no_mangle]
pub extern "C" fn reml_profile_host_event_terminate_v1(
    event_loop: *mut c_void,
    deadline: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(ProfileHostAbiValue::EventLoop(_event_loop)) = take_value(event_loop) else {
            return abi_result(Err(HostError::new(HostErrorKind::HostFailure)));
        };
        let result = match crate::p50_deadline_gate(deadline) {
            crate::P50DeadlineGate::Open => Ok(ProfileHostAbiValue::Unit),
            crate::P50DeadlineGate::Expired => Err(HostError::new(HostErrorKind::Timeout)),
            crate::P50DeadlineGate::Invalid => Err(HostError::new(HostErrorKind::HostFailure)),
        };
        abi_result(result)
    }))
    .unwrap_or_else(|_| abi_result(Err(HostError::new(HostErrorKind::HostFailure))))
}

#[no_mangle]
pub extern "C" fn reml_profile_host_value_release_v1(value: *mut c_void) {
    let _ = release_profile_host_value(value);
}

fn release_profile_host_value(value: *mut c_void) -> bool {
    unsafe { release_abi_handle::<ProfileHostAbiValue>(value, AbiHandleKind::ProfileHostValue) }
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

    unsafe fn take_ok(pointer: *mut c_void) -> ProfileHostAbiValue {
        let Some(ProfileHostAbiValue::Result(Ok(value))) = (unsafe { take_value(pointer) }) else {
            panic!("expected profile host ok result")
        };
        *value
    }

    unsafe fn take_err(pointer: *mut c_void) -> HostError {
        let Some(ProfileHostAbiValue::Result(Err(error))) = (unsafe { take_value(pointer) }) else {
            panic!("expected profile host error result")
        };
        error
    }

    #[test]
    fn manifest_grant_revoke_shutdown_is_terminal() {
        let manifest = reml_profile_host_capability_manifest_v1();
        let limit = reml_profile_host_resource_limit_v1(8);
        let required = reml_profile_host_capability_require_v1(manifest, text("storage"), limit);
        assert!(release_profile_host_value(manifest));
        assert!(release_profile_host_value(limit));
        let host_result = reml_profile_host_capability_instantiate_v1(required);
        let ProfileHostAbiValue::Host(host) = (unsafe { take_ok(host_result) }) else {
            panic!("host")
        };
        let host = abi_value(ProfileHostAbiValue::Host(host));
        let grant_result = reml_profile_host_capability_request_v1(host, text("storage"));
        let ProfileHostAbiValue::Grant(grant) = (unsafe { take_ok(grant_result) }) else {
            panic!("grant")
        };
        let status = reml_profile_host_capability_query_v1(host, text("storage"));
        assert!(matches!(
            unsafe { take_value(status) },
            Some(ProfileHostAbiValue::Status(CapabilityStatus::Granted))
        ));
        let revoked = reml_profile_host_capability_revoke_v1(
            host,
            abi_value(ProfileHostAbiValue::Grant(grant)),
        );
        assert!(matches!(
            unsafe { take_ok(revoked) },
            ProfileHostAbiValue::Unit
        ));
        let shutdown = reml_profile_host_capability_shutdown_v1(host);
        assert!(matches!(
            unsafe { take_ok(shutdown) },
            ProfileHostAbiValue::Unit
        ));
        assert!(!release_profile_host_value(host));
    }

    #[test]
    fn authority_denial_and_cleanup_failure_are_typed() {
        let denied = CapabilityManifest::default()
            .require("denied.storage", ResourceLimit::bounded(1).expect("limit"));
        assert_eq!(
            instantiate(denied).expect_err("denied"),
            HostError::new(HostErrorKind::Denied)
        );

        let denied = CapabilityManifest::default()
            .require("filesystem", ResourceLimit::bounded(1).expect("limit"));
        assert_eq!(
            instantiate(denied).expect_err("unsupported"),
            HostError::new(HostErrorKind::Unsupported)
        );

        let manifest = CapabilityManifest::default()
            .require("network", ResourceLimit::bounded(1).expect("limit"));
        let mut host = instantiate(manifest).expect("host");
        let _grant = host.request("network").expect("grant");
        assert_eq!(
            host.shutdown().expect_err("active grant must fail cleanup"),
            HostError::new(HostErrorKind::CleanupFailed)
        );
    }

    #[test]
    fn public_query_distinguishes_policies_grants_and_unknown_hosts() {
        use crate::{
            config_string_from_value, dec_ref, p50_errors_record_fields, reml_is_ctor_tag,
        };

        let manifest =
            CapabilityManifest::default().require("storage", ResourceLimit::bounded(8).unwrap());
        let mut first = instantiate(manifest.clone()).unwrap();
        let grant = first.request("storage").unwrap();
        let first = abi_value(ProfileHostAbiValue::Host(first));
        let second = abi_value(ProfileHostAbiValue::Host(instantiate(manifest).unwrap()));

        for (handle, id, expected, denial_tag, unavailable_tag) in [
            (first, "storage", CapabilityStatus::Granted, None, None),
            (second, "storage", CapabilityStatus::Denied, Some(0), None),
            (second, "clock", CapabilityStatus::Denied, Some(1), None),
            (
                second,
                "filesystem",
                CapabilityStatus::Unsupported,
                None,
                None,
            ),
            (
                std::ptr::null_mut(),
                "storage",
                CapabilityStatus::Unavailable,
                None,
                Some(3),
            ),
        ] {
            unsafe {
                let status = reml_profile_host_capability_query_v2(handle, text(id));
                let detail = reml_profile_host_capability_query_detail_v1(handle, text(id));
                let fields = p50_errors_record_fields(detail, 4).unwrap();
                assert!(reml_is_ctor_tag(status, expected as i32));
                assert!(reml_is_ctor_tag(fields[2], expected as i32));
                assert_eq!(
                    config_string_from_value(fields[1]).unwrap().as_deref(),
                    Some(id)
                );
                let target = config_string_from_value(fields[3]).unwrap().unwrap();
                assert!(target.starts_with("host:"));
                if expected == CapabilityStatus::Granted {
                    assert!(fields[0].is_null());
                } else {
                    let error = p50_errors_record_fields(fields[0], 6).unwrap();
                    assert_eq!(
                        config_string_from_value(error[0]).unwrap().as_deref(),
                        Some(id)
                    );
                    assert_eq!(
                        config_string_from_value(error[4]).unwrap().as_deref(),
                        Some("reml-profile-host")
                    );
                    assert!(denial_tag
                        .map_or(error[2].is_null(), |tag| reml_is_ctor_tag(error[2], tag)));
                    assert!(unavailable_tag
                        .map_or(error[5].is_null(), |tag| reml_is_ctor_tag(error[5], tag)));
                }
                dec_ref(detail);
                dec_ref(status);
            }
        }
        unsafe {
            with_value_mut(first, |value| match value {
                ProfileHostAbiValue::Host(host) => host.revoke(grant).unwrap(),
                _ => panic!("host handle"),
            })
            .unwrap();
        }
        assert!(release_profile_host_value(first));
        assert!(release_profile_host_value(second));
    }

    #[test]
    fn event_loop_has_finite_nonzero_bounds() {
        let options = EventLoopOptions::bounded();
        let event_loop = event_loop(options);
        assert_eq!(event_loop.maximum_queue, 256);
        assert_eq!(event_loop.remaining_steps, 4096);
        assert_eq!(
            EventLoopOptions::new(0, 1).expect_err("zero queue"),
            HostError::new(HostErrorKind::QuotaExceeded)
        );
        let options = reml_profile_host_event_loop_options_bounded_v1();
        let event_loop = reml_profile_host_event_loop_v1(options);
        assert!(release_profile_host_value(options));
        let Some(ProfileHostAbiValue::EventLoop(event_loop)) = (unsafe { take_value(event_loop) })
        else {
            panic!("event loop ABI value")
        };
        assert_eq!(event_loop.maximum_queue, 256);
    }

    #[test]
    fn event_queue_suspend_resume_and_terminate_are_bounded() {
        let options = abi_value(ProfileHostAbiValue::EventLoopOptions(
            EventLoopOptions::new(1, 8).expect("bounded options"),
        ));
        let event_loop = reml_profile_host_event_loop_v1(options);
        assert!(release_profile_host_value(options));

        let message = unsafe { crate::reml_box_i64(42) };
        assert!(matches!(
            unsafe { take_ok(reml_profile_host_event_post_v1(event_loop, message)) },
            ProfileHostAbiValue::Unit
        ));
        let suspended = unsafe { take_ok(reml_profile_host_event_suspend_v1(event_loop)) };
        let ProfileHostAbiValue::SuspendToken(token) = suspended else {
            panic!("suspend token")
        };
        let unavailable = reml_profile_host_event_receive_v1(event_loop, std::ptr::null_mut());
        let Some(ProfileHostAbiValue::Result(Err(error))) = (unsafe { take_value(unavailable) })
        else {
            panic!("suspended receive error")
        };
        assert_eq!(error.kind, HostErrorKind::Unavailable);
        assert!(matches!(
            unsafe {
                take_ok(reml_profile_host_event_resume_v1(
                    event_loop,
                    abi_value(ProfileHostAbiValue::SuspendToken(token)),
                ))
            },
            ProfileHostAbiValue::Unit
        ));
        let received = unsafe {
            take_ok(reml_profile_host_event_receive_v1(
                event_loop,
                std::ptr::null_mut(),
            ))
        };
        let ProfileHostAbiValue::Message(message) = received else {
            panic!("message")
        };
        assert_eq!(
            unsafe { crate::reml_unbox_i64(message.0 as *mut c_void) },
            42
        );
        drop(message);
        assert!(matches!(
            unsafe {
                take_ok(reml_profile_host_event_terminate_v1(
                    event_loop,
                    std::ptr::null_mut(),
                ))
            },
            ProfileHostAbiValue::Unit
        ));
        assert!(!release_profile_host_value(event_loop));
    }

    #[test]
    fn event_queue_rejects_capacity_steps_cancellation_and_stale_tokens() {
        let loop_with_limits = |queue, steps| {
            abi_value(ProfileHostAbiValue::EventLoop(event_loop(
                EventLoopOptions::new(queue, steps).expect("options"),
            )))
        };

        let event_loop = loop_with_limits(1, 4);
        assert!(matches!(
            unsafe {
                take_ok(reml_profile_host_event_post_v1(
                    event_loop,
                    crate::reml_box_i64(1),
                ))
            },
            ProfileHostAbiValue::Unit
        ));
        assert_eq!(
            unsafe {
                take_err(reml_profile_host_event_post_v1(
                    event_loop,
                    crate::reml_box_i64(2),
                ))
            }
            .kind,
            HostErrorKind::QuotaExceeded
        );
        drop(unsafe {
            take_ok(reml_profile_host_event_receive_v1(
                event_loop,
                std::ptr::null_mut(),
            ))
        });
        assert_eq!(
            unsafe {
                take_err(reml_profile_host_event_receive_v1(
                    event_loop,
                    std::ptr::null_mut(),
                ))
            }
            .kind,
            HostErrorKind::Unavailable
        );
        assert_eq!(
            unsafe { take_err(reml_profile_host_event_suspend_v1(event_loop)) }.kind,
            HostErrorKind::QuotaExceeded
        );
        drop(unsafe {
            take_ok(reml_profile_host_event_terminate_v1(
                event_loop,
                std::ptr::null_mut(),
            ))
        });

        let cancelled_loop = loop_with_limits(1, 4);
        drop(unsafe {
            take_ok(reml_profile_host_event_post_v1(
                cancelled_loop,
                crate::reml_box_i64(3),
            ))
        });
        let cancellation = crate::p50_cancellation_owner(std::sync::Arc::new(
            std::sync::atomic::AtomicBool::new(true),
        ));
        assert_eq!(
            unsafe {
                take_err(reml_profile_host_event_receive_v1(
                    cancelled_loop,
                    cancellation,
                ))
            }
            .kind,
            HostErrorKind::Timeout
        );
        unsafe { crate::dec_ref(cancellation) };
        drop(unsafe {
            take_ok(reml_profile_host_event_terminate_v1(
                cancelled_loop,
                std::ptr::null_mut(),
            ))
        });

        let first_loop = loop_with_limits(1, 4);
        let second_loop = loop_with_limits(1, 4);
        let token = unsafe { take_ok(reml_profile_host_event_suspend_v1(first_loop)) };
        let ProfileHostAbiValue::SuspendToken(token) = token else {
            panic!("token")
        };
        assert_eq!(
            unsafe {
                take_err(reml_profile_host_event_resume_v1(
                    second_loop,
                    abi_value(ProfileHostAbiValue::SuspendToken(token)),
                ))
            }
            .kind,
            HostErrorKind::HostFailure
        );
        for event_loop in [first_loop, second_loop] {
            drop(unsafe {
                take_ok(reml_profile_host_event_terminate_v1(
                    event_loop,
                    std::ptr::null_mut(),
                ))
            });
        }

        let expired_loop = loop_with_limits(1, 2);
        let deadline = crate::p50_deadline_owner(std::time::Duration::ZERO);
        assert_eq!(
            unsafe { take_err(reml_profile_host_event_terminate_v1(expired_loop, deadline)) }.kind,
            HostErrorKind::Timeout
        );
        unsafe { crate::dec_ref(deadline) };
        assert!(!release_profile_host_value(expired_loop));
    }
}
