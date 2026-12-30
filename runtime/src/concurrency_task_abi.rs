//! Ownership graph, state transitions, and native integration for tasks, futures, and scopes.
use super::{
    config_i64_from_value, dec_ref, inc_ref, p50_cancellation_owner, p50_cancellation_requested,
    p50_foreign_payload, p50_receive_error, p50_sync_deadline_error, reml_adt_payload,
    reml_foreign_owner_new, reml_get_type_tag, reml_is_ctor_tag, reml_result_ok_payload,
    reml_tuple_from, reml_unbox_i64, REML_TAG_ADT, REML_TAG_CLOSURE, REML_TAG_INT, REML_TAG_LIST,
    REML_TAG_STRING, RESULT_TAG_ERR,
};
use crate::reml_box_i64;
use once_cell::sync::Lazy;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ffi::c_void,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, Once,
    },
    time::{Duration as StdDuration, Instant},
};

#[cfg(all(test, not(feature = "metrics")))]
use std::ffi::c_char;
const P50_FUTURE_MAGIC: u64 = 0x5245_4d4c_4655_5452;
const P50_TASK_MAGIC: u64 = 0x5245_4d4c_5441_534b;
const P50_TASK_SCOPE_MAGIC: u64 = 0x5245_4d4c_5343_4f50;
const P50_RESTART_STRATEGY_MAGIC: u64 = 0x5245_4d4c_5253_5452;
const P50_SCHEDULER_MAGIC: u64 = 0x5245_4d4c_5343_4844;
extern "C" {
    fn reml_native_task_call_payload_v1(closure: *mut c_void) -> *mut c_void;
    fn reml_native_task_call_with_args_v1(
        closure: *mut c_void,
        argc: i64,
        args: *mut *mut c_void,
    ) -> *mut c_void;
    fn reml_native_task_run_ready_v1(
        future: *mut c_void,
        poll: unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> i32,
        output: *mut *mut c_void,
    ) -> i32;
    fn reml_native_future_set_poller_v1(
        poller: unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> std::ffi::c_int,
    );
    fn reml_native_task_request_cancel_v1(task: *mut c_void, reason: *mut c_void);
    fn reml_native_task_join_result_v1(task: *mut c_void) -> *mut c_void;
    fn reml_native_task_workers_enabled_v1() -> bool;
    fn reml_native_task_spawn_v1(future: *mut c_void, scope_id: u64) -> *mut c_void;
    fn reml_native_task_scope_cancel_members_v1(scope_id: u64);
    fn reml_native_task_scope_join_members_v1(scope_id: u64) -> *mut c_void;
    fn reml_native_task_start_select_candidate_v1(future: *mut c_void) -> *mut c_void;
    fn reml_native_task_release_select_candidate_v1(task: *mut c_void);
    fn reml_native_task_is_select_candidate_v1() -> bool;
    fn reml_native_async_error_to_structural_v1(result: *mut c_void) -> *mut c_void;
    fn reml_native_task_race_poll_v3(
        handles: *const *mut c_void,
        count: usize,
        ready_rust_index: usize,
        successful_rust_index: usize,
        prefer_success: bool,
        cancelled: bool,
        wait: bool,
        take_winner: bool,
        winner: *mut usize,
        result: *mut *mut c_void,
    ) -> i32;
    fn reml_native_task_cancel_requested_v1() -> bool;
    fn reml_native_task_race_cancel_remaining_v1(
        handles: *const *mut c_void,
        count: usize,
        timeout_ns: u64,
    ) -> bool;
    fn reml_native_task_note_race_cleanup_incomplete_v1();
    fn reml_take_ctor_payload_Ok(result: *mut c_void) -> *mut c_void;
    fn reml_option_some(value: *mut c_void) -> *mut c_void;
    fn reml_std_concurrency_task_scope_snapshot(
        scope_id: u64,
        total: *mut i64,
        completed: *mut i64,
        pending: *mut i64,
    ) -> i32;
}
#[cfg(all(test, not(feature = "metrics")))]
extern "C" {
    fn reml_std_concurrency_task_scope_begin(origin: *const c_char) -> u64;
    fn reml_std_concurrency_task_scope_end(scope_id: u64);
}

struct RuntimeP50Task {
    magic: u64,
    outcome: Mutex<RuntimeP50TaskOutcome>,
    cancelled: Arc<AtomicBool>,
    joined: AtomicBool,
    restart_strategy: Option<usize>,
    scheduler: Option<usize>,
}

#[derive(Clone, Copy)]
enum RuntimeP50TaskOutcome {
    Unavailable,
    Ready(usize),
    Failed(usize),
}

impl RuntimeP50TaskOutcome {
    fn release(self) {
        if let Self::Ready(value) | Self::Failed(value) = self {
            unsafe { dec_ref(value as *mut c_void) };
        }
    }
}

#[allow(dead_code)] // The Ready producer is for Rust ABI tests of mapped and timeout owners.
enum RuntimeP50FutureSource {
    Ready(usize),
    Sleep {
        duration: StdDuration,
    },
    Map {
        future: usize,
        mapper: usize,
    },
    Timeout {
        future: usize,
        duration: StdDuration,
    },
    Select {
        futures: usize,
        cleanup_timeout: Result<Option<StdDuration>, ()>,
    },
    ActorRequest(crate::actor_system_abi::ActorRequest),
}

struct RuntimeP50Future {
    magic: u64,
    source: Mutex<Option<RuntimeP50FutureSource>>,
}

struct RuntimeP50TaskScope {
    magic: u64,
    cancelled: Arc<AtomicBool>,
    closed: AtomicBool,
    children: Mutex<Vec<usize>>,
}

struct RuntimeP50RestartStrategy {
    magic: u64,
    max_restarts: i64,
    within: StdDuration,
}

struct RuntimeP50Scheduler {
    magic: u64,
    active: AtomicBool,
}

enum P50TaskScopeRef {
    Owned(&'static RuntimeP50TaskScope),
    Registered(Arc<RuntimeP50TaskScope>),
}

impl Drop for RuntimeP50Task {
    fn drop(&mut self) {
        self.outcome
            .get_mut()
            .unwrap_or_else(|error| error.into_inner())
            .release();
        for value in [self.restart_strategy, self.scheduler]
            .into_iter()
            .flatten()
        {
            unsafe { dec_ref(value as *mut c_void) };
        }
    }
}

impl Drop for RuntimeP50Future {
    fn drop(&mut self) {
        let Some(source) = self
            .source
            .get_mut()
            .expect("P50 future mutex poisoned")
            .take()
        else {
            return;
        };
        match source {
            RuntimeP50FutureSource::Ready(value) => unsafe { dec_ref(value as *mut c_void) },
            RuntimeP50FutureSource::Sleep { .. } => {}
            RuntimeP50FutureSource::Map { future, mapper } => unsafe {
                dec_ref(future as *mut c_void);
                dec_ref(mapper as *mut c_void);
            },
            RuntimeP50FutureSource::Timeout { future, .. } => unsafe {
                dec_ref(future as *mut c_void);
            },
            RuntimeP50FutureSource::Select { futures, .. } => unsafe {
                dec_ref(futures as *mut c_void);
            },
            RuntimeP50FutureSource::ActorRequest(_) => {}
        }
    }
}

impl Drop for RuntimeP50TaskScope {
    fn drop(&mut self) {
        for task in self
            .children
            .get_mut()
            .expect("P50 task scope mutex poisoned")
            .drain(..)
        {
            unsafe { dec_ref(task as *mut c_void) };
        }
    }
}

impl P50TaskScopeRef {
    fn registry_id(&self) -> Option<i64> {
        match self {
            Self::Owned(_) => None,
            Self::Registered(scope) => P50_TASK_SCOPES
                .lock()
                .expect("P50 task scope registry mutex poisoned")
                .iter()
                .find_map(|(id, candidate)| Arc::ptr_eq(scope, candidate).then_some(*id)),
        }
    }

