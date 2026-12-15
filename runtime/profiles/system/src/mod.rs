//! Signal subscription provider for `reml-profile-system`.
//!
//! Each unique subscription holds signals blocked on its creating thread.
//! The final subscription restores each signal's mask. POSIX signals are coalesced.

use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
#[cfg(unix)]
use std::{cell::RefCell, collections::BTreeMap};

const SUBSCRIPTION_MAGIC: u64 = 0x5245_4d4c_5359_5353;

#[cfg(unix)]
struct SignalMaskOwner {
    subscriptions: usize,
    originally_blocked: bool,
}

#[cfg(unix)]
thread_local! {
    static SIGNAL_MASK_OWNERS: RefCell<BTreeMap<i32, SignalMaskOwner>> = RefCell::default();
}

#[cfg(unix)]
struct SignalSubscription {
    magic: u64,
    creator: std::thread::ThreadId,
    active: libc::sigset_t,
    signals: Vec<i32>,
    closed: bool,
    cancellation: Arc<AtomicBool>,
}

#[cfg(unix)]
impl SignalSubscription {
    fn restore_original(&mut self) -> bool {
        if !self.closed
            && self.creator == std::thread::current().id()
            && !restore_signal_masks(&self.signals)
        {
            return false;
        }
        self.closed = true;
        self.magic = 0;
        self.cancellation.store(true, Ordering::Release);
        true
    }
}

#[cfg(unix)]
impl Drop for SignalSubscription {
    fn drop(&mut self) {
        let _ = self.restore_original();
    }
}

#[cfg(unix)]
fn restore_signal_masks(signals: &[i32]) -> bool {
    SIGNAL_MASK_OWNERS
        .try_with(|owners| {
            let mut owners = owners.borrow_mut();
            let mut unblock = unsafe { std::mem::zeroed::<libc::sigset_t>() };
            unsafe { libc::sigemptyset(&mut unblock) };
            for signal in signals {
                let Some(owner) = owners.get(signal) else {
                    return false;
                };
                if owner.subscriptions == 1 && !owner.originally_blocked {
                    unsafe { libc::sigaddset(&mut unblock, *signal) };
                }
            }
            if unsafe { libc::pthread_sigmask(libc::SIG_UNBLOCK, &unblock, std::ptr::null_mut()) }
                != 0
            {
                return false;
            }
            for signal in signals {
                let owner = owners
                    .get_mut(signal)
                    .expect("active subscription owns signal");
                owner.subscriptions -= 1;
                if owner.subscriptions == 0 {
                    owners.remove(signal);
                }
            }
            true
        })
        .unwrap_or(false)
}

#[cfg(unix)]
extern "C" fn release_subscription(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut SignalSubscription) });
    }
}

fn error(kind: crate::runtime::SignalErrorKind, message: &str) -> *mut c_void {
    let error = crate::runtime::SignalError::new(kind, message);
    unsafe {
        crate::reml_result_err_payload(crate::system_signal_abi::runtime_box_signal_error(&error))
    }
}

fn guarded(operation: impl FnOnce() -> *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(operation)).unwrap_or_else(|_| {
        error(
            crate::runtime::SignalErrorKind::RuntimeFailure,
            "profile system signal provider panicked",
        )
    })
}

#[cfg(unix)]
unsafe fn subscription_mut(value: *mut c_void) -> Option<&'static mut SignalSubscription> {
    if value.is_null()
        || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_FOREIGN_OWNER
    {
        return None;
    }
    let payload = unsafe { crate::reml_foreign_owner_payload(value) };
    let subscription = unsafe { (payload as *mut SignalSubscription).as_mut() }?;
    (subscription.magic == SUBSCRIPTION_MAGIC && !subscription.closed).then_some(subscription)
}

