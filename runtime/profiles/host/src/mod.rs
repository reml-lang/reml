//! Deterministic in-process provider for `reml-profile-host`.
//!
//! Provides no ambient OS privileges. The fixture exercises finite event queues,
//! provider identity, and the lifecycle of host resources.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::abi::{
    into_abi_handle, release_abi_handle, take_abi_handle, with_abi_handle_mut, with_abi_handle_ref,
    AbiHandleKind,
};

mod source_abi;
pub use source_abi::*;

static NEXT_EVENT_LOOP_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CapabilityManifest;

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

#[derive(Debug, PartialEq)]
pub struct Host;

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

#[no_mangle]
pub extern "C" fn reml_profile_host_capability_manifest_v1() -> *mut c_void {
    abi_value(ProfileHostAbiValue::Manifest(CapabilityManifest))
}

#[no_mangle]
pub extern "C" fn reml_profile_host_event_loop_options_bounded_v1() -> *mut c_void {
    abi_value(ProfileHostAbiValue::EventLoopOptions(
        EventLoopOptions::bounded(),
    ))
}

#[no_mangle]
pub extern "C" fn reml_profile_host_capability_instantiate_v1(
    manifest: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(ProfileHostAbiValue::Manifest(_)) = take_value(manifest) else {
            return abi_result(Err(HostError::new(HostErrorKind::HostFailure)));
        };
        abi_result(Ok(ProfileHostAbiValue::Host(Host)))
    }))
    .unwrap_or_else(|_| abi_result(Err(HostError::new(HostErrorKind::HostFailure))))
}

#[no_mangle]
pub extern "C" fn reml_profile_host_capability_shutdown_v1(host: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(ProfileHostAbiValue::Host(_)) = take_value(host) else {
            return abi_result(Err(HostError::new(HostErrorKind::HostFailure)));
        };
        abi_result(Ok(ProfileHostAbiValue::Unit))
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
    fn host_shutdown_is_terminal() {
        let manifest = reml_profile_host_capability_manifest_v1();
        let host = unsafe { take_ok(reml_profile_host_capability_instantiate_v1(manifest)) };
        assert!(!release_profile_host_value(manifest));
        let host = abi_value(host);
        let stopped = unsafe { take_ok(reml_profile_host_capability_shutdown_v1(host)) };
        assert!(matches!(stopped, ProfileHostAbiValue::Unit));
        let repeated = unsafe { take_err(reml_profile_host_capability_shutdown_v1(host)) };
        assert_eq!(repeated, HostError::new(HostErrorKind::HostFailure));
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