    fn close_registry_entry(&self) {
        let Some(scope_id) = self.registry_id() else {
            return;
        };
        P50_TASK_SCOPES
            .lock()
            .expect("P50 task scope registry mutex poisoned")
            .remove(&scope_id);
        P50_CLOSED_TASK_SCOPES
            .lock()
            .expect("P50 task scope tombstone mutex poisoned")
            .insert(scope_id);
    }
}

impl std::ops::Deref for P50TaskScopeRef {
    type Target = RuntimeP50TaskScope;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Owned(scope) => scope,
            Self::Registered(scope) => scope,
        }
    }
}

static P50_TASK_SCOPES: Lazy<Mutex<HashMap<i64, Arc<RuntimeP50TaskScope>>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

static P50_CLOSED_TASK_SCOPES: Lazy<Mutex<HashSet<i64>>> = Lazy::new(|| Mutex::new(HashSet::new()));

extern "C" fn release_p50_future(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeP50Future) });
    }
}

extern "C" fn release_p50_task(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeP50Task) });
    }
}

#[cfg(all(test, not(feature = "metrics")))]
extern "C" fn release_p50_task_scope(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeP50TaskScope) });
    }
}

extern "C" fn release_p50_restart_strategy(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeP50RestartStrategy) });
    }
}

#[cfg(all(test, not(feature = "metrics")))]
extern "C" fn release_p50_scheduler(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeP50Scheduler) });
    }
}

fn p50_task_from_value(value: *mut c_void) -> Option<&'static RuntimeP50Task> {
    let payload = p50_foreign_payload(value)? as *mut RuntimeP50Task;
    (unsafe { (*payload).magic } == P50_TASK_MAGIC).then(|| unsafe { &*payload })
}

fn p50_future_from_value(value: *mut c_void) -> Option<&'static RuntimeP50Future> {
    let payload = p50_foreign_payload(value)? as *mut RuntimeP50Future;
    (unsafe { (*payload).magic } == P50_FUTURE_MAGIC).then(|| unsafe { &*payload })
}

fn is_closure_future(value: *mut c_void) -> bool {
    !value.is_null() && unsafe { reml_get_type_tag(value) } == REML_TAG_CLOSURE
}

fn is_future(value: *mut c_void) -> bool {
    is_closure_future(value) || p50_future_from_value(value).is_some()
}

pub(super) fn p50_future_take_ready(value: *mut c_void) -> Option<*mut c_void> {
    if is_closure_future(value) {
        return Some(unsafe { reml_native_task_call_payload_v1(value) });
    }
    let future = p50_future_from_value(value)?;
    let source = future
        .source
        .lock()
        .expect("P50 future mutex poisoned")
        .take()?;
    match source {
        RuntimeP50FutureSource::Ready(value) => Some(value as *mut c_void),
        RuntimeP50FutureSource::Sleep { duration } => {
            wait_for_future_timer(duration);
            Some(std::ptr::null_mut())
        }
        RuntimeP50FutureSource::Map { future, mapper } => mapped_future_ready(future, mapper),
        RuntimeP50FutureSource::Timeout { future, duration } => {
            timed_future_ready(future, duration)
        }
        RuntimeP50FutureSource::Select {
            futures,
            cleanup_timeout,
        } => {
            let list = futures as *mut c_void;
            let mut result = select_future_list(list, cleanup_timeout);
            unsafe { dec_ref(list) };
            if unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) } {
                result = unsafe { reml_native_async_error_to_structural_v1(result) };
            }
            Some(result)
        }
        RuntimeP50FutureSource::ActorRequest(request) => Some(request.run()),
    }
}

/// 標準Futureの完了値を1つ取り出す。0は対象外、1は成功、-1は回収済み。
unsafe extern "C" fn take_standard_future(
    future: *mut c_void,
    output: *mut *mut c_void,
) -> std::ffi::c_int {
    if output.is_null() || p50_future_from_value(future).is_none() {
        return 0;
    }
    let Some(value) = p50_future_take_ready(future) else {
        return -1;
    };
    unsafe { output.write(value) };
    1
}

fn new_standard_future(source: RuntimeP50FutureSource) -> *mut c_void {
    static REGISTER: Once = Once::new();
    REGISTER.call_once(|| unsafe { reml_native_future_set_poller_v1(take_standard_future) });
    let payload = Box::into_raw(Box::new(RuntimeP50Future {
        magic: P50_FUTURE_MAGIC,
        source: Mutex::new(Some(source)),
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_future as *mut c_void) }
}

fn p50_task_scope_from_value(value: *mut c_void) -> Option<P50TaskScopeRef> {
    if !value.is_null() && unsafe { reml_get_type_tag(value) } == REML_TAG_INT {
        let scope_id = unsafe { reml_unbox_i64(value) };
        return registered_task_scope(scope_id);
    }
    let payload = p50_foreign_payload(value)? as *mut RuntimeP50TaskScope;
    (unsafe { (*payload).magic } == P50_TASK_SCOPE_MAGIC)
        .then(|| P50TaskScopeRef::Owned(unsafe { &*payload }))
}

fn p50_restart_strategy_from_value(
    value: *mut c_void,
) -> Option<&'static RuntimeP50RestartStrategy> {
    let payload = p50_foreign_payload(value)? as *mut RuntimeP50RestartStrategy;
    (unsafe { (*payload).magic } == P50_RESTART_STRATEGY_MAGIC).then(|| unsafe { &*payload })
}

fn p50_scheduler_from_value(value: *mut c_void) -> Option<&'static RuntimeP50Scheduler> {
    let payload = p50_foreign_payload(value)? as *mut RuntimeP50Scheduler;
    (unsafe { (*payload).magic } == P50_SCHEDULER_MAGIC).then(|| unsafe { &*payload })
}

#[cfg(all(test, not(feature = "metrics")))]
pub(super) fn p50_task_owner(result: *mut c_void, ready: bool) -> *mut c_void {
    let outcome = if ready {
        RuntimeP50TaskOutcome::Ready(result as usize)
    } else {
        RuntimeP50TaskOutcome::Unavailable
    };
    if ready {
        unsafe { inc_ref(result) };
    }
    p50_task_owner_with_supervision(outcome, None, None)
}

fn p50_task_owner_with_supervision(
    outcome: RuntimeP50TaskOutcome,
    restart_strategy: Option<*mut c_void>,
    scheduler: Option<*mut c_void>,
) -> *mut c_void {
    for value in [restart_strategy, scheduler].into_iter().flatten() {
        unsafe { inc_ref(value) };
    }
    let payload = Box::into_raw(Box::new(RuntimeP50Task {
        magic: P50_TASK_MAGIC,
        outcome: Mutex::new(outcome),
        cancelled: Arc::new(AtomicBool::new(false)),
        joined: AtomicBool::new(false),
        restart_strategy: restart_strategy.map(|value| value as usize),
        scheduler: scheduler.map(|value| value as usize),
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_task as *mut c_void) }
}

pub(super) fn p50_future_ready_owner(value: *mut c_void) -> *mut c_void {
    unsafe { inc_ref(value) };
    new_standard_future(RuntimeP50FutureSource::Ready(value as usize))
}

pub(super) fn p50_actor_request_future(
    request: crate::actor_system_abi::ActorRequest,
) -> *mut c_void {
    new_standard_future(RuntimeP50FutureSource::ActorRequest(request))
}

#[cfg(all(test, not(feature = "metrics")))]
pub(super) fn p50_task_scope_owner() -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeP50TaskScope {
        magic: P50_TASK_SCOPE_MAGIC,
        cancelled: Arc::new(AtomicBool::new(false)),
        closed: AtomicBool::new(false),
        children: Mutex::new(Vec::new()),
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_task_scope as *mut c_void) }
}

