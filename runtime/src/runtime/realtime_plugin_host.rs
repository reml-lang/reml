//! 署名と起動権限を検証済みの公式タイマーへ、ホストの時計とハンドラーを渡す。

use crate::time::{Duration, Instant};

#[cfg(all(test, reml_native_plugin_host))]
#[path = "realtime_plugin_host_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RealTimeError {
    Unsupported,
    TimerOverflow,
    ClockFailed,
    WorkerFailed,
    HandlerFailed,
    SelfWait,
    UnknownTimer,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TimerHandle(u64);

pub struct TimerEvent {
    pub timer_handle: TimerHandle,
    pub scheduled: Instant,
    pub fired_at: Instant,
}

pub fn sleep_precise(duration: Duration) -> Result<Duration, RealTimeError> {
    platform::sleep_precise(duration)
}

pub fn create_timer(
    duration: Duration,
    handler: impl FnOnce(TimerEvent) -> Result<(), ()> + Send + 'static,
) -> Result<TimerHandle, RealTimeError> {
    platform::create_timer(duration, handler)
}

impl TimerHandle {
    pub(crate) fn from_id(id: u64) -> Self {
        Self(id)
    }

    pub(crate) fn id(self) -> u64 {
        self.0
    }

    pub fn cancel(self) -> Result<(), RealTimeError> {
        platform::timer_operation(self, platform::Operation::Cancel)
    }

    pub fn wait(self) -> Result<(), RealTimeError> {
        platform::timer_operation(self, platform::Operation::Wait)
    }

    pub fn release(self) -> Result<(), RealTimeError> {
        platform::timer_operation(self, platform::Operation::Release)
    }
}

#[cfg(reml_native_plugin_host)]
mod platform {
    use super::*;
    use crate::runtime::plugin_public_native::with_timer_api;
    use crate::time::{monotonic_clock_snapshot, ClockProvider};
    use reml_contracts::realtime_plugin as abi;
    use std::ffi::c_void;
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::sync::Arc;

    type Callback = Box<dyn FnOnce(TimerEvent) -> Result<(), ()> + Send>;

    pub(super) fn sleep_precise(duration: Duration) -> Result<Duration, RealTimeError> {
        with_timer_api(|api, context| {
            let clock = host_clock()?;
            let mut elapsed = abi::TimeParts::default();
            check(unsafe { (api.sleep_precise)(context, clock, parts(duration), &mut elapsed) })?;
            Duration::try_from_parts(elapsed.seconds, elapsed.nanos)
                .map_err(|_| RealTimeError::ClockFailed)
        })
        .map_err(|_| RealTimeError::Unsupported)?
    }

    pub(super) fn create_timer(
        duration: Duration,
        handler: impl FnOnce(TimerEvent) -> Result<(), ()> + Send + 'static,
    ) -> Result<TimerHandle, RealTimeError> {
        with_timer_api(|api, context| {
            let clock = host_clock()?;
            let handler: Callback = Box::new(handler);
            let handler = abi::Handler {
                context: Box::into_raw(Box::new(Some(handler))).cast(),
                call: call_handler,
                release: release_handler,
            };
            let mut id = 0;
            check(unsafe {
                (api.create_timer)(context, clock, parts(duration), handler, &mut id)
            })?;
            if id == 0 {
                return Err(RealTimeError::WorkerFailed);
            }
            Ok(TimerHandle(id))
        })
        .map_err(|_| RealTimeError::Unsupported)?
    }

    pub(super) fn timer_operation(
        timer: TimerHandle,
        operation: Operation,
    ) -> Result<(), RealTimeError> {
        with_timer_api(|api, context| {
            let call = match operation {
                Operation::Cancel => api.cancel_timer,
                Operation::Wait => api.wait_timer,
                Operation::Release => api.release_timer,
            };
            check(unsafe { call(context, timer.0) })
        })
        .map_err(|_| RealTimeError::Unsupported)?
    }

    fn parts(duration: Duration) -> abi::TimeParts {
        abi::TimeParts {
            seconds: duration.seconds(),
            nanos: duration.nanos(),
        }
    }

