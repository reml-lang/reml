//! 署名対象の `core.realtime` が提供するタイマーとホスト時計の接続。

use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::{Arc, Mutex, MutexGuard};

use reml_contracts::{native_plugin, realtime_plugin as abi};

use crate::time::{ClockProvider, Duration, Instant, TimeError, TimeResult, Timestamp};

use super::realtime_provider::{
    scheduler::{with_scheduler, SchedulerError, SchedulingPolicy, ScopeError},
    sleep_with, TimerError, TimerHandle,
};

fn scheduler_status(error: SchedulerError) -> abi::SchedulerStatus {
    let (kind, os_error) = match error {
        SchedulerError::Unsupported => (abi::SCHED_UNSUPPORTED, 0),
        SchedulerError::PermissionDenied => (abi::SCHED_PERMISSION_DENIED, 0),
        SchedulerError::InvalidPriority => (abi::SCHED_INVALID_POLICY, 0),
        SchedulerError::System(code) => (abi::SCHED_SYSTEM_FAILED, code),
    };
    abi::SchedulerStatus { kind, os_error }
}

unsafe extern "C" fn schedule(
    policy: u32,
    priority: i32,
    context: *mut c_void,
    body: unsafe extern "C" fn(*mut c_void),
) -> abi::SchedulerOutcome {
    let mut outcome = abi::SchedulerOutcome::default();
    let policy = match policy {
        abi::SCHED_NORMAL => SchedulingPolicy::Normal,
        abi::SCHED_FIFO => SchedulingPolicy::Fifo,
        abi::SCHED_ROUND_ROBIN => SchedulingPolicy::RoundRobin,
        _ => {
            outcome.setup.kind = abi::SCHED_INVALID_POLICY;
            return outcome;
        }
    };
    match with_scheduler(policy, priority, || {
        unsafe { body(context) };
        Ok::<(), std::convert::Infallible>(())
    }) {
        Ok(()) => {}
        Err(ScopeError::Setup(error)) => outcome.setup = scheduler_status(error),
        Err(ScopeError::Restore(error)) => outcome.restore = scheduler_status(error),
        Err(ScopeError::Body(never) | ScopeError::BodyAndRestore { body: never, .. }) => {
            match never {}
        }
        Err(ScopeError::Panicked { restore, .. }) => {
            outcome.setup.kind = abi::SCHED_SYSTEM_FAILED;
            if let Some(error) = restore {
                outcome.restore = scheduler_status(error);
            }
        }
    }
    outcome
}

#[no_mangle]
extern "C" fn reml_realtime_scheduler_api_v1() -> *const abi::SchedulerApiV1 {
    static API: abi::SchedulerApiV1 = abi::SchedulerApiV1 {
        with_scheduler: schedule,
    };
    &API
}

#[derive(Default)]
struct Timers(Mutex<HashMap<u64, TimerHandle>>);

impl Timers {
    fn lock(&self) -> MutexGuard<'_, HashMap<u64, TimerHandle>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    unsafe fn from_context<'a>(context: *mut c_void) -> Option<&'a Self> {
        unsafe { context.cast::<Self>().as_ref() }
    }
}

struct HostClock(abi::Clock);

// ABIの時計は、待機スレッド間で共有できるホストのスナップショットである。
unsafe impl Send for HostClock {}
unsafe impl Sync for HostClock {}

impl ClockProvider for HostClock {
    fn now(&self) -> TimeResult<Timestamp> {
        Err(TimeError::system_clock_unavailable(
            "精密タイマーには単調時計が必要です",
        ))
    }

    fn instant_now(&self) -> TimeResult<Instant> {
        let mut time = abi::TimeParts::default();
        if unsafe { (self.0.instant_now)(self.0.context, &mut time) } != abi::OK {
            return Err(TimeError::system_clock_unavailable(
                "ホストの単調時計を読み取れません",
            ));
        }
        Instant::try_from_parts(time.seconds, time.nanos)
    }

    fn sleep_until(&self, deadline: Instant) -> TimeResult<()> {
        if unsafe { (self.0.sleep_until)(self.0.context, instant_parts(deadline)) } != abi::OK {
            return Err(TimeError::system_clock_unavailable(
                "ホストの単調時計で待機できません",
            ));
        }
        Ok(())
    }
}