fn p50_restart_strategy_owner(max_restarts: i64, within: StdDuration) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeP50RestartStrategy {
        magic: P50_RESTART_STRATEGY_MAGIC,
        max_restarts,
        within,
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_restart_strategy as *mut c_void) }
}

#[cfg(all(test, not(feature = "metrics")))]
pub(super) fn p50_scheduler_owner() -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeP50Scheduler {
        magic: P50_SCHEDULER_MAGIC,
        active: AtomicBool::new(true),
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_scheduler as *mut c_void) }
}

fn p50_task_duration(value: *mut c_void) -> Option<StdDuration> {
    if let Ok(duration) = unsafe { crate::time::carrier::duration_from_record(value) } {
        return Some(StdDuration::new(
            u64::try_from(duration.seconds()).ok()?,
            u32::try_from(duration.nanos()).ok()?,
        ));
    }
    let millis = unsafe { config_i64_from_value(value) }.ok()?;
    Some(StdDuration::from_millis(u64::try_from(millis).ok()?))
}

fn wait_for_future_timer(duration: StdDuration) {
    if !unsafe { reml_native_task_is_select_candidate_v1() } {
        std::thread::sleep(duration);
        return;
    }
    let started = Instant::now();
    loop {
        let remaining = duration.saturating_sub(started.elapsed());
        if remaining.is_zero() || unsafe { reml_native_task_cancel_requested_v1() } {
            return;
        }
        std::thread::sleep(remaining.min(StdDuration::from_millis(2)));
    }
}

fn p50_spawn_ready_task(
    future: *mut c_void,
    restart_strategy: Option<*mut c_void>,
    scheduler: Option<*mut c_void>,
) -> Option<*mut c_void> {
    unsafe extern "C" fn poll(future: *mut c_void, output: *mut *mut c_void) -> i32 {
        match p50_future_take_ready(future) {
            Some(value) => {
                unsafe { output.write(value) };
                1
            }
            None => 0,
        }
    }
    let mut result = std::ptr::null_mut();
    let outcome = match unsafe { reml_native_task_run_ready_v1(future, poll, &mut result) } {
        1 => RuntimeP50TaskOutcome::Ready(result as usize),
        -1 => RuntimeP50TaskOutcome::Failed(result as usize),
        _ => return None,
    };
    Some(p50_task_owner_with_supervision(
        outcome,
        restart_strategy,
        scheduler,
    ))
}

fn p50_option_string_is_valid(value: *mut c_void) -> bool {
    if value.is_null() {
        return true;
    }
    if unsafe { reml_get_type_tag(value) } != REML_TAG_ADT {
        return false;
    }
    if unsafe { reml_is_ctor_tag(value, 0) } {
        return true;
    }
    (unsafe { reml_is_ctor_tag(value, 1) }) && {
        let payload = unsafe { reml_adt_payload(value) };
        !payload.is_null() && unsafe { reml_get_type_tag(payload) } == REML_TAG_STRING
    }
}

/// Finishing a native `with_task_scope` frame brings the Rust child graph for the same scope ID
/// to a terminal state and releases the registry owner exactly once.
#[export_name = "reml_std_concurrency_task_scope_finish_registered"]
pub unsafe extern "C" fn reml_std_concurrency_task_scope_finish_registered(
    scope_id: i64,
    cancelled: i32,
    error_out: *mut *mut c_void,
) -> i32 {
    if scope_id <= 0 {
        return 0;
    }
    let Some(scope) = P50_TASK_SCOPES
        .lock()
        .expect("P50 task scope registry mutex poisoned")
        .remove(&scope_id)
    else {
        return 0;
    };
    scope.closed.store(true, Ordering::Release);
    let children = scope
        .children
        .lock()
        .expect("P50 task scope mutex poisoned")
        .clone();
    let failure = finish_registered_children(&scope.cancelled, &children, cancelled != 0);
    P50_CLOSED_TASK_SCOPES
        .lock()
        .expect("P50 task scope tombstone mutex poisoned")
        .insert(scope_id);
    match failure {
        Ok(()) => 1,
        Err(error) => {
            if error_out.is_null() {
                unsafe { dec_ref(error) };
            } else {
                unsafe { *error_out = error };
            }
            -1
        }
    }
}

#[export_name = "reml_std_concurrency_task_future_map"]
pub extern "C" fn reml_std_concurrency_task_future_map(
    future: *mut c_void,
    mapper: *mut c_void,
) -> *mut c_void {
    if !is_future(future) || mapper.is_null() {
        return std::ptr::null_mut();
    }
    unsafe {
        inc_ref(future);
        inc_ref(mapper);
    }
    new_standard_future(RuntimeP50FutureSource::Map {
        future: future as usize,
        mapper: mapper as usize,
    })
}

#[export_name = "reml_std_concurrency_task_join_task"]
pub extern "C" fn reml_std_concurrency_task_join_task(task: *mut c_void) -> *mut c_void {
    let Some(task) = p50_task_from_value(task) else {
        let result = unsafe { reml_native_task_join_result_v1(task) };
        return if result.is_null() {
            unsafe { p50_receive_error(11, "invalid task owner") }
        } else {
            result
        };
    };
    take_p50_task_result(task)
        .unwrap_or_else(|| unsafe { p50_receive_error(11, "task was already joined") })
}

fn take_p50_task_result(task: &RuntimeP50Task) -> Option<*mut c_void> {
    if task.joined.swap(true, Ordering::AcqRel) {
        return None;
    }
    let outcome = std::mem::replace(
        &mut *task
            .outcome
            .lock()
            .unwrap_or_else(|error| error.into_inner()),
        RuntimeP50TaskOutcome::Unavailable,
    );
    if task.cancelled.load(Ordering::Acquire) {
        outcome.release();
        return Some(unsafe { p50_receive_error(1, "task is cancelled") });
    }
    Some(match outcome {
        RuntimeP50TaskOutcome::Ready(value) => unsafe {
            reml_result_ok_payload(value as *mut c_void)
        },
        RuntimeP50TaskOutcome::Failed(error) => error as *mut c_void,
        RuntimeP50TaskOutcome::Unavailable => unsafe { p50_receive_error(11, "task is not ready") },
    })
}

#[export_name = "reml_std_concurrency_task_restart_strategy_permanent"]
pub extern "C" fn reml_std_concurrency_task_restart_strategy_permanent(
    max_restarts: i64,
    within: *mut c_void,
) -> *mut c_void {
    let Some(within) = p50_task_duration(within) else {
        return unsafe { p50_receive_error(4, "restart window is not a Duration") };
    };
    if max_restarts < 0 || within.is_zero() {
        return unsafe {
            p50_receive_error(
                4,
                "restart strategy requires max_restarts >= 0 and within > 0",
            )
        };
    }
    let strategy = p50_restart_strategy_owner(max_restarts, within);
    unsafe { reml_result_ok_payload(strategy) }
}

#[export_name = "reml_std_concurrency_task_sleep_async"]
pub extern "C" fn reml_std_concurrency_task_sleep_async(duration: *mut c_void) -> *mut c_void {
    let Some(duration) = p50_task_duration(duration) else {
        return std::ptr::null_mut();
    };
    new_standard_future(RuntimeP50FutureSource::Sleep { duration })
}

#[export_name = "reml_std_concurrency_task_timeout"]
pub extern "C" fn reml_std_concurrency_task_timeout(
    future: *mut c_void,
    duration: *mut c_void,
) -> *mut c_void {
    let Some(duration) = p50_task_duration(duration) else {
        return std::ptr::null_mut();
    };
    if !is_future(future) {
        return std::ptr::null_mut();
    }
    unsafe { inc_ref(future) };
    new_standard_future(RuntimeP50FutureSource::Timeout {
        future: future as usize,
        duration,
    })
}