    fn host_clock() -> Result<abi::Clock, RealTimeError> {
        let (clock, _) = monotonic_clock_snapshot().map_err(|_| RealTimeError::ClockFailed)?;
        Ok(abi::Clock {
            context: Box::into_raw(Box::new(clock)).cast(),
            instant_now: clock_now,
            sleep_until: clock_sleep,
            release: release_clock,
        })
    }

    unsafe extern "C" fn clock_now(context: *mut c_void, output: *mut abi::TimeParts) -> u32 {
        let provider = unsafe { &*context.cast::<Arc<dyn ClockProvider>>() };
        let Ok(Ok(now)) = catch_unwind(AssertUnwindSafe(|| provider.instant_now())) else {
            return abi::CLOCK_FAILED;
        };
        unsafe {
            output.write(abi::TimeParts {
                seconds: now.seconds(),
                nanos: now.nanos(),
            })
        };
        abi::OK
    }

    unsafe extern "C" fn clock_sleep(context: *mut c_void, deadline: abi::TimeParts) -> u32 {
        let provider = unsafe { &*context.cast::<Arc<dyn ClockProvider>>() };
        let Ok(deadline) = Instant::try_from_parts(deadline.seconds, deadline.nanos) else {
            return abi::CLOCK_FAILED;
        };
        match catch_unwind(AssertUnwindSafe(|| provider.sleep_until(deadline))) {
            Ok(Ok(())) => abi::OK,
            _ => abi::CLOCK_FAILED,
        }
    }

    unsafe extern "C" fn release_clock(context: *mut c_void) {
        let owned = unsafe { Box::from_raw(context.cast::<Arc<dyn ClockProvider>>()) };
        let _ = catch_unwind(AssertUnwindSafe(|| drop(owned)));
    }

    unsafe extern "C" fn call_handler(context: *mut c_void, event: *const abi::TimerEvent) -> u32 {
        let owner = unsafe { &mut *context.cast::<Option<Callback>>() };
        let event = unsafe { &*event };
        let Some(callback) = owner.take() else {
            return abi::HANDLER_FAILED;
        };
        let result = catch_unwind(AssertUnwindSafe(|| {
            let scheduled = Instant::try_from_parts(event.scheduled.seconds, event.scheduled.nanos)
                .map_err(|_| ())?;
            let fired_at = Instant::try_from_parts(event.fired_at.seconds, event.fired_at.nanos)
                .map_err(|_| ())?;
            callback(TimerEvent {
                timer_handle: TimerHandle(event.timer_handle),
                scheduled,
                fired_at,
            })
        }));
        match result {
            Ok(Ok(())) => abi::OK,
            _ => abi::HANDLER_FAILED,
        }
    }

    unsafe extern "C" fn release_handler(context: *mut c_void) {
        let owned = unsafe { Box::from_raw(context.cast::<Option<Callback>>()) };
        let _ = catch_unwind(AssertUnwindSafe(|| drop(owned)));
    }

    fn check(status: u32) -> Result<(), RealTimeError> {
        match status {
            abi::OK => Ok(()),
            abi::INVALID_DURATION => Err(RealTimeError::TimerOverflow),
            abi::CLOCK_FAILED => Err(RealTimeError::ClockFailed),
            abi::WORKER_FAILED => Err(RealTimeError::WorkerFailed),
            abi::HANDLER_FAILED => Err(RealTimeError::HandlerFailed),
            abi::SELF_WAIT => Err(RealTimeError::SelfWait),
            abi::UNKNOWN_TIMER => Err(RealTimeError::UnknownTimer),
            _ => Err(RealTimeError::Unsupported),
        }
    }

    pub(super) enum Operation {
        Cancel,
        Wait,
        Release,
    }
}

#[cfg(not(reml_native_plugin_host))]
mod platform {
    use super::*;

    pub(super) fn sleep_precise(_: Duration) -> Result<Duration, RealTimeError> {
        Err(RealTimeError::Unsupported)
    }

    pub(super) fn create_timer(
        _: Duration,
        _: impl FnOnce(TimerEvent) -> Result<(), ()> + Send + 'static,
    ) -> Result<TimerHandle, RealTimeError> {
        Err(RealTimeError::Unsupported)
    }

    pub(super) fn timer_operation(_: TimerHandle, _: Operation) -> Result<(), RealTimeError> {
        Err(RealTimeError::Unsupported)
    }

    pub(super) enum Operation {
        Cancel,
        Wait,
        Release,
    }
}