impl Drop for HostClock {
    fn drop(&mut self) {
        unsafe { (self.0.release)(self.0.context) };
    }
}

struct HostHandler(abi::Handler);

// ABIのハンドラーは一度だけ呼ばれ、所有権を移したスレッドから解放できる。
unsafe impl Send for HostHandler {}

impl HostHandler {
    fn call(self, event: abi::TimerEvent) -> Result<(), TimerError> {
        match unsafe { (self.0.call)(self.0.context, &event) } {
            abi::OK => Ok(()),
            _ => Err(TimerError::HandlerPanicked),
        }
    }
}

impl Drop for HostHandler {
    fn drop(&mut self) {
        unsafe { (self.0.release)(self.0.context) };
    }
}

fn instant_parts(instant: Instant) -> abi::TimeParts {
    abi::TimeParts {
        seconds: instant.seconds(),
        nanos: instant.nanos(),
    }
}

fn duration(parts: abi::TimeParts) -> Result<Duration, TimerError> {
    Duration::try_from_parts(parts.seconds, parts.nanos).map_err(|_| TimerError::InvalidDuration)
}

fn status(result: Result<(), TimerError>) -> u32 {
    match result {
        Ok(()) => abi::OK,
        Err(TimerError::InvalidDuration) => abi::INVALID_DURATION,
        Err(TimerError::Clock(_)) => abi::CLOCK_FAILED,
        Err(TimerError::WorkerStart(_)) => abi::WORKER_FAILED,
        Err(TimerError::HandlerPanicked) => abi::HANDLER_FAILED,
        Err(TimerError::SelfWait) => abi::SELF_WAIT,
    }
}

unsafe extern "C" fn sleep_precise(
    context: *mut c_void,
    clock: abi::Clock,
    wait: abi::TimeParts,
    elapsed: *mut abi::TimeParts,
) -> u32 {
    let clock = HostClock(clock);
    let Some(elapsed) = (unsafe { elapsed.as_mut() }) else {
        return abi::UNAVAILABLE;
    };
    if context.is_null() {
        return abi::UNAVAILABLE;
    }
    status((|| {
        let actual = sleep_with(&clock, clock.instant_now()?, duration(wait)?)?;
        *elapsed = abi::TimeParts {
            seconds: actual.seconds(),
            nanos: actual.nanos(),
        };
        Ok(())
    })())
}

unsafe extern "C" fn create_timer(
    context: *mut c_void,
    clock: abi::Clock,
    wait: abi::TimeParts,
    handler: abi::Handler,
    handle: *mut u64,
) -> u32 {
    let clock = Arc::new(HostClock(clock));
    let handler = HostHandler(handler);
    let Some(timers) = (unsafe { Timers::from_context(context) }) else {
        return abi::UNAVAILABLE;
    };
    let Some(handle) = (unsafe { handle.as_mut() }) else {
        return abi::UNAVAILABLE;
    };
    status((|| {
        let start = clock.instant_now()?;
        TimerHandle::start(
            clock,
            start,
            duration(wait)?,
            |timer| {
                *handle = timer.id().get();
                timers.lock().insert(*handle, timer.clone());
            },
            move |event| {
                handler.call(abi::TimerEvent {
                    timer_handle: event.timer.id().get(),
                    scheduled: instant_parts(event.scheduled),
                    fired_at: instant_parts(event.fired_at),
                })
            },
        )?;
        Ok(())
    })())
}

fn timer_operation(
    context: *mut c_void,
    handle: u64,
    action: impl FnOnce(&Timers, TimerHandle) -> u32,
) -> u32 {
    let Some(timers) = (unsafe { Timers::from_context(context) }) else {
        return abi::UNAVAILABLE;
    };
    let timer = timers.lock().get(&handle).cloned();
    timer.map_or(abi::UNKNOWN_TIMER, |timer| action(timers, timer))
}

unsafe extern "C" fn cancel_timer(context: *mut c_void, handle: u64) -> u32 {
    timer_operation(context, handle, |_, timer| {
        timer.cancel();
        abi::OK
    })
}