#[export_name = "reml_std_concurrency_task_spawn"]
pub extern "C" fn reml_std_concurrency_task_spawn(future: *mut c_void) -> *mut c_void {
    if is_future(future) && unsafe { reml_native_task_workers_enabled_v1() } {
        return unsafe { reml_native_task_spawn_v1(future, 0) };
    }
    p50_spawn_ready_task(future, None, None).unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_std_concurrency_task_spawn_supervised"]
pub extern "C" fn reml_std_concurrency_task_spawn_supervised(
    future: *mut c_void,
    strategy: *mut c_void,
    scheduler: *mut c_void,
) -> *mut c_void {
    let Some(strategy_state) = p50_restart_strategy_from_value(strategy) else {
        return unsafe { p50_receive_error(4, "invalid restart strategy") };
    };
    if strategy_state.max_restarts < 0 || strategy_state.within.is_zero() {
        return unsafe { p50_receive_error(4, "invalid restart strategy state") };
    }
    let Some(scheduler_state) = p50_scheduler_from_value(scheduler) else {
        return unsafe { p50_receive_error(11, "unknown scheduler handle") };
    };
    if !scheduler_state.active.load(Ordering::Acquire) {
        return unsafe { p50_receive_error(11, "stale scheduler handle") };
    }
    match p50_spawn_ready_task(future, Some(strategy), Some(scheduler)) {
        Some(task) => unsafe { reml_result_ok_payload(task) },
        None => unsafe { p50_receive_error(11, "supervised future is not ready") },
    }
}

#[export_name = "reml_std_concurrency_task_task_scope_spawn"]
pub extern "C" fn reml_std_concurrency_task_task_scope_spawn(
    scope: *mut c_void,
    future: *mut c_void,
) -> *mut c_void {
    let Some(scope_state) = p50_task_scope_from_value(scope) else {
        return std::ptr::null_mut();
    };
    if scope_state.cancelled.load(Ordering::Acquire) || scope_state.closed.load(Ordering::Acquire) {
        return std::ptr::null_mut();
    }
    if let Some(scope_id) = scope_state.registry_id() {
        if is_future(future) && unsafe { reml_native_task_workers_enabled_v1() } {
            return unsafe { reml_native_task_spawn_v1(future, scope_id as u64) };
        }
    }
    let task = p50_spawn_ready_task(future, None, None).unwrap_or_else(|| {
        p50_task_owner_with_supervision(RuntimeP50TaskOutcome::Unavailable, None, None)
    });
    unsafe { inc_ref(task) };
    scope_state
        .children
        .lock()
        .expect("P50 task scope mutex poisoned")
        .push(task as usize);
    task
}

#[export_name = "reml_std_concurrency_task_task_scope_join_all"]
pub extern "C" fn reml_std_concurrency_task_task_scope_join_all(scope: *mut c_void) -> *mut c_void {
    let Some(scope_state) = p50_task_scope_from_value(scope) else {
        return unsafe { p50_receive_error(11, "invalid task scope") };
    };
    let children = scope_state
        .children
        .lock()
        .expect("P50 task scope mutex poisoned");
    if let Err(error) = join_unjoined_children(&children) {
        return error;
    }
    drop(children);
    if let Some(scope_id) = scope_state.registry_id() {
        let failure = unsafe { reml_native_task_scope_join_members_v1(scope_id as u64) };
        if !failure.is_null() {
            return failure;
        }
    }
    scope_state.closed.store(true, Ordering::Release);
    scope_state.close_registry_entry();
    unsafe { reml_result_ok_payload(std::ptr::null_mut()) }
}

#[export_name = "reml_std_concurrency_task_task_scope_cancel_all"]
pub extern "C" fn reml_std_concurrency_task_task_scope_cancel_all(
    scope: *mut c_void,
    reason: *mut c_void,
) -> *mut c_void {
    let Some(scope_state) = p50_task_scope_from_value(scope) else {
        return unsafe { p50_receive_error(11, "invalid task scope") };
    };
    if !p50_option_string_is_valid(reason) {
        return unsafe { p50_receive_error(4, "task cancellation reason is not Option<Str>") };
    }
    scope_state.cancelled.store(true, Ordering::Release);
    scope_state.closed.store(true, Ordering::Release);
    {
        let children = scope_state
            .children
            .lock()
            .expect("P50 task scope mutex poisoned");
        cancel_task_children(children.iter().copied());
    }
    if let Some(scope_id) = scope_state.registry_id() {
        unsafe { reml_native_task_scope_cancel_members_v1(scope_id as u64) };
    }
    scope_state.close_registry_entry();
    unsafe { reml_result_ok_payload(std::ptr::null_mut()) }
}

#[export_name = "reml_std_concurrency_task_cancel"]
pub extern "C" fn reml_std_concurrency_task_cancel(task: *mut c_void, reason: *mut c_void) {
    if let Some(task) = p50_task_from_value(task) {
        task.cancelled.store(true, Ordering::Release);
    } else {
        unsafe { reml_native_task_request_cancel_v1(task, reason) };
    }
}

#[export_name = "reml_std_concurrency_task_cancellation"]
pub extern "C" fn reml_std_concurrency_task_cancellation(scope: *mut c_void) -> *mut c_void {
    let Some(scope) = p50_task_scope_from_value(scope) else {
        return std::ptr::null_mut();
    };
    p50_cancellation_owner(Arc::clone(&scope.cancelled))
}

#[export_name = "reml_std_concurrency_task_race"]
pub extern "C" fn reml_std_concurrency_task_race(
    tasks: *mut c_void,
    cancellation: *mut c_void,
) -> *mut c_void {
    race_task_list(tasks, Some(cancellation), RacePolicy::Completion)
}

#[export_name = "reml_std_concurrency_task_race_index_v1"]
pub extern "C" fn reml_std_concurrency_task_race_index_v1(
    tasks: *mut c_void,
    cancellation: *mut c_void,
) -> *mut c_void {
    race_task_list(tasks, Some(cancellation), RacePolicy::Index)
}

#[export_name = "reml_std_concurrency_task_try_race"]
pub extern "C" fn reml_std_concurrency_task_try_race(tasks: *mut c_void) -> *mut c_void {
    race_task_list(tasks, None, RacePolicy::Completion)
}

#[export_name = "reml_std_concurrency_task_first_success"]
pub extern "C" fn reml_std_concurrency_task_first_success(
    tasks: *mut c_void,
    cancellation: *mut c_void,
) -> *mut c_void {
    race_task_list(tasks, Some(cancellation), RacePolicy::FirstSuccess)
}

#[export_name = "reml_std_concurrency_task_race_cancel_remaining"]
pub extern "C" fn reml_std_concurrency_task_race_cancel_remaining(
    tasks: *mut c_void,
    cancellation: *mut c_void,
    cleanup_timeout: *mut c_void,
) -> *mut c_void {
    let Some(timeout) = p50_task_duration(cleanup_timeout) else {
        return unsafe { p50_receive_error(4, "invalid task race cleanup timeout") };
    };
    race_task_list(
        tasks,
        Some(cancellation),
        RacePolicy::CancelRemaining(u64::try_from(timeout.as_nanos()).unwrap_or(u64::MAX)),
    )
}

#[export_name = "reml_std_concurrency_task_with_deadline"]
pub extern "C" fn reml_std_concurrency_task_with_deadline(
    deadline: *mut c_void,
    run: *mut c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        if let Some(error) = p50_sync_deadline_error(deadline, "task") {
            return error;
        }
        if run.is_null() {
            return unsafe { p50_receive_error(9, "invalid task deadline callback") };
        }
        let cancellation = p50_cancellation_owner(Arc::new(AtomicBool::new(false)));
        let mut arguments = [cancellation];
        let result = unsafe { crate::callback::call(run, &mut arguments) };
        unsafe { dec_ref(cancellation) };
        if result.is_null() {
            unsafe { p50_receive_error(9, "task deadline callback returned null") }
        } else {
            result
        }
    })
}

