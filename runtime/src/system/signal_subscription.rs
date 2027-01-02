//! Signal subscriptions for `std.os.signal`.
//!
//! A subscription replaces the process-wide disposition of its signals with a handler that only
//! counts deliveries, so it works no matter which thread the system picks. Every subscription
//! compares the counters with the values it has already seen. The last subscription of a signal
//! puts the previous disposition back.

use std::collections::BTreeMap;
use std::io;
use std::mem::{zeroed, MaybeUninit};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::runtime::{SignalError, SignalErrorKind};

const POLL_INTERVAL: Duration = Duration::from_millis(5);
const SIGNAL_LIMIT: usize = 65;

/// Returning from a handler for these signals repeats the fault or hides an abort.
const FAULTS: &[i32] = &[
    libc::SIGILL,
    libc::SIGTRAP,
    libc::SIGABRT,
    libc::SIGFPE,
    libc::SIGBUS,
    libc::SIGSEGV,
    libc::SIGSYS,
];

static DELIVERED: [AtomicU64; SIGNAL_LIMIT] = [const { AtomicU64::new(0) }; SIGNAL_LIMIT];
static INSTALLED: Mutex<BTreeMap<i32, Installed>> = Mutex::new(BTreeMap::new());

struct Installed {
    subscriptions: usize,
    previous: libc::sigaction,
}