unsafe extern "C" fn wait_timer(context: *mut c_void, handle: u64) -> u32 {
    timer_operation(context, handle, |_, timer| status(timer.wait()))
}

unsafe extern "C" fn release_timer(context: *mut c_void, handle: u64) -> u32 {
    timer_operation(context, handle, |timers, timer| {
        timer.cancel();
        let result = timer.wait();
        if result != Err(TimerError::SelfWait) {
            timers.lock().remove(&handle);
        }
        status(result)
    })
}

#[no_mangle]
extern "C" fn reml_realtime_timer_api_v1() -> *const abi::TimerApiV1 {
    static API: abi::TimerApiV1 = abi::TimerApiV1 {
        sleep_precise,
        create_timer,
        cancel_timer,
        wait_timer,
        release_timer,
    };
    &API
}

#[no_mangle]
unsafe extern "C" fn reml_native_plugin_open_v1(context: *mut *mut c_void) -> u32 {
    let Some(context) = (unsafe { context.as_mut() }) else {
        return native_plugin::STATUS_FAILED;
    };
    *context = Box::into_raw(Box::new(Timers::default())).cast();
    native_plugin::STATUS_OK
}

#[no_mangle]
unsafe extern "C" fn reml_native_plugin_invoke_v1(
    context: *mut c_void,
    entrypoint: *const u8,
    entrypoint_len: usize,
    _input: *const u8,
    input_len: usize,
    output: *mut u8,
    output_len: usize,
    written: *mut usize,
) -> u32 {
    if context.is_null() || entrypoint.is_null() || written.is_null() || input_len != 0 {
        return native_plugin::STATUS_FAILED;
    }
    let name = unsafe { std::slice::from_raw_parts(entrypoint, entrypoint_len) };
    if name != abi::RESOLUTION_ENTRYPOINT.as_bytes() {
        return native_plugin::STATUS_FAILED;
    }
    if output_len < size_of::<u64>() || output.is_null() {
        return native_plugin::STATUS_RESPONSE_TOO_LARGE;
    }
    let Some(nanos) = clock_resolution() else {
        return native_plugin::STATUS_FAILED;
    };
    unsafe {
        output.copy_from_nonoverlapping(nanos.to_le_bytes().as_ptr(), size_of::<u64>());
        written.write(size_of::<u64>());
    }
    native_plugin::STATUS_OK
}

#[cfg(unix)]
fn clock_resolution() -> Option<u64> {
    #[cfg(target_os = "macos")]
    let clock = libc::CLOCK_UPTIME_RAW;
    #[cfg(target_os = "linux")]
    let clock = libc::CLOCK_MONOTONIC;
    let mut resolution = std::mem::MaybeUninit::<libc::timespec>::uninit();
    if unsafe { libc::clock_getres(clock, resolution.as_mut_ptr()) } != 0 {
        return None;
    }
    let resolution = unsafe { resolution.assume_init() };
    u64::try_from(i128::from(resolution.tv_sec) * 1_000_000_000 + i128::from(resolution.tv_nsec))
        .ok()
}

#[cfg(windows)]
fn clock_resolution() -> Option<u64> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn QueryPerformanceFrequency(frequency: *mut i64) -> i32;
    }

    let mut frequency = 0;
    if unsafe { QueryPerformanceFrequency(&mut frequency) } == 0 || frequency <= 0 {
        return None;
    }
    // 公開値はナノ秒の整数なので、カウンター1ティックを切り上げる。
    Some(1_000_000_000_u64.div_ceil(frequency as u64))
}

#[no_mangle]
unsafe extern "C" fn reml_native_plugin_close_v1(context: *mut c_void) -> u32 {
    if context.is_null() {
        return native_plugin::STATUS_FAILED;
    }
    let timers = unsafe { Box::from_raw(context.cast::<Timers>()) };
    let active = std::mem::take(&mut *timers.lock());
    for timer in active.values() {
        timer.cancel();
    }
    let mut success = true;
    for timer in active.into_values() {
        success &= timer.wait().is_ok();
    }
    if success {
        native_plugin::STATUS_OK
    } else {
        native_plugin::STATUS_FAILED
    }
}