#[export_name = "reml_std_concurrency_task_yield_now"]
pub extern "C" fn reml_std_concurrency_task_yield_now() {
    std::thread::yield_now();
}
#[inline(always)]
fn mapped_future_ready(future: usize, mapper: usize) -> Option<*mut c_void> {
    let before = unsafe { super::reml_panic_generation() };
    let input = p50_future_take_ready(future as *mut c_void);
    let output = input.and_then(|input| {
        if unsafe { super::reml_panic_generation() } != before {
            unsafe { dec_ref(input) };
            return None;
        }
        if unsafe { reml_native_task_cancel_requested_v1() } {
            unsafe { dec_ref(input) };
            return Some(std::ptr::null_mut());
        }
        let mut arguments = [input];
        let output = unsafe {
            reml_native_task_call_with_args_v1(
                mapper as *mut c_void,
                arguments.len() as i64,
                arguments.as_mut_ptr(),
            )
        };
        unsafe { dec_ref(input) };
        Some(output)
    });
    unsafe {
        dec_ref(future as *mut c_void);
        dec_ref(mapper as *mut c_void);
    }
    output
}

#[inline(always)]
fn timed_future_ready(future: usize, duration: StdDuration) -> Option<*mut c_void> {
    let output = if duration.is_zero() {
        Some(unsafe { p50_receive_error(2, "task timeout expired") })
    } else {
        let started = Instant::now();
        p50_future_take_ready(future as *mut c_void).map(|value| {
            if started.elapsed() > duration {
                unsafe { dec_ref(value) };
                unsafe { p50_receive_error(2, "task timeout expired") }
            } else {
                unsafe { reml_result_ok_payload(value) }
            }
        })
    };
    unsafe { dec_ref(future as *mut c_void) };
    output.or_else(|| Some(unsafe { p50_receive_error(11, "future is not ready") }))
}

#[export_name = "reml_std_concurrency_task_select"]
pub extern "C" fn reml_std_concurrency_task_select(futures: *mut c_void) -> *mut c_void {
    new_select_future(futures, Ok(None))
}

#[export_name = "reml_std_concurrency_task_select_cancel_remaining"]
pub extern "C" fn reml_std_concurrency_task_select_cancel_remaining(
    futures: *mut c_void,
    cleanup_timeout: *mut c_void,
) -> *mut c_void {
    new_select_future(
        futures,
        p50_task_duration(cleanup_timeout).map(Some).ok_or(()),
    )
}

fn new_select_future(
    futures: *mut c_void,
    cleanup_timeout: Result<Option<StdDuration>, ()>,
) -> *mut c_void {
    unsafe { inc_ref(futures) };
    new_standard_future(RuntimeP50FutureSource::Select {
        futures: futures as usize,
        cleanup_timeout,
    })
}

struct SelectCandidates(Vec<*mut c_void>);

impl Drop for SelectCandidates {
    fn drop(&mut self) {
        for &handle in &self.0 {
            unsafe {
                reml_native_task_release_select_candidate_v1(handle);
                dec_ref(handle);
            }
        }
    }
}

fn select_future_list(
    futures: *mut c_void,
    cleanup_timeout: Result<Option<StdDuration>, ()>,
) -> *mut c_void {
    let Ok(cleanup_timeout) = cleanup_timeout else {
        return unsafe { p50_receive_error(4, "invalid Future selection cleanup timeout") };
    };
    let mut node = futures.cast::<crate::parse::ffi::reml_list_node_t>();
    let mut visited = HashSet::new();
    let mut input = Vec::new();
    while !node.is_null() {
        if unsafe { reml_get_type_tag(node.cast()) } != REML_TAG_LIST || !visited.insert(node) {
            return unsafe { p50_receive_error(11, "invalid Future selection list") };
        }
        let future = unsafe { (*node).head };
        if !is_future(future) {
            return unsafe { p50_receive_error(11, "invalid Future selection candidate") };
        }
        input.push(future);
        node = unsafe { (*node).tail };
    }
    if input.is_empty() {
        return unsafe { p50_receive_error(11, "Future selection needs at least one candidate") };
    }
    let mut candidates = SelectCandidates(Vec::with_capacity(input.len()));
    for future in input {
        let handle = unsafe { reml_native_task_start_select_candidate_v1(future) };
        if handle.is_null() {
            let error =
                unsafe { p50_receive_error(13, "could not start a Future selection candidate") };
            return finish_future_selection(error, &candidates, cleanup_timeout);
        }
        candidates.0.push(handle);
    }
    let count = candidates.0.len();
    loop {
        let mut winner = count;
        let mut result = std::ptr::null_mut();
        let cancelled = unsafe { reml_native_task_cancel_requested_v1() };
        let state = unsafe {
            reml_native_task_race_poll_v3(
                candidates.0.as_ptr(),
                count,
                count,
                count,
                false,
                cancelled,
                true,
                true,
                &mut winner,
                &mut result,
            )
        };
        let result = match state {
            -2 => unsafe { p50_receive_error(1, "Future selection cancelled") },
            -1 => unsafe { p50_receive_error(11, "invalid Future selection candidate") },
            0 => continue,
            1 if unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) } => result,
            1 => unsafe {
                let value = reml_take_ctor_payload_Ok(result);
                let index = reml_box_i64(winner as i64);
                let mut pair = [index, value];
                let selected = reml_tuple_from(2, pair.as_mut_ptr());
                dec_ref(index);
                dec_ref(value);
                reml_result_ok_payload(selected)
            },
            _ => unreachable!("invalid native Future selection state"),
        };
        return finish_future_selection(result, &candidates, cleanup_timeout);
    }
}

fn finish_future_selection(
    result: *mut c_void,
    candidates: &SelectCandidates,
    cleanup_timeout: Option<StdDuration>,
) -> *mut c_void {
    if let Some(timeout) = cleanup_timeout {
        let nanos = timeout.as_nanos().min(u64::MAX as u128) as u64;
        if !unsafe {
            reml_native_task_race_cancel_remaining_v1(
                candidates.0.as_ptr(),
                candidates.0.len(),
                nanos,
            )
        } {
            unsafe { reml_native_task_note_race_cleanup_incomplete_v1() };
            return unsafe { crate::async_error_abi::race_cleanup_incomplete(result) };
        }
    }
    result
}

fn scope_registered_is_live(scope_id: i64) -> bool {
    if scope_id <= 0 {
        return false;
    }
    if P50_CLOSED_TASK_SCOPES
        .lock()
        .expect("P50 task scope tombstone mutex poisoned")
        .contains(&scope_id)
    {
        return false;
    }
    let mut total = 0;
    let mut completed = 0;
    let mut pending = 0;
    if unsafe {
        reml_std_concurrency_task_scope_snapshot(
            scope_id as u64,
            &mut total,
            &mut completed,
            &mut pending,
        )
    } == 0
    {
        return false;
    }
    true
}

fn registered_task_scope(scope_id: i64) -> Option<P50TaskScopeRef> {
    if !scope_registered_is_live(scope_id) {
        return None;
    }
    let mut scopes = P50_TASK_SCOPES
        .lock()
        .expect("P50 task scope registry mutex poisoned");
    let scope = scopes
        .entry(scope_id)
        .or_insert_with(|| {
            Arc::new(RuntimeP50TaskScope {
                magic: P50_TASK_SCOPE_MAGIC,
                cancelled: Arc::new(AtomicBool::new(false)),
                closed: AtomicBool::new(false),
                children: Mutex::new(Vec::new()),
            })
        })
        .clone();
    Some(P50TaskScopeRef::Registered(scope))
}