// Everything reachable from a signal handler has to be async-signal-safe.
extern "C" fn count_delivery(signal: libc::c_int) {
    if let Some(counter) = usize::try_from(signal)
        .ok()
        .and_then(|at| DELIVERED.get(at))
    {
        counter.fetch_add(1, Ordering::Release);
    }
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

fn delivered(signal: i32) -> u64 {
    DELIVERED[signal as usize].load(Ordering::Acquire)
}

fn install(signal: i32) -> io::Result<()> {
    let mut installed = lock(&INSTALLED);
    if let Some(entry) = installed.get_mut(&signal) {
        entry.subscriptions += 1;
        return Ok(());
    }
    let handler: extern "C" fn(libc::c_int) = count_delivery;
    let mut action: libc::sigaction = unsafe { zeroed() };
    action.sa_sigaction = handler as usize;
    action.sa_flags = libc::SA_RESTART;
    unsafe { libc::sigemptyset(&mut action.sa_mask) };
    let mut previous = MaybeUninit::uninit();
    if unsafe { libc::sigaction(signal, &action, previous.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    installed.insert(
        signal,
        Installed {
            subscriptions: 1,
            previous: unsafe { previous.assume_init() },
        },
    );
    Ok(())
}

fn uninstall(signal: i32) -> io::Result<()> {
    let mut installed = lock(&INSTALLED);
    let Some(entry) = installed.get_mut(&signal) else {
        return Ok(());
    };
    if entry.subscriptions > 1 {
        entry.subscriptions -= 1;
        return Ok(());
    }
    if unsafe { libc::sigaction(signal, &entry.previous, std::ptr::null_mut()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    installed.remove(&signal);
    Ok(())
}

fn failure(message: &str) -> SignalError {
    SignalError::new(SignalErrorKind::RuntimeFailure, message)
}

pub(crate) struct SignalSubscription {
    /// Each signal with the delivery count that `receive` has already reported.
    seen: Mutex<BTreeMap<i32, u64>>,
    closed: Arc<AtomicBool>,
}

impl SignalSubscription {
    pub(crate) fn new(signals: impl IntoIterator<Item = i64>) -> Result<Self, SignalError> {
        let subscription = Self {
            seen: Mutex::default(),
            closed: Arc::default(),
        };
        let mut seen = lock(&subscription.seen);
        for signal in signals {
            let invalid = || {
                SignalError::new(
                    SignalErrorKind::InvalidSignal,
                    format!("signal cannot be subscribed: {signal}"),
                )
            };
            let signal = i32::try_from(signal)
                .ok()
                .filter(|signal| (1..SIGNAL_LIMIT as i32).contains(signal))
                .filter(|signal| !FAULTS.contains(signal))
                .ok_or_else(invalid)?;
            if seen.contains_key(&signal) {
                continue;
            }
            // Read first: a signal that arrives right after the installation must be reported.
            let before = delivered(signal);
            install(signal).map_err(|_| invalid())?;
            seen.insert(signal, before);
        }
        if seen.is_empty() {
            return Err(SignalError::new(
                SignalErrorKind::InvalidSignal,
                "signal set must not be empty",
            ));
        }
        drop(seen);
        Ok(subscription)
    }

    /// Becomes true when the subscription closes.
    pub(crate) fn closed(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.closed)
    }

    fn check_open(&self) -> Result<(), SignalError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(failure("subscription is closed"));
        }
        Ok(())
    }

    fn take_delivered(&self) -> Option<i32> {
        lock(&self.seen).iter_mut().find_map(|(signal, seen)| {
            let now = delivered(*signal);
            (std::mem::replace(seen, now) != now).then_some(*signal)
        })
    }

    pub(crate) fn receive(&self, cancelled: impl Fn() -> bool) -> Result<i64, SignalError> {
        let waiting = crate::runtime::async_scheduler::PolledWait::default();
        loop {
            self.check_open()?;
            if cancelled() {
                return Err(SignalError::new(
                    SignalErrorKind::TimedOut,
                    "signal receive cancelled",
                ));
            }
            if let Some(signal) = self.take_delivered() {
                return Ok(i64::from(signal));
            }
            waiting.check();
            std::thread::sleep(POLL_INTERVAL);
        }
    }

    pub(crate) fn restore(&self, signal: i64) -> Result<(), SignalError> {
        self.check_open()?;
        let mut seen = lock(&self.seen);
        let signal = i32::try_from(signal)
            .ok()
            .filter(|signal| seen.contains_key(signal))
            .ok_or_else(|| {
                SignalError::new(
                    SignalErrorKind::InvalidSignal,
                    format!("signal is not in this subscription: {signal}"),
                )
            })?;
        uninstall(signal).map_err(|_| failure("failed to restore the signal disposition"))?;
        seen.remove(&signal);
        Ok(())
    }

    pub(crate) fn close(&self) -> Result<(), SignalError> {
        if self.closed.swap(true, Ordering::AcqRel) {
            return Err(failure("subscription is closed"));
        }
        let mut restored = true;
        for signal in std::mem::take(&mut *lock(&self.seen)).into_keys() {
            restored &= uninstall(signal).is_ok();
        }
        if restored {
            Ok(())
        } else {
            Err(failure("failed to restore the signal disposition"))
        }
    }
}

impl Drop for SignalSubscription {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEVER: fn() -> bool = || false;

    fn handler(signal: i32) -> usize {
        let mut action: libc::sigaction = unsafe { zeroed() };
        assert_eq!(
            unsafe { libc::sigaction(signal, std::ptr::null(), &mut action) },
            0
        );
        action.sa_sigaction
    }

    fn send(signal: i32) {
        assert_eq!(unsafe { libc::kill(libc::getpid(), signal) }, 0);
    }

    #[test]
    fn deliveries_reach_every_subscription_from_any_thread() {
        let _guard = crate::test_support::lock();
        let signal = libc::SIGUSR1;
        let original = handler(signal);
        let first = SignalSubscription::new([i64::from(signal)]).unwrap();
        let second =
            SignalSubscription::new([i64::from(signal), i64::from(libc::SIGUSR2)]).unwrap();
        std::thread::scope(|scope| {
            let waiting = scope.spawn(|| first.receive(NEVER));
            send(signal);
            assert_eq!(waiting.join().unwrap().unwrap(), i64::from(signal));
        });
        assert_eq!(second.receive(NEVER).unwrap(), i64::from(signal));
        // 読む前に重なった配送は1回にまとまる。
        send(signal);
        send(signal);
        assert_eq!(second.receive(NEVER).unwrap(), i64::from(signal));
        assert_eq!(
            second.receive(|| true).unwrap_err().kind,
            SignalErrorKind::TimedOut
        );

        first.close().unwrap();
        assert!(first.closed().load(Ordering::Acquire));
        assert_eq!(
            first.receive(NEVER).unwrap_err().kind,
            SignalErrorKind::RuntimeFailure
        );
        assert!(first.close().is_err());
        assert_ne!(handler(signal), original);
        second.restore(i64::from(signal)).unwrap();
        assert!(second.restore(i64::from(signal)).is_err());
        assert_eq!(handler(signal), original);
        assert_ne!(handler(libc::SIGUSR2), original);
        drop(second);
        assert_eq!(handler(libc::SIGUSR2), original);
    }

    #[test]
    fn closing_or_cancelling_wakes_a_waiting_receive() {
        let _guard = crate::test_support::lock();
        for close in [true, false] {
            let subscription = SignalSubscription::new([i64::from(libc::SIGUSR2)]).unwrap();
            let cancelled = AtomicBool::new(false);
            std::thread::scope(|scope| {
                let waiting =
                    scope.spawn(|| subscription.receive(|| cancelled.load(Ordering::Acquire)));
                std::thread::sleep(Duration::from_millis(20));
                assert!(!waiting.is_finished());
                if close {
                    subscription.close().unwrap();
                } else {
                    cancelled.store(true, Ordering::Release);
                }
                assert_eq!(
                    waiting.join().unwrap().unwrap_err().kind,
                    if close {
                        SignalErrorKind::RuntimeFailure
                    } else {
                        SignalErrorKind::TimedOut
                    }
                );
            });
        }
    }

    #[test]
    fn unusable_signals_are_rejected_and_leave_no_handler() {
        let _guard = crate::test_support::lock();
        let original = handler(libc::SIGUSR1);
        for invalid in [
            0,
            -1,
            i64::from(libc::SIGKILL),
            i64::from(libc::SIGSTOP),
            i64::from(libc::SIGSEGV),
            65,
            i64::MAX,
        ] {
            let error = SignalSubscription::new([i64::from(libc::SIGUSR1), invalid])
                .err()
                .expect("invalid signal");
            assert_eq!(error.kind, SignalErrorKind::InvalidSignal, "{invalid}");
            assert_eq!(handler(libc::SIGUSR1), original, "{invalid}");
        }
        assert!(SignalSubscription::new([]).is_err());
    }
}