#[cfg(unix)]
fn options(value: *mut c_void) -> Result<usize, *mut c_void> {
    let Some(capacity) = crate::p50_record_field(value, 0, 2) else {
        return Err(error(
            crate::runtime::SignalErrorKind::InvalidSignal,
            "SignalOptions is invalid",
        ));
    };
    let Some(coalesce) = crate::p50_record_field(value, 1, 2) else {
        return Err(error(
            crate::runtime::SignalErrorKind::InvalidSignal,
            "SignalOptions is invalid",
        ));
    };
    if unsafe { crate::reml_get_type_tag(capacity) } != crate::REML_TAG_INT
        || unsafe { crate::reml_get_type_tag(coalesce) } != crate::REML_TAG_BOOL
    {
        return Err(error(
            crate::runtime::SignalErrorKind::InvalidSignal,
            "SignalOptions fields are invalid",
        ));
    }
    let capacity = unsafe { crate::reml_unbox_i64(capacity) };
    if !(1..=1024).contains(&capacity) {
        return Err(error(
            crate::runtime::SignalErrorKind::InvalidSignal,
            "signal queue capacity must be between 1 and 1024",
        ));
    }
    if !unsafe { crate::reml_unbox_bool(coalesce) } {
        return Err(error(
            crate::runtime::SignalErrorKind::Unsupported,
            "Darwin provider requires coalesced delivery",
        ));
    }
    Ok(capacity as usize)
}

#[cfg(unix)]
fn build_subscription(signals: &[i32], capacity: usize) -> *mut c_void {
    if signals.is_empty() || signals.len() > capacity {
        return error(
            crate::runtime::SignalErrorKind::InvalidSignal,
            "signal set must be non-empty and fit the bounded queue",
        );
    }
    let mut active = unsafe { std::mem::zeroed::<libc::sigset_t>() };
    let mut original = unsafe { std::mem::zeroed::<libc::sigset_t>() };
    unsafe { libc::sigemptyset(&mut active) };
    for &signal in signals {
        if signal <= 0 || signal == libc::SIGKILL || signal == libc::SIGSTOP {
            return error(
                crate::runtime::SignalErrorKind::InvalidSignal,
                "signal cannot be subscribed",
            );
        }
        if unsafe { libc::sigaddset(&mut active, signal) } != 0 {
            return error(
                crate::runtime::SignalErrorKind::InvalidSignal,
                "signal set is invalid",
            );
        }
    }
    if unsafe { libc::pthread_sigmask(libc::SIG_BLOCK, &active, &mut original) } != 0 {
        return error(
            crate::runtime::SignalErrorKind::RuntimeFailure,
            "failed to install signal mask",
        );
    }
    let mut signals = signals.to_vec();
    signals.sort_unstable();
    signals.dedup();
    SIGNAL_MASK_OWNERS.with(|owners| {
        let mut owners = owners.borrow_mut();
        for &signal in &signals {
            let owner = owners.entry(signal).or_insert_with(|| SignalMaskOwner {
                subscriptions: 0,
                originally_blocked: (unsafe { libc::sigismember(&original, signal) }) == 1,
            });
            owner.subscriptions += 1;
        }
    });
    let payload = Box::into_raw(Box::new(SignalSubscription {
        magic: SUBSCRIPTION_MAGIC,
        creator: std::thread::current().id(),
        active,
        signals,
        closed: false,
        cancellation: Arc::new(AtomicBool::new(false)),
    }))
    .cast();
    let owner =
        unsafe { crate::reml_foreign_owner_new(payload, release_subscription as *mut c_void) };
    crate::ok_result(owner)
}