fn cancel_task_children(children: impl IntoIterator<Item = usize>) {
    for child in children {
        if let Some(task) = p50_task_from_value(child as *mut c_void) {
            task.cancelled.store(true, Ordering::Release);
        }
    }
}

fn finish_registered_children(
    cancelled_flag: &AtomicBool,
    children: &[usize],
    cancelled: bool,
) -> Result<(), *mut c_void> {
    let outcome = if cancelled {
        Ok(())
    } else {
        join_unjoined_children(children)
    };
    if cancelled || outcome.is_err() {
        cancelled_flag.store(true, Ordering::Release);
        for child in children {
            if let Some(task) = p50_task_from_value(*child as *mut c_void) {
                if !task.joined.swap(true, Ordering::AcqRel) {
                    task.cancelled.store(true, Ordering::Release);
                }
            }
        }
    }
    outcome
}

fn join_unjoined_children(children: &[usize]) -> Result<(), *mut c_void> {
    for child in children.iter().copied() {
        let task_ptr = child as *mut c_void;
        let Some(task) = p50_task_from_value(task_ptr) else {
            return Err(unsafe { p50_receive_error(11, "task scope contains an invalid child") });
        };
        if task.joined.load(Ordering::Acquire) {
            continue;
        }
        let joined = reml_std_concurrency_task_join_task(task_ptr);
        if unsafe { reml_is_ctor_tag(joined, RESULT_TAG_ERR) } {
            return Err(joined);
        }
        unsafe { dec_ref(joined) };
    }
    Ok(())
}

#[derive(Default)]
struct TaskCandidateFailures(BTreeMap<usize, *mut c_void>);

impl Drop for TaskCandidateFailures {
    fn drop(&mut self) {
        for &result in self.0.values() {
            unsafe { dec_ref(result) };
        }
    }
}

#[derive(Clone, Copy)]
enum RacePolicy {
    Completion,
    Index,
    FirstSuccess,
    CancelRemaining(u64),
}

fn finish_task_race(
    result: *mut c_void,
    policy: RacePolicy,
    entries: &[Option<&RuntimeP50Task>],
    native: &[*mut c_void],
) -> *mut c_void {
    let RacePolicy::CancelRemaining(timeout_ns) = policy else {
        return result;
    };
    for task in entries.iter().flatten() {
        let outcome = task
            .outcome
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if matches!(*outcome, RuntimeP50TaskOutcome::Unavailable) {
            task.cancelled.store(true, Ordering::Release);
        }
        task.joined.store(true, Ordering::Release);
    }
    if unsafe {
        reml_native_task_race_cancel_remaining_v1(native.as_ptr(), native.len(), timeout_ns)
    } {
        result
    } else {
        unsafe {
            reml_native_task_note_race_cleanup_incomplete_v1();
            crate::async_error_abi::race_cleanup_incomplete(result)
        }
    }
}

fn race_task_list(
    tasks: *mut c_void,
    cancellation: Option<*mut c_void>,
    policy: RacePolicy,
) -> *mut c_void {
    let mut node = tasks as *mut crate::parse::ffi::reml_list_node_t;
    let mut visited = HashSet::new();
    let mut candidates = HashSet::new();
    let mut entries = Vec::new();
    let mut native = Vec::new();
    let mut input_positions = Vec::new();
    while !node.is_null() {
        if unsafe { reml_get_type_tag(node.cast()) } != REML_TAG_LIST || !visited.insert(node) {
            return unsafe { p50_receive_error(11, "invalid task list") };
        }
        let task_value = unsafe { (*node).head };
        if task_value.is_null() {
            return unsafe { p50_receive_error(11, "invalid task in race") };
        }
        node = unsafe { (*node).tail };
        if !candidates.insert(task_value) {
            continue;
        }
        input_positions.push(visited.len() - 1);
        let task = p50_task_from_value(task_value);
        entries.push(task);
        native.push(if task.is_some() {
            std::ptr::null_mut()
        } else {
            task_value
        });
    }
    if entries.is_empty() {
        return unsafe { p50_receive_error(11, "task race needs at least one candidate") };
    }
    let wait = cancellation.is_some();
    let first_success = matches!(policy, RacePolicy::FirstSuccess);
    let index_only = matches!(policy, RacePolicy::Index);
    let mut failures = TaskCandidateFailures::default();
    loop {
        let has_native = native.iter().any(|handle| !handle.is_null());
        let mut ready = entries.len();
        let mut successful = entries.len();
        for (index, task) in entries.iter().enumerate() {
            let Some(task) = task else { continue };
            let outcome = task
                .outcome
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if task.joined.load(Ordering::Acquire) {
                return unsafe { p50_receive_error(11, "a candidate was already joined") };
            }
            let cancelled = task.cancelled.load(Ordering::Acquire);
            if ready == entries.len()
                && (cancelled || !matches!(*outcome, RuntimeP50TaskOutcome::Unavailable))
            {
                ready = index;
            }
            if first_success
                && successful == entries.len()
                && !cancelled
                && matches!(*outcome, RuntimeP50TaskOutcome::Ready(_))
            {
                successful = index;
            }
        }
        let mut winner = entries.len();
        let mut result = std::ptr::null_mut();
        let cancelled = cancellation.is_some_and(p50_cancellation_requested)
            || (wait && unsafe { reml_native_task_cancel_requested_v1() });
        let state = unsafe {
            reml_native_task_race_poll_v3(
                native.as_ptr(),
                native.len(),
                ready,
                successful,
                first_success,
                cancelled,
                wait && has_native,
                !index_only,
                &mut winner,
                &mut result,
            )
        };
        match state {
            -2 => {
                let error = unsafe { p50_receive_error(1, "task race cancelled") };
                return finish_task_race(error, policy, &entries, &native);
            }
            -1 => return unsafe { p50_receive_error(11, "invalid task in race") },
            0 if !wait => return unsafe { reml_result_ok_payload(std::ptr::null_mut()) },
            0 if has_native => continue,
            0 => return unsafe { p50_receive_error(11, "task race has no runnable task") },
            1 => {
                if index_only {
                    return unsafe {
                        reml_result_ok_payload(reml_box_i64(input_positions[winner] as i64))
                    };
                }
                if let Some(task) = entries[winner] {
                    let Some(task_result) = take_p50_task_result(task) else {
                        return unsafe { p50_receive_error(11, "a candidate was already joined") };
                    };
                    result = task_result;
                }
                let failed = unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) };
                if first_success && failed {
                    failures.0.insert(winner, result);
                    entries[winner] = None;
                    native[winner] = std::ptr::null_mut();
                    if failures.0.len() == entries.len() {
                        return unsafe {
                            crate::async_error_abi::first_success_error(
                                failures.0.values().copied(),
                            )
                        };
                    }
                    continue;
                }
                if !wait && !failed {
                    let value = unsafe { reml_take_ctor_payload_Ok(result) };
                    return unsafe { reml_result_ok_payload(reml_option_some(value)) };
                }
                entries[winner] = None;
                native[winner] = std::ptr::null_mut();
                return finish_task_race(result, policy, &entries, &native);
            }
            _ => unreachable!("invalid native race state"),
        }
    }
}

#[cfg(all(test, not(feature = "metrics")))]
pub(super) fn future_valid(value: *mut c_void) -> bool {
    p50_future_from_value(value).is_some()
}

#[cfg(all(test, not(feature = "metrics")))]
mod lifecycle_tests {
    use super::*;
    use crate::reml_box_i64;
    use crate::runtime_abi_tests::{
        assert_async_error_kind, decode_err_payload, decode_ok_payload,
    };
    extern "C" {
        fn reml_is_ctor_Ok(value: *mut c_void) -> bool;
    }
    use std::ffi::CString;

    #[test]
    fn race_index_can_observe_the_same_completion_before_its_owner_joins() {
        unsafe {
            let first = reml_box_i64(42);
            let second = reml_box_i64(43);
            let ready = p50_task_owner(first, true);
            let later_in_input = p50_task_owner(second, true);
            dec_ref(first);
            dec_ref(second);
            let tasks = crate::runtime_build_ptr_list_payload(&[ready, later_in_input]);
            let cancellation = p50_cancellation_owner(Arc::new(AtomicBool::new(false)));

            for _ in 0..2 {
                let position = reml_std_concurrency_task_race_index_v1(tasks, cancellation);
                assert_eq!(reml_unbox_i64(decode_ok_payload(position)), 0);
                dec_ref(position);
            }
            for (task, expected) in [(ready, 42), (later_in_input, 43)] {
                let joined = reml_std_concurrency_task_join_task(task);
                assert_eq!(reml_unbox_i64(decode_ok_payload(joined)), expected);
                let task_state = p50_task_from_value(task).unwrap();
                assert!(matches!(
                    *task_state.outcome.lock().unwrap(),
                    RuntimeP50TaskOutcome::Unavailable
                ));
                dec_ref(joined);
            }

            dec_ref(cancellation);
            dec_ref(tasks);
            dec_ref(ready);
            dec_ref(later_in_input);
        }
    }

    #[test]
    fn p50_task_lifecycle_apis_preserve_success_failure_and_ownership_states() {
        unsafe {
            let within = reml_box_i64(50);
            let strategy_result =
                super::reml_std_concurrency_task_restart_strategy_permanent(3, within);
            assert!(reml_is_ctor_Ok(strategy_result));
            let strategy = decode_ok_payload(strategy_result);
            assert!(super::p50_restart_strategy_from_value(strategy).is_some());

            let invalid_strategy =
                super::reml_std_concurrency_task_restart_strategy_permanent(-1, within);
            assert_async_error_kind(decode_err_payload(invalid_strategy), 4);
            dec_ref(invalid_strategy);

            let delay =
                crate::time::carrier::duration_into_record(crate::time::Duration::from_millis(1));
            let sleeping = super::reml_std_concurrency_task_sleep_async(delay);
            assert!(super::p50_future_from_value(sleeping).is_some());
            let task = super::reml_std_concurrency_task_spawn(sleeping);
            assert!(!task.is_null());
            let joined = super::reml_std_concurrency_task_join_task(task);
            assert!(reml_is_ctor_Ok(joined));
            dec_ref(joined);
            dec_ref(task);
            dec_ref(sleeping);

            let value = reml_box_i64(17);
            let ready = super::p50_future_ready_owner(value);
            dec_ref(value);
            let timeout = super::reml_std_concurrency_task_timeout(ready, within);
            let timeout_task = super::reml_std_concurrency_task_spawn(timeout);
            let timeout_joined = super::reml_std_concurrency_task_join_task(timeout_task);
            let inner_result = decode_ok_payload(timeout_joined);
            assert!(reml_is_ctor_Ok(inner_result));
            assert_eq!(reml_unbox_i64(decode_ok_payload(inner_result)), 17);
            dec_ref(timeout_joined);
            dec_ref(timeout_task);
            dec_ref(timeout);
            dec_ref(ready);

            let value = reml_box_i64(19);
            let ready = super::p50_future_ready_owner(value);
            dec_ref(value);
            let zero = reml_box_i64(0);
            let timeout = super::reml_std_concurrency_task_timeout(ready, zero);
            let timeout_task = super::reml_std_concurrency_task_spawn(timeout);
            let timeout_joined = super::reml_std_concurrency_task_join_task(timeout_task);
            assert_async_error_kind(decode_err_payload(decode_ok_payload(timeout_joined)), 2);
            dec_ref(timeout_joined);
            dec_ref(timeout_task);
            dec_ref(timeout);
            dec_ref(ready);
            dec_ref(zero);

            let scheduler = super::p50_scheduler_owner();
            let value = reml_box_i64(23);
            let supervised_future = super::p50_future_ready_owner(value);
            dec_ref(value);
            let supervised = super::reml_std_concurrency_task_spawn_supervised(
                supervised_future,
                strategy,
                scheduler,
            );
            let supervised_task = decode_ok_payload(supervised);
            let supervised_joined = super::reml_std_concurrency_task_join_task(supervised_task);
            assert_eq!(reml_unbox_i64(decode_ok_payload(supervised_joined)), 23);
            dec_ref(supervised_joined);
            dec_ref(supervised);
            dec_ref(supervised_future);

            let invalid_scheduler_future = super::p50_future_ready_owner(std::ptr::null_mut());
            let invalid_scheduler = super::reml_std_concurrency_task_spawn_supervised(
                invalid_scheduler_future,
                strategy,
                std::ptr::null_mut(),
            );
            assert_async_error_kind(decode_err_payload(invalid_scheduler), 11);
            dec_ref(invalid_scheduler);
            dec_ref(invalid_scheduler_future);

            let scope = super::p50_task_scope_owner();
            let value = reml_box_i64(29);
            let child_future = super::p50_future_ready_owner(value);
            dec_ref(value);
            let child = super::reml_std_concurrency_task_task_scope_spawn(scope, child_future);
            let joined_all = super::reml_std_concurrency_task_task_scope_join_all(scope);
            assert!(reml_is_ctor_Ok(joined_all));
            let joined_again = super::reml_std_concurrency_task_join_task(child);
            assert_async_error_kind(decode_err_payload(joined_again), 11);
            dec_ref(joined_again);
            dec_ref(joined_all);
            dec_ref(child);
            dec_ref(child_future);
            dec_ref(scope);

            let scope = super::p50_task_scope_owner();
            let child_future = super::p50_future_ready_owner(std::ptr::null_mut());
            let child = super::reml_std_concurrency_task_task_scope_spawn(scope, child_future);
            let cancelled =
                super::reml_std_concurrency_task_task_scope_cancel_all(scope, std::ptr::null_mut());
            assert!(reml_is_ctor_Ok(cancelled));
            let cancelled_join = super::reml_std_concurrency_task_join_task(child);
            assert_async_error_kind(decode_err_payload(cancelled_join), 1);
            dec_ref(cancelled_join);
            dec_ref(cancelled);
            dec_ref(child);
            dec_ref(child_future);
            dec_ref(scope);

            dec_ref(scheduler);
            dec_ref(strategy_result);
            dec_ref(within);
            dec_ref(delay);
        }
    }

    #[test]
    fn p50_native_task_scope_joins_or_cancels_rust_children_and_closes_once() {
        unsafe {
            let origin = CString::new("p50-task-scope-frame").expect("origin");

            let scope_id = super::reml_std_concurrency_task_scope_begin(origin.as_ptr());
            let scope = reml_box_i64(scope_id as i64);
            let value = reml_box_i64(31);
            let future = super::p50_future_ready_owner(value);
            dec_ref(value);
            let child = super::reml_std_concurrency_task_task_scope_spawn(scope, future);
            assert_eq!(
                super::reml_std_concurrency_task_scope_finish_registered(
                    scope_id as i64,
                    0,
                    std::ptr::null_mut(),
                ),
                1
            );
            assert_eq!(
                super::reml_std_concurrency_task_scope_finish_registered(
                    scope_id as i64,
                    0,
                    std::ptr::null_mut(),
                ),
                0
            );
            // ワーカーで実行する子は、ネイティブのスコープ終了で回収する。
            super::reml_std_concurrency_task_scope_end(scope_id);
            let joined_again = super::reml_std_concurrency_task_join_task(child);
            assert_async_error_kind(decode_err_payload(joined_again), 11);
            dec_ref(joined_again);
            dec_ref(child);
            dec_ref(future);
            dec_ref(scope);

            let scope_id = super::reml_std_concurrency_task_scope_begin(origin.as_ptr());
            let scope = reml_box_i64(scope_id as i64);
            let future = super::p50_future_ready_owner(std::ptr::null_mut());
            let child = super::reml_std_concurrency_task_task_scope_spawn(scope, future);
            assert_eq!(
                super::reml_std_concurrency_task_scope_finish_registered(
                    scope_id as i64,
                    1,
                    std::ptr::null_mut(),
                ),
                1
            );
            super::reml_std_concurrency_task_scope_end(scope_id);
            let joined_again = super::reml_std_concurrency_task_join_task(child);
            assert_async_error_kind(decode_err_payload(joined_again), 11);
            dec_ref(joined_again);
            dec_ref(child);
            dec_ref(future);
            dec_ref(scope);
        }
    }
}