#[no_mangle]
pub extern "C" fn reml_profile_system_signal_subscribe_v1(
    signals: *mut c_void,
    opts: *mut c_void,
) -> *mut c_void {
    guarded(|| {
        #[cfg(unix)]
        {
            let capacity = match options(opts) {
                Ok(value) => value,
                Err(value) => return value,
            };
            let Some(values) = (unsafe { crate::runtime_set_values(signals) }) else {
                return error(
                    crate::runtime::SignalErrorKind::InvalidSignal,
                    "signals is not a Set<Signal>",
                );
            };
            let mut decoded = Vec::with_capacity(values.len());
            for value in values {
                let Ok(signal) = (unsafe { crate::config_i64_from_value(*value) }) else {
                    return error(
                        crate::runtime::SignalErrorKind::InvalidSignal,
                        "signal set contains an invalid value",
                    );
                };
                let Ok(signal) = i32::try_from(signal) else {
                    return error(
                        crate::runtime::SignalErrorKind::InvalidSignal,
                        "signal is out of range",
                    );
                };
                decoded.push(signal);
            }
            build_subscription(&decoded, capacity)
        }
        #[cfg(not(unix))]
        {
            let _ = (signals, opts);
            error(
                crate::runtime::SignalErrorKind::Unsupported,
                "profile.system.signal.unsupported_target",
            )
        }
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_system_signal_termination_v1() -> *mut c_void {
    guarded(|| {
        #[cfg(unix)]
        {
            build_subscription(&[libc::SIGINT, libc::SIGTERM], 2)
        }
        #[cfg(not(unix))]
        {
            error(
                crate::runtime::SignalErrorKind::Unsupported,
                "profile.system.signal.unsupported_target",
            )
        }
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_system_signal_cancellation_v1(value: *mut c_void) -> *mut c_void {
    guarded(|| {
        #[cfg(unix)]
        {
            let Some(subscription) = (unsafe { subscription_mut(value) }) else {
                return std::ptr::null_mut();
            };
            crate::p50_cancellation_owner(Arc::clone(&subscription.cancellation))
        }
        #[cfg(not(unix))]
        {
            let _ = value;
            std::ptr::null_mut()
        }
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_system_signal_receive_v1(
    value: *mut c_void,
    cancellation: *mut c_void,
) -> *mut c_void {
    guarded(|| {
        #[cfg(unix)]
        {
            let Some(subscription) = (unsafe { subscription_mut(value) }) else {
                return error(
                    crate::runtime::SignalErrorKind::RuntimeFailure,
                    "subscription is closed or foreign",
                );
            };
            if subscription.creator != std::thread::current().id() {
                return error(
                    crate::runtime::SignalErrorKind::RuntimeFailure,
                    "subscription belongs to another thread",
                );
            }
            if crate::p50_cancellation_from_value(cancellation).is_none()
                || crate::p50_cancellation_requested(cancellation)
                || subscription.cancellation.load(Ordering::Acquire)
            {
                return error(
                    crate::runtime::SignalErrorKind::TimedOut,
                    "signal receive cancelled",
                );
            }
            let mut signal = 0;
            if unsafe { libc::sigwait(&subscription.active, &mut signal) } != 0 {
                return error(
                    crate::runtime::SignalErrorKind::RuntimeFailure,
                    "signal receive failed",
                );
            }
            if crate::p50_cancellation_requested(cancellation) {
                return error(
                    crate::runtime::SignalErrorKind::TimedOut,
                    "signal receive cancelled",
                );
            }
            let signal = unsafe { crate::reml_box_i64(signal as i64) };
            let count = unsafe { crate::reml_box_i64(1) };
            let mut fields = [signal, count];
            let event = unsafe { crate::reml_record_from(2, fields.as_mut_ptr()) };
            unsafe {
                crate::dec_ref(signal);
                crate::dec_ref(count);
            }
            crate::ok_result(event)
        }
        #[cfg(not(unix))]
        {
            let _ = (value, cancellation);
            error(
                crate::runtime::SignalErrorKind::Unsupported,
                "profile.system.signal.unsupported_target",
            )
        }
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_system_signal_restore_v1(
    value: *mut c_void,
    signal: *mut c_void,
) -> *mut c_void {
    guarded(|| {
        #[cfg(unix)]
        {
            let Some(subscription) = (unsafe { subscription_mut(value) }) else {
                return error(
                    crate::runtime::SignalErrorKind::RuntimeFailure,
                    "subscription is closed or foreign",
                );
            };
            if subscription.creator != std::thread::current().id() {
                return error(
                    crate::runtime::SignalErrorKind::RuntimeFailure,
                    "subscription belongs to another thread",
                );
            }
            let Ok(signal) = (unsafe { crate::config_i64_from_value(signal) }) else {
                return error(
                    crate::runtime::SignalErrorKind::InvalidSignal,
                    "signal is invalid",
                );
            };
            let Ok(signal) = i32::try_from(signal) else {
                return error(
                    crate::runtime::SignalErrorKind::InvalidSignal,
                    "signal is out of range",
                );
            };
            if unsafe { libc::sigismember(&subscription.active, signal) } != 1 {
                return error(
                    crate::runtime::SignalErrorKind::InvalidSignal,
                    "signal is not active in this subscription",
                );
            }
            if !restore_signal_masks(&[signal]) {
                return error(
                    crate::runtime::SignalErrorKind::RuntimeFailure,
                    "failed to restore signal mask",
                );
            }
            unsafe { libc::sigdelset(&mut subscription.active, signal) };
            subscription
                .signals
                .retain(|candidate| *candidate != signal);
            crate::ok_result(std::ptr::null_mut())
        }
        #[cfg(not(unix))]
        {
            let _ = (value, signal);
            error(
                crate::runtime::SignalErrorKind::Unsupported,
                "profile.system.signal.unsupported_target",
            )
        }
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_system_signal_close_v1(value: *mut c_void) -> *mut c_void {
    guarded(|| {
        #[cfg(unix)]
        {
            let Some(subscription) = (unsafe { subscription_mut(value) }) else {
                return error(
                    crate::runtime::SignalErrorKind::RuntimeFailure,
                    "subscription is closed or foreign",
                );
            };
            if subscription.creator != std::thread::current().id() {
                return error(
                    crate::runtime::SignalErrorKind::RuntimeFailure,
                    "subscription belongs to another thread",
                );
            }
            if !subscription.restore_original() {
                return error(
                    crate::runtime::SignalErrorKind::RuntimeFailure,
                    "failed to restore signal mask",
                );
            }
            unsafe { crate::dec_ref(value) };
            crate::ok_result(std::ptr::null_mut())
        }
        #[cfg(not(unix))]
        {
            let _ = value;
            error(
                crate::runtime::SignalErrorKind::Unsupported,
                "profile.system.signal.unsupported_target",
            )
        }
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_system_value_release_v1(value: *mut c_void) {
    if !value.is_null() {
        unsafe { crate::dec_ref(value) };
    }
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    #[test]
    fn close_restores_mask_and_cancels_derived_token() {
        let result = super::reml_profile_system_signal_termination_v1();
        assert!(!result.is_null());
        let subscription = unsafe { crate::reml_adt_payload(result) };
        assert!(!subscription.is_null());
        unsafe { crate::inc_ref(subscription) };
        let cancellation = super::reml_profile_system_signal_cancellation_v1(subscription);
        assert!(!cancellation.is_null());
        assert!(!crate::p50_cancellation_requested(cancellation));
        let closed = super::reml_profile_system_signal_close_v1(subscription);
        assert!(!closed.is_null());
        assert!(crate::p50_cancellation_requested(cancellation));
        unsafe {
            crate::dec_ref(cancellation);
            crate::dec_ref(closed);
            crate::dec_ref(result);
        }
    }

    #[cfg(unix)]
    #[test]
    fn overlapping_subscriptions_restore_the_mask_after_the_last_owner() {
        fn blocked(signal: i32) -> bool {
            let mut mask = unsafe { std::mem::zeroed::<libc::sigset_t>() };
            assert_eq!(
                unsafe { libc::pthread_sigmask(libc::SIG_BLOCK, std::ptr::null(), &mut mask) },
                0
            );
            (unsafe { libc::sigismember(&mask, signal) }) == 1
        }

        let signal = libc::SIGUSR1;
        let original = blocked(signal);
        for close_first in [0, 1] {
            let subscriptions = [
                super::build_subscription(&[signal], 1),
                super::build_subscription(&[signal], 1),
            ];
            assert!(blocked(signal));
            for index in [close_first, 1 - close_first] {
                let subscription = unsafe { crate::reml_adt_payload(subscriptions[index]) };
                unsafe { crate::inc_ref(subscription) };
                let closed = super::reml_profile_system_signal_close_v1(subscription);
                assert!(unsafe { crate::reml_is_ctor_tag(closed, crate::RESULT_TAG_OK) });
                unsafe {
                    crate::dec_ref(closed);
                    crate::dec_ref(subscriptions[index]);
                }
                assert_eq!(blocked(signal), index == close_first || original);
            }
        }
    }
}