#[cfg(test)]
mod task_boundary_tests {
    use super::*;
    use crate::{net_field_ptr, reml_adt_payload, reml_box_i64};
    extern "C" {
        fn reml_closure_new(env: *mut c_void, code: *mut c_void) -> *mut c_void;
    }
    static MAPPED_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    unsafe extern "C" fn mapped_value(
        _env: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        assert!(unsafe { *argv }.is_null());
        MAPPED_CALLS.fetch_add(1, Ordering::SeqCst);
        unsafe { reml_box_i64(41) }
    }

    #[test]
    fn future_map_takes_source_once_and_zero_timeout_skips_child_evaluation() {
        MAPPED_CALLS.store(0, Ordering::SeqCst);
        let zero = unsafe { reml_box_i64(0) };
        let sleeping = reml_std_concurrency_task_sleep_async(zero);
        let mapper = unsafe { reml_closure_new(std::ptr::null_mut(), mapped_value as *mut c_void) };
        let mapped = reml_std_concurrency_task_future_map(sleeping, mapper);
        let timeout = reml_std_concurrency_task_timeout(mapped, zero);
        let expired = p50_future_take_ready(timeout).unwrap();
        assert!(unsafe { reml_is_ctor_tag(expired, 1) });
        assert!(unsafe { reml_is_ctor_tag(net_field_ptr(reml_adt_payload(expired), 0), 2) });
        assert_eq!(MAPPED_CALLS.load(Ordering::SeqCst), 0);
        assert!(p50_future_take_ready(timeout).is_none());
        let value = p50_future_take_ready(mapped).unwrap();
        assert_eq!(unsafe { reml_unbox_i64(value) }, 41);
        assert_eq!(MAPPED_CALLS.load(Ordering::SeqCst), 1);
        assert!(p50_future_take_ready(mapped).is_none());
        unsafe {
            dec_ref(value);
            dec_ref(expired);
            dec_ref(timeout);
            dec_ref(mapped);
            dec_ref(mapper);
            dec_ref(sleeping);
            dec_ref(zero);
        }
    }

    #[test]
    fn registered_finish_cancels_all_children_and_closes_once_on_join_failure() {
        let scope_id = i64::MAX - 37;
        let child = p50_task_owner_with_supervision(RuntimeP50TaskOutcome::Unavailable, None, None);
        let sibling = p50_task_owner_with_supervision(RuntimeP50TaskOutcome::Ready(0), None, None);
        unsafe { inc_ref(sibling) };
        let scope = Arc::new(RuntimeP50TaskScope {
            magic: P50_TASK_SCOPE_MAGIC,
            cancelled: Arc::new(AtomicBool::new(false)),
            closed: AtomicBool::new(false),
            children: Mutex::new(vec![child as usize, sibling as usize]),
        });
        P50_TASK_SCOPES
            .lock()
            .unwrap()
            .insert(scope_id, scope.clone());
        let mut error = std::ptr::null_mut();
        assert_eq!(
            unsafe { reml_std_concurrency_task_scope_finish_registered(scope_id, 0, &mut error) },
            -1
        );
        unsafe {
            assert!(reml_is_ctor_tag(error, RESULT_TAG_ERR));
            assert!(reml_is_ctor_tag(
                net_field_ptr(reml_adt_payload(error), 0),
                11
            ));
            dec_ref(error);
        }
        assert!(scope.closed.load(Ordering::Acquire));
        assert!(scope.cancelled.load(Ordering::Acquire));
        assert!(p50_task_from_value(sibling)
            .unwrap()
            .cancelled
            .load(Ordering::Acquire));
        assert!(!P50_TASK_SCOPES.lock().unwrap().contains_key(&scope_id));
        assert!(P50_CLOSED_TASK_SCOPES.lock().unwrap().contains(&scope_id));
        assert_eq!(
            unsafe {
                reml_std_concurrency_task_scope_finish_registered(scope_id, 0, std::ptr::null_mut())
            },
            0
        );
        let scope_value = unsafe { reml_box_i64(scope_id) };
        assert!(p50_task_scope_from_value(scope_value).is_none());
        drop(scope);
        P50_CLOSED_TASK_SCOPES.lock().unwrap().remove(&scope_id);
        unsafe {
            dec_ref(scope_value);
            dec_ref(sibling);
        }
    }
}

// Preserve the legacy ABI entry point's behavior, including its null stub results.
#[export_name = "Duration_u002Efrom_millis"]
pub extern "C" fn reml_runtime_duration_from_millis(value: i64) -> *mut c_void {
    unsafe { reml_box_i64(value) }
}

#[export_name = "std_u002Econcurrency_u002Etask_u002Esleep_async"]
pub extern "C" fn reml_runtime_task_sleep_async(_duration: *mut c_void) -> *mut c_void {
    std::ptr::null_mut()
}

#[export_name = "std_u002Econcurrency_u002Etask_u002EFuture_u002Emap"]
pub extern "C" fn reml_runtime_task_future_map(
    _future: *mut c_void,
    _mapper: *mut c_void,
) -> *mut c_void {
    std::ptr::null_mut()
}
#[cfg(test)]
mod legacy_task_boundary_tests {
    use super::*;
    use crate::REML_TAG_FOREIGN_OWNER;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    unsafe extern "C" fn release_probe(payload: *mut c_void) {
        let releases = unsafe { Box::from_raw(payload.cast::<Arc<AtomicUsize>>()) };
        releases.fetch_add(1, Ordering::SeqCst);
    }

    #[test]
    fn duration_preserves_signed_integer_boxing() {
        for value in [i64::MIN, -1, 0, 1, i64::MAX] {
            let duration = reml_runtime_duration_from_millis(value);
            unsafe {
                assert_eq!(reml_get_type_tag(duration), REML_TAG_INT);
                assert_eq!(reml_unbox_i64(duration), value);
                dec_ref(duration);
            }
        }
    }

    #[test]
    fn legacy_null_stubs_do_not_consume_inputs() {
        let releases = Arc::new(AtomicUsize::new(0));
        let payload = Box::into_raw(Box::new(Arc::clone(&releases))).cast();
        unsafe {
            let input = reml_foreign_owner_new(payload, release_probe as *mut c_void);
            assert!(reml_runtime_task_sleep_async(input).is_null());
            assert!(reml_runtime_task_future_map(input, input).is_null());
            assert_eq!(releases.load(Ordering::SeqCst), 0);
            assert_eq!(reml_get_type_tag(input), REML_TAG_FOREIGN_OWNER);
            dec_ref(input);
            assert_eq!(releases.load(Ordering::SeqCst), 1);
            assert!(reml_runtime_task_sleep_async(std::ptr::null_mut()).is_null());
            assert!(
                reml_runtime_task_future_map(std::ptr::null_mut(), std::ptr::null_mut()).is_null()
            );
        }
    }
}
