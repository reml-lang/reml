//! Rust support for async scheduling and timeouts.
//!
//! Interprets payloads from the Reml runtime's async API, resolves them on worker
//! threads, and returns the results to their resumption points.

use std::cell::{Cell, OnceCell};
use std::env;
use std::ffi::{c_char, c_void, CStr, CString};
use std::os::raw::c_int;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock, TryLockError};
use std::thread;
use std::time::{Duration, Instant};

use crate::runtime::task_scope;
use serde_json::Value;

const REML_TAG_INT: u32 = 1;
const REML_TAG_TUPLE: u32 = 5;
const REML_TAG_RECORD: u32 = 6;
const REML_TAG_CLOSURE: u32 = 7;

const ASYNC_OP_SLEEP_MS: i64 = 1;
const ASYNC_OP_WAIT_IO_MS: i64 = 2;
const ASYNC_OP_SLEEP_MS_CANCELABLE: i64 = 3;
const ASYNC_OP_CANCEL_AFTER_MS: i64 = 4;
const ASYNC_OP_TIMEOUT_MS: i64 = 5;
#[allow(dead_code)]
const CANCEL_POLL_QUANTUM_MS: i64 = 5;
const RESULT_TAG_OK: i32 = 0;
const RESULT_TAG_ERR: i32 = 1;

const REML_TAG_STRING: u32 = 4;
const DEFAULT_TIMEOUT_ORIGIN: &[u8] = b"user_deadline\0";
const ASYNC_TIMEOUT_AUDIT: &[u8] = b"async.timeout\0";
const ASYNC_TIMEOUT_DIAG: &[u8] = b"async.timeout\0";

#[repr(C)]
struct RemlTuple {
    len: i64,
    items: *mut *mut c_void,
}

#[repr(C)]
struct RemlRecord {
    field_count: i64,
    values: *mut *mut c_void,
}
const ENV_ASYNC_SCHEDULER: &str = "REML_ASYNC_SCHEDULER";
const ENV_ASYNC_WORKERS: &str = "REML_ASYNC_WORKERS";
const ENV_ASYNC_QUEUE_CAPACITY: &str = "REML_ASYNC_QUEUE_CAPACITY";
const ENV_E2E_TIME_MODE: &str = "REML_E2E_TIME_MODE";

extern "C" {
    fn reml_get_type_tag(ptr: *mut c_void) -> u32;
    fn reml_unbox_i64(ptr: *mut c_void) -> i64;
    fn reml_box_i64(value: i64) -> *mut c_void;
    fn reml_native_task_call_payload_v1(closure: *mut c_void) -> *mut c_void;
    fn reml_native_future_try_poll_v1(future: *mut c_void, output: *mut *mut c_void) -> c_int;
    fn reml_native_task_run_job_v1(
        resume_ptr: *mut c_void,
        payload: *mut c_void,
        resolve: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    ) -> bool;
    fn reml_std_concurrency_task_schedule_resume(resume_ptr: *mut c_void, value: *mut c_void);
    fn reml_std_concurrency_task_set_scheduler_thread(enabled: c_int);
    fn reml_std_concurrency_task_sleep_ms(ms: i64) -> c_int;
    fn reml_std_concurrency_task_wait_io_ms(ms: i64) -> c_int;
    #[allow(dead_code)]
    fn reml_std_concurrency_task_cancel_token_cancel(token_ptr: *mut c_void) -> c_int;
    fn reml_std_concurrency_task_sleep_ms_cancelable(ms: i64, token_ptr: *mut c_void) -> c_int;
    fn reml_std_concurrency_task_cancel_after_ms(ms: i64, token_ptr: *mut c_void) -> c_int;
    fn reml_adt_new(tag: i32, payload: *mut c_void) -> *mut c_void;
    fn reml_tuple_from(len: i64, items: *mut *mut c_void) -> *mut c_void;
    fn reml_box_string(value: crate::parse::ffi::reml_string_t) -> *mut c_void;
    fn reml_unbox_string(ptr: *mut c_void) -> crate::parse::ffi::reml_string_t;
    fn dec_ref(ptr: *mut c_void);
    // Pass native const char* as the target OS's c_char and preserve the C string bytes.
    fn reml_std_system_audit_emit_effect(event: *const c_char);
    fn reml_std_system_diagnostics_emit_effect(code: *const c_char, message: *const c_char);
    fn reml_std_system_audit_emit_effect_with_metadata(
        event: *const c_char,
        metadata_json: *const c_char,
    );
    fn reml_std_system_diagnostics_emit_effect_with_metadata(
        code: *const c_char,
        message: *const c_char,
        metadata_json: *const c_char,
    );
}

/// Job resolved on a scheduler worker thread.
struct Job {
    resume_ptr: *mut c_void,
    payload: *mut c_void,
    scope_id: u64,
}

/// Job that triggers cancellation after a delay in milliseconds.
struct CancelAfterJob {
    ms: i64,
    token_ptr: *mut c_void,
}

// The scheduler threads receive these raw pointers as runtime handles.
unsafe impl Send for Job {}
unsafe impl Send for CancelAfterJob {}

/// Async scheduler that manages worker and timer threads.
struct Scheduler {
    sender: Mutex<Option<mpsc::SyncSender<Job>>>,
    receiver: Arc<Mutex<mpsc::Receiver<Job>>>,
    cancel_sender: Mutex<Option<mpsc::SyncSender<CancelAfterJob>>>,
    workers: Mutex<Vec<thread::JoinHandle<()>>>,
    timer: Mutex<Option<thread::JoinHandle<()>>>,
    pending: Arc<AtomicUsize>,
    shutting_down: AtomicBool,
}

thread_local! {
    static ON_WORKER: Cell<bool> = const { Cell::new(false) };
}

pub(crate) struct SyncWaitWorker {
    retired: Arc<AtomicBool>,
    thread: thread::Thread,
}

impl Drop for SyncWaitWorker {
    fn drop(&mut self) {
        self.retired.store(true, Ordering::Release);
        self.thread.unpark();
    }
}

/// Keeps a scheduling slot available while a native synchronization operation parks its worker.
pub(crate) fn worker_for_sync_wait() -> std::io::Result<Option<SyncWaitWorker>> {
    if !ON_WORKER.get() {
        return Ok(None);
    }
    let scheduler = SCHEDULER.get().expect("Reml worker has a scheduler");
    let mut workers = scheduler
        .workers
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if scheduler.shutting_down.load(Ordering::Acquire) {
        return Err(std::io::Error::other("Reml scheduler is shutting down"));
    }
    workers.retain(|worker| !worker.is_finished());
    let retired = Arc::new(AtomicBool::new(false));
    let worker = spawn_worker(
        "reml-async-sync-wait".into(),
        Arc::clone(&scheduler.receiver),
        Arc::clone(&scheduler.pending),
        Some(Arc::clone(&retired)),
    )?;
    let thread = worker.thread().clone();
    workers.push(worker);
    Ok(Some(SyncWaitWorker { retired, thread }))
}

/// Leaves a scheduling slot available during a polled wait, once the wait outlasts its first check.
#[derive(Default)]
pub(crate) struct PolledWait {
    checked: Cell<bool>,
    worker: OnceCell<Option<SyncWaitWorker>>,
}

impl PolledWait {
    /// Call on every pass of the polling loop.
    pub(crate) fn check(&self) {
        if self.checked.replace(true) {
            // Without another thread the wait still finishes; only queued tasks are delayed.
            self.worker.get_or_init(|| worker_for_sync_wait().ok().flatten());
        }
    }
}

fn spawn_worker(
    name: String,
    receiver: Arc<Mutex<mpsc::Receiver<Job>>>,
    pending: Arc<AtomicUsize>,
    retired: Option<Arc<AtomicBool>>,
) -> std::io::Result<thread::JoinHandle<()>> {
    thread::Builder::new().name(name).spawn(move || {
        ON_WORKER.set(true);
        unsafe { reml_std_concurrency_task_set_scheduler_thread(1) };
        loop {
            let job = if let Some(retired) = &retired {
                if retired.load(Ordering::Acquire) {
                    return;
                }
                let result = match receiver.try_lock() {
                    Ok(receiver) => receiver.recv_timeout(Duration::from_millis(5)),
                    Err(TryLockError::WouldBlock) => {
                        thread::park_timeout(Duration::from_millis(5));
                        continue;
                    }
                    Err(TryLockError::Poisoned(_)) => return,
                };
                match result {
                    Ok(job) => job,
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            } else {
                let Ok(receiver) = receiver.lock() else {
                    return;
                };
                let Ok(job) = receiver.recv() else { return };
                job
            };
            if job.scope_id != 0 {
                task_scope::enter(job.scope_id);
            }
            unsafe {
                if !reml_native_task_run_job_v1(job.resume_ptr, job.payload, resolve_payload) {
                    let value = resolve_payload(job.payload);
                    reml_std_concurrency_task_schedule_resume(job.resume_ptr, value);
                }
            }
            if job.scope_id != 0 {
                task_scope::leave(job.scope_id);
            }
            pending.fetch_sub(1, Ordering::AcqRel);
        }
    })
}

impl Scheduler {
    /// Creates an async scheduler with the specified worker count.
    fn new(worker_count: usize, queue_capacity: usize) -> Self {
        let (sender, receiver) = mpsc::sync_channel::<Job>(queue_capacity.max(1));
        let (cancel_sender, cancel_receiver) =
            mpsc::sync_channel::<CancelAfterJob>(queue_capacity.max(1));
        let receiver = Arc::new(Mutex::new(receiver));
        let timer = thread::Builder::new()
            .name("reml-async-timer".to_string())
            .spawn(move || {
                while let Ok(job) = cancel_receiver.recv() {
                    run_cancel_after(job.ms, job.token_ptr);
                }
            })
            .expect("async scheduler timer worker spawn failed");
        let pending = Arc::new(AtomicUsize::new(0));
        let mut workers = Vec::new();
        for idx in 0..worker_count.max(1) {
            let worker = spawn_worker(
                format!("reml-async-worker-{idx}"),
                Arc::clone(&receiver),
                Arc::clone(&pending),
                None,
            )
            .expect("async scheduler worker spawn failed");
            workers.push(worker);
        }
        Scheduler {
            sender: Mutex::new(Some(sender)),
            receiver,
            cancel_sender: Mutex::new(Some(cancel_sender)),
            workers: Mutex::new(workers),
            timer: Mutex::new(Some(timer)),
            pending,
            shutting_down: AtomicBool::new(false),
        }
    }

    /// Submits a job to the workers.
    fn enqueue(&self, job: Job) -> bool {
        if self.shutting_down.load(Ordering::Acquire) {
            return false;
        }
        self.pending.fetch_add(1, Ordering::AcqRel);
        let accepted = self
            .sender
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .is_some_and(|sender| sender.try_send(job).is_ok());
        if !accepted {
            self.pending.fetch_sub(1, Ordering::AcqRel);
        }
        accepted
    }

    /// Submits a cancellation timer job.
    #[allow(dead_code)]
    fn enqueue_cancel_after(&self, job: CancelAfterJob) -> bool {
        if self.shutting_down.load(Ordering::Acquire) {
            return false;
        }
        self.cancel_sender
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .is_some_and(|sender| sender.try_send(job).is_ok())
    }

    fn pending_count(&self) -> usize {
        self.pending.load(Ordering::Acquire)
    }

    fn shutdown(&self) {
        if self.shutting_down.swap(true, Ordering::AcqRel) {
            return;
        }
        self.sender
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        self.cancel_sender
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        let workers = std::mem::take(
            &mut *self
                .workers
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
        for worker in workers {
            let _ = worker.join();
        }
        if let Some(timer) = self
            .timer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
        {
            let _ = timer.join();
        }
    }
}

static SCHEDULER: OnceLock<Scheduler> = OnceLock::new();

/// Checks the environment to determine whether async scheduling is enabled.
///
/// Workers are used unless `REML_ASYNC_SCHEDULER` is `0` or `false`.
fn scheduler_enabled() -> bool {
    match env::var(ENV_ASYNC_SCHEDULER) {
        Ok(flag) => {
            let flag = flag.trim();
            flag != "0" && !flag.eq_ignore_ascii_case("false")
        }
        Err(_) => true,
    }
}

/// Determines the worker count from the environment or the number of CPUs.
fn scheduler_worker_count() -> usize {
    if let Ok(value) = env::var(ENV_ASYNC_WORKERS) {
        if let Ok(parsed) = value.trim().parse::<usize>() {
            if parsed > 0 {
                return parsed;
            }
        }
    }
    thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(1)
}

fn scheduler_queue_capacity() -> usize {
    env::var(ENV_ASYNC_QUEUE_CAPACITY)
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(1024)
}

/// Initializes the global scheduler if needed.
fn scheduler() -> Option<&'static Scheduler> {
    if !scheduler_enabled() {
        return None;
    }
    Some(
        SCHEDULER
            .get_or_init(|| Scheduler::new(scheduler_worker_count(), scheduler_queue_capacity())),
    )
}

/// Runs one future and returns the value produced by its body.
unsafe extern "C" fn resolve_payload(payload: *mut c_void) -> *mut c_void {
    if payload.is_null() {
        return payload;
    }
    if let Some(value) = resolve_async_op(payload) {
        return value;
    }
    if reml_get_type_tag(payload) == REML_TAG_CLOSURE {
        return reml_native_task_call_payload_v1(payload);
    }
    let mut value = std::ptr::null_mut();
    if reml_native_future_try_poll_v1(payload, &mut value) != 0 {
        return value;
    }
    payload
}

/// Returns the result if the payload represents an async operation.
unsafe fn resolve_async_op(payload: *mut c_void) -> Option<*mut c_void> {
    if reml_get_type_tag(payload) != REML_TAG_TUPLE {
        return None;
    }
    let tuple = payload as *mut RemlTuple;
    if tuple.is_null() {
        return None;
    }
    let len = (*tuple).len;
    let items = (*tuple).items;
    if len < 2 || items.is_null() {
        return None;
    }
    let op_ptr = *items;
    if op_ptr.is_null() || reml_get_type_tag(op_ptr) != REML_TAG_INT {
        return None;
    }
    let op = reml_unbox_i64(op_ptr);
    match op {
        ASYNC_OP_SLEEP_MS => {
            let ms_ptr = *items.add(1);
            let ms = reml_unbox_i64(ms_ptr);
            let result = sleep_ms(ms);
            Some(reml_box_i64(result))
        }
        ASYNC_OP_WAIT_IO_MS => {
            let ms_ptr = *items.add(1);
            let ms = reml_unbox_i64(ms_ptr);
            let result = wait_io_ms(ms);
            Some(reml_box_i64(result))
        }
        ASYNC_OP_SLEEP_MS_CANCELABLE => {
            if len < 3 {
                return None;
            }
            let ms_ptr = *items.add(1);
            let token_ptr = *items.add(2);
            let ms = reml_unbox_i64(ms_ptr);
            let token = reml_unbox_i64(token_ptr) as usize as *mut c_void;
            let result = sleep_ms_cancelable(ms, token);
            Some(reml_box_i64(result))
        }
        ASYNC_OP_CANCEL_AFTER_MS => {
            if len < 3 {
                return None;
            }
            let ms_ptr = *items.add(1);
            let token_ptr = *items.add(2);
            let ms = reml_unbox_i64(ms_ptr);
            let token = reml_unbox_i64(token_ptr) as usize as *mut c_void;
            let result = schedule_cancel_after(ms, token);
            Some(reml_box_i64(result))
        }
        ASYNC_OP_TIMEOUT_MS => {
            if len < 3 {
                return None;
            }
            let future_payload = *items.add(1);
            let limit_ms_ptr = *items.add(2);
            let limit_ms = timeout_limit_ms(limit_ms_ptr)?;
            let origin = if len >= 4 {
                *items.add(3)
            } else {
                ptr::null_mut()
            };
            Some(resolve_timeout_payload(future_payload, limit_ms, origin))
        }
        _ => None,
    }
}

#[no_mangle]
/// Converts a sleep payload into the tuple expected by the scheduler.
pub extern "C" fn reml_async_payload_sleep_ms(ms_handle: *mut c_void) -> *mut c_void {
    if ms_handle.is_null() {
        return ptr::null_mut();
    }
    unsafe {
        let op = reml_box_i64(ASYNC_OP_SLEEP_MS);
        let mut items = [op, ms_handle];
        let payload = reml_tuple_from(items.len() as i64, items.as_mut_ptr());
        dec_ref(op);
        payload
    }
}

#[no_mangle]
/// Attaches the deadline and origin to the future payload.
pub extern "C" fn reml_async_payload_timeout(
    future_payload: *mut c_void,
    limit_ms_handle: *mut c_void,
    origin_handle: *mut c_void,
) -> *mut c_void {
    if future_payload.is_null() || limit_ms_handle.is_null() {
        return ptr::null_mut();
    }
    unsafe {
        let op = reml_box_i64(ASYNC_OP_TIMEOUT_MS);
        let mut items = [op, future_payload, limit_ms_handle, origin_handle];
        let payload = reml_tuple_from(items.len() as i64, items.as_mut_ptr());
        dec_ref(op);
        payload
    }
}

/// Resolves an async payload with a timeout and returns a `Result` value.
unsafe fn resolve_timeout_payload(
    future_payload: *mut c_void,
    limit_ms: i64,
    origin: *mut c_void,
) -> *mut c_void {
    let limit_ms = limit_ms.max(0);
    let origin_ptr = if origin.is_null() {
        reml_box_string(crate::parse::ffi::reml_string_t {
            data: DEFAULT_TIMEOUT_ORIGIN.as_ptr(),
            length: (DEFAULT_TIMEOUT_ORIGIN.len() - 1) as i64,
        })
    } else {
        origin
    };
    if e2e_virtual_time_mode() {
        if let Some(waited) = virtual_timeout_waited_ms(future_payload) {
            if waited <= limit_ms {
                if origin.is_null() {
                    dec_ref(origin_ptr);
                }
                return reml_adt_new(RESULT_TAG_OK, reml_box_i64(0));
            }
            emit_timeout_event(waited, limit_ms, origin_ptr);
            let waited_box = reml_box_i64(waited);
            let limit_box = reml_box_i64(limit_ms);
            let mut items = [waited_box, limit_box, origin_ptr];
            let metadata = reml_tuple_from(3, items.as_mut_ptr());
            dec_ref(waited_box);
            dec_ref(limit_box);
            if origin.is_null() {
                dec_ref(origin_ptr);
            }
            return reml_adt_new(RESULT_TAG_ERR, metadata);
        }
    }
    let start = monotonic_now_ms().unwrap_or(0);
    let started_at = Instant::now();
    let value = resolve_payload(future_payload);
    let waited = elapsed_millis(start, started_at);
    // Prefer Ready when readiness and the deadline occur on the same tick.
    if waited <= limit_ms {
        if origin.is_null() {
            dec_ref(origin_ptr);
        }
        return reml_adt_new(RESULT_TAG_OK, value);
    }
    emit_timeout_event(waited, limit_ms, origin_ptr);
    let waited_box = reml_box_i64(waited);
    let limit_box = reml_box_i64(limit_ms);
    let mut items = [waited_box, limit_box, origin_ptr];
    let metadata = reml_tuple_from(3, items.as_mut_ptr());
    dec_ref(waited_box);
    dec_ref(limit_box);
    if origin.is_null() {
        dec_ref(origin_ptr);
    }
    reml_adt_new(RESULT_TAG_ERR, metadata)
}

/// Estimates the virtual wait that can be resolved immediately.
unsafe fn virtual_timeout_waited_ms(future_payload: *mut c_void) -> Option<i64> {
    if future_payload.is_null() || reml_get_type_tag(future_payload) != REML_TAG_TUPLE {
        return None;
    }
    let tuple = future_payload as *mut RemlTuple;
    if tuple.is_null() || (*tuple).len < 2 || (*tuple).items.is_null() {
        return None;
    }
    let op_ptr = *(*tuple).items;
    if op_ptr.is_null() || reml_get_type_tag(op_ptr) != REML_TAG_INT {
        return None;
    }
    let op = reml_unbox_i64(op_ptr);
    if op != ASYNC_OP_SLEEP_MS && op != ASYNC_OP_WAIT_IO_MS {
        return None;
    }
    let ms_ptr = *(*tuple).items.add(1);
    if ms_ptr.is_null() || reml_get_type_tag(ms_ptr) != REML_TAG_INT {
        return None;
    }
    Some(reml_unbox_i64(ms_ptr).max(0))
}

/// Interprets the timeout limit in milliseconds.
unsafe fn timeout_limit_ms(value: *mut c_void) -> Option<i64> {
    if value.is_null() {
        return None;
    }
    let tag = reml_get_type_tag(value);
    if tag == REML_TAG_INT {
        return Some(reml_unbox_i64(value).max(0));
    }
    let (seconds, nanos) = duration_components(value)?;
    let seconds_ms = seconds.saturating_mul(1_000);
    let nanos_ms = nanos.saturating_div(1_000_000);
    Some(seconds_ms.saturating_add(nanos_ms).max(0))
}

/// Extracts seconds and nanoseconds from a duration tuple or record.
unsafe fn duration_components(value: *mut c_void) -> Option<(i64, i64)> {
    if value.is_null() {
        return None;
    }
    match reml_get_type_tag(value) {
        REML_TAG_TUPLE => {
            let tuple = value as *mut RemlTuple;
            if tuple.is_null() || (*tuple).len < 2 || (*tuple).items.is_null() {
                return None;
            }
            let seconds_ptr = *(*tuple).items;
            let nanos_ptr = *(*tuple).items.add(1);
            if seconds_ptr.is_null()
                || nanos_ptr.is_null()
                || reml_get_type_tag(seconds_ptr) != REML_TAG_INT
                || reml_get_type_tag(nanos_ptr) != REML_TAG_INT
            {
                return None;
            }
            Some((reml_unbox_i64(seconds_ptr), reml_unbox_i64(nanos_ptr)))
        }
        REML_TAG_RECORD => {
            let record = value as *mut RemlRecord;
            if record.is_null() || (*record).field_count < 2 || (*record).values.is_null() {
                return None;
            }
            // Backend record lowering sorts keys lexicographically.
            // Duration { seconds, nanos } is stored as [nanos, seconds].
            let nanos_ptr = *(*record).values;
            let seconds_ptr = *(*record).values.add(1);
            if seconds_ptr.is_null()
                || nanos_ptr.is_null()
                || reml_get_type_tag(seconds_ptr) != REML_TAG_INT
                || reml_get_type_tag(nanos_ptr) != REML_TAG_INT
            {
                return None;
            }
            Some((reml_unbox_i64(seconds_ptr), reml_unbox_i64(nanos_ptr)))
        }
        _ => None,
    }
}

/// Checks whether virtual time is enabled for end-to-end tests.
fn e2e_virtual_time_mode() -> bool {
    if runtime_clock_mode_is_virtual().unwrap_or(false) {
        return true;
    }
    matches!(
        std::env::var(ENV_E2E_TIME_MODE),
        Ok(mode) if mode.trim().eq_ignore_ascii_case("virtual")
            || mode.trim().eq_ignore_ascii_case("manual")
    )
}

/// Emits a timeout audit event and diagnostic.
unsafe fn emit_timeout_event(waited_ms: i64, limit_ms: i64, origin_ptr: *mut c_void) {
    let scope_id = task_scope::current();
    let metadata_json = timeout_metadata_json(waited_ms, limit_ms, scope_id);
    let origin = timeout_origin_label(origin_ptr);
    if let Ok(message) = CString::new(format!(
        "waited={} limit={} origin={}",
        waited_ms, limit_ms, origin
    )) {
        if let Some(metadata) = metadata_json.as_ref() {
            reml_std_system_audit_emit_effect_with_metadata(
                ASYNC_TIMEOUT_AUDIT.as_ptr() as *const c_char,
                metadata.as_ptr(),
            );
            reml_std_system_diagnostics_emit_effect_with_metadata(
                ASYNC_TIMEOUT_DIAG.as_ptr() as *const c_char,
                message.as_ptr(),
                metadata.as_ptr(),
            );
            return;
        }
        reml_std_system_audit_emit_effect(ASYNC_TIMEOUT_AUDIT.as_ptr() as *const c_char);
        reml_std_system_diagnostics_emit_effect(
            ASYNC_TIMEOUT_DIAG.as_ptr() as *const c_char,
            message.as_ptr(),
        );
    }
}

/// Formats the timeout origin as a label.
unsafe fn timeout_origin_label(origin_ptr: *mut c_void) -> String {
    if origin_ptr.is_null() || reml_get_type_tag(origin_ptr) != REML_TAG_STRING {
        return "unknown".to_string();
    }
    let value = reml_unbox_string(origin_ptr);
    if value.data.is_null() || value.length <= 0 {
        return "unknown".to_string();
    }
    let bytes = std::slice::from_raw_parts(value.data, value.length as usize);
    CStr::from_bytes_until_nul(bytes)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|_| String::from_utf8_lossy(bytes).into_owned())
}

/// Builds JSON metadata for a timeout.
fn timeout_metadata_json(waited_ms: i64, limit_ms: i64, scope_id: u64) -> Option<CString> {
    let mut metadata = serde_json::Map::new();
    metadata.insert("async.timeout.waited".to_string(), Value::from(waited_ms));
    metadata.insert("async.timeout.limit".to_string(), Value::from(limit_ms));
    metadata.insert(
        "time.clock.mode".to_string(),
        Value::from(clock_mode_label()),
    );
    if let Some(profile) = runtime_clock_profile() {
        metadata.insert("time.clock.profile".to_string(), Value::from(profile));
    }
    metadata.insert("event.kind".to_string(), Value::from("async.timeout"));
    if scope_id != 0 {
        metadata.insert("task.scope_id".to_string(), Value::from(scope_id));
    }
    let json = serde_json::to_string(&metadata).ok()?;
    CString::new(json).ok()
}

/// Returns the clock mode label reported by the runtime.
fn clock_mode_label() -> &'static str {
    runtime_clock_mode_label()
}

#[cfg(any(feature = "time", feature = "metrics"))]
/// Checks whether the runtime uses virtual time.
fn runtime_clock_mode_is_virtual() -> Option<bool> {
    crate::time::clock_mode().ok().map(|mode| {
        matches!(
            mode,
            crate::time::ClockMode::Virtual | crate::time::ClockMode::Manual
        )
    })
}

#[cfg(not(any(feature = "time", feature = "metrics")))]
/// Returns false when time functionality is disabled.
fn runtime_clock_mode_is_virtual() -> Option<bool> {
    None
}

#[cfg(any(feature = "time", feature = "metrics"))]
/// Returns the runtime clock profile name.
fn runtime_clock_profile() -> Option<String> {
    crate::time::clock_profile().ok().flatten()
}

#[cfg(not(any(feature = "time", feature = "metrics")))]
/// Returns no clock profile when time functionality is disabled.
fn runtime_clock_profile() -> Option<String> {
    None
}

#[cfg(any(feature = "time", feature = "metrics"))]
/// Returns the runtime clock mode as a label.
fn runtime_clock_mode_label() -> &'static str {
    match crate::time::clock_mode() {
        Ok(crate::time::ClockMode::System) => "system",
        Ok(crate::time::ClockMode::Virtual) => "virtual",
        Ok(crate::time::ClockMode::Manual) => "manual",
        Err(_) => "unknown",
    }
}

#[cfg(not(any(feature = "time", feature = "metrics")))]
/// Returns the unknown label when time functionality is disabled.
fn runtime_clock_mode_label() -> &'static str {
    "unknown"
}

/// Returns elapsed time using `Instant` when the runtime monotonic clock is unavailable.
fn elapsed_millis(start_ms: i64, started_at: Instant) -> i64 {
    match monotonic_now_ms() {
        Some(now) => now.saturating_sub(start_ms),
        None => started_at.elapsed().as_millis().min(i64::MAX as u128) as i64,
    }
}

#[cfg(any(feature = "time", feature = "metrics"))]
/// Converts the current runtime monotonic time to milliseconds.
fn monotonic_now_ms() -> Option<i64> {
    crate::time::instant_now().ok().map(|ts| {
        let seconds_ms = ts.seconds().saturating_mul(1000);
        let nanos_ms = (ts.nanos() as i64).saturating_div(1_000_000);
        seconds_ms.saturating_add(nanos_ms)
    })
}

#[cfg(not(any(feature = "time", feature = "metrics")))]
/// The monotonic clock is unavailable when time functionality is disabled.
fn monotonic_now_ms() -> Option<i64> {
    None
}

#[cfg(any(feature = "time", feature = "metrics"))]
/// Returns the sleep duration for the active runtime clock.
fn sleep_ms(ms: i64) -> i64 {
    wait_ms_with_clock(ms, || unsafe {
        reml_std_concurrency_task_sleep_ms(ms) as i64
    })
}

#[cfg(not(any(feature = "time", feature = "metrics")))]
/// Calls the runtime's sleep operation directly.
fn sleep_ms(ms: i64) -> i64 {
    unsafe { reml_std_concurrency_task_sleep_ms(ms) as i64 }
}

#[cfg(any(feature = "time", feature = "metrics"))]
/// Returns an I/O wait duration for the active runtime clock.
fn wait_io_ms(ms: i64) -> i64 {
    wait_ms_with_clock(ms, || unsafe {
        reml_std_concurrency_task_wait_io_ms(ms) as i64
    })
}

#[cfg(not(any(feature = "time", feature = "metrics")))]
/// Calls the runtime's I/O wait operation directly.
fn wait_io_ms(ms: i64) -> i64 {
    unsafe { reml_std_concurrency_task_wait_io_ms(ms) as i64 }
}

#[cfg(any(feature = "time", feature = "metrics"))]
/// Sleeps in intervals while checking for cancellation.
fn sleep_ms_cancelable(ms: i64, token_ptr: *mut c_void) -> i64 {
    if ms <= 0 {
        return cancel_status(token_ptr);
    }
    if token_ptr.is_null() {
        return sleep_ms(ms);
    }
    let mut remaining = ms;
    while remaining > 0 {
        if cancel_status(token_ptr) != 0 {
            return 1;
        }
        let chunk = remaining.min(CANCEL_POLL_QUANTUM_MS);
        let waited = wait_ms_with_clock(chunk, || unsafe {
            reml_std_concurrency_task_sleep_ms_cancelable(chunk, token_ptr) as i64
        });
        if waited != 0 {
            return 1;
        }
        remaining -= chunk;
    }
    cancel_status(token_ptr)
}

#[cfg(not(any(feature = "time", feature = "metrics")))]
/// Calls the runtime's cancellable sleep directly.
fn sleep_ms_cancelable(ms: i64, token_ptr: *mut c_void) -> i64 {
    unsafe { reml_std_concurrency_task_sleep_ms_cancelable(ms, token_ptr) as i64 }
}

#[cfg(any(feature = "time", feature = "metrics"))]
/// Schedules cancellation using the scheduler or the runtime.
fn schedule_cancel_after(ms: i64, token_ptr: *mut c_void) -> i64 {
    if token_ptr.is_null() {
        return 0;
    }
    if ms <= 0 {
        unsafe {
            reml_std_concurrency_task_cancel_token_cancel(token_ptr);
        }
        return 0;
    }
    let scheduler = match scheduler() {
        Some(value) => value,
        None => {
            return unsafe { reml_std_concurrency_task_cancel_after_ms(ms, token_ptr) as i64 };
        }
    };
    if scheduler.enqueue_cancel_after(CancelAfterJob { ms, token_ptr }) {
        0
    } else {
        unsafe { reml_std_concurrency_task_cancel_after_ms(ms, token_ptr) as i64 }
    }
}

#[cfg(not(any(feature = "time", feature = "metrics")))]
/// Calls the runtime's timeout configuration API directly.
fn schedule_cancel_after(ms: i64, token_ptr: *mut c_void) -> i64 {
    unsafe { reml_std_concurrency_task_cancel_after_ms(ms, token_ptr) as i64 }
}

#[cfg(any(feature = "time", feature = "metrics"))]
/// Waits on the runtime clock only when that clock supports the wait.
fn wait_ms_with_clock(ms: i64, fallback: impl FnOnce() -> i64) -> i64 {
    if ms <= 0 {
        return 0;
    }
    let seconds = ms.div_euclid(1000);
    let nanos = (ms.rem_euclid(1000) * 1_000_000) as i32;
    let duration = match crate::time::Duration::try_from_parts(seconds, nanos) {
        Ok(duration) => duration,
        Err(_) => return fallback(),
    };
    match crate::time::sleep(duration) {
        Ok(()) => 0,
        Err(_) => fallback(),
    }
}

#[cfg(any(feature = "time", feature = "metrics"))]
/// Returns the current cancellation token state.
fn cancel_status(token_ptr: *mut c_void) -> i64 {
    if token_ptr.is_null() {
        return 0;
    }
    // The C implementation's ms=0 path reports cancellation without sleeping.
    unsafe { reml_std_concurrency_task_sleep_ms_cancelable(0, token_ptr) as i64 }
}

#[cfg(any(feature = "time", feature = "metrics"))]
/// Waits for the specified delay and triggers cancellation.
fn run_cancel_after(ms: i64, token_ptr: *mut c_void) {
    if token_ptr.is_null() {
        return;
    }
    let waited = wait_ms_with_clock(ms, || unsafe {
        reml_std_concurrency_task_cancel_after_ms(ms, token_ptr) as i64
    });
    if waited == 0 {
        unsafe {
            reml_std_concurrency_task_cancel_token_cancel(token_ptr);
        }
    }
}

#[cfg(not(any(feature = "time", feature = "metrics")))]
/// Delegates the cancellation delay to the runtime.
fn run_cancel_after(ms: i64, token_ptr: *mut c_void) {
    unsafe {
        let _ = reml_std_concurrency_task_cancel_after_ms(ms, token_ptr);
    }
}

#[no_mangle]
/// FFI entry point for enqueueing an async job.
///
/// Receives the runtime's `resume_ptr` and `payload`, resolves the job on a worker,
/// and sends the result to the resumption point.
///
/// # Examples
///
/// ```no_run
/// use std::ptr;
/// use reml_runtime::runtime::async_scheduler::reml_async_scheduler_enqueue;
///
/// let result = reml_async_scheduler_enqueue(ptr::null_mut(), ptr::null_mut());
/// assert_eq!(result, 0);
/// ```
///
/// # Notes
///
/// - Returns `0` without enqueueing a job if the scheduler is disabled.
/// - `REML_ASYNC_SCHEDULER` controls whether the scheduler is enabled.
pub extern "C" fn reml_async_scheduler_enqueue(
    resume_ptr: *mut c_void,
    payload: *mut c_void,
) -> c_int {
    if resume_ptr.is_null() {
        return 0;
    }
    let scheduler = match scheduler() {
        Some(value) => value,
        None => return 0,
    };
    let job = Job {
        resume_ptr,
        payload,
        scope_id: task_scope::current(),
    };
    if scheduler.enqueue(job) {
        1
    } else {
        0
    }
}

#[no_mangle]
/// Stops accepting jobs, drains the queue, and joins all workers and the timer thread.
pub extern "C" fn reml_async_scheduler_shutdown() -> c_int {
    let Some(scheduler) = SCHEDULER.get() else {
        return 0;
    };
    scheduler.shutdown();
    1
}

#[no_mangle]
/// Returns the number of queued or running jobs.
pub extern "C" fn reml_async_scheduler_pending_count() -> usize {
    SCHEDULER.get().map_or(0, Scheduler::pending_count)
}

#[cfg(test)]
mod cycle4_deterministic_schedule_tests {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Barrier,
    };

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Outcome {
        Woken,
        Cancelled,
        Shutdown,
    }

    fn run_fixture(cancel: bool, shutdown: bool) -> Outcome {
        let ready = Arc::new(Barrier::new(2));
        let release = Arc::new(Barrier::new(2));
        let cancelled = Arc::new(AtomicBool::new(false));
        let shutting_down = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = mpsc::sync_channel(1);

        let worker = {
            let ready = Arc::clone(&ready);
            let release = Arc::clone(&release);
            let cancelled = Arc::clone(&cancelled);
            let shutting_down = Arc::clone(&shutting_down);
            std::thread::spawn(move || {
                ready.wait();
                release.wait();
                let outcome = if shutting_down.load(Ordering::Acquire) {
                    Outcome::Shutdown
                } else if cancelled.load(Ordering::Acquire) {
                    Outcome::Cancelled
                } else {
                    Outcome::Woken
                };
                sender.send(outcome).unwrap();
            })
        };

        ready.wait();
        cancelled.store(cancel, Ordering::Release);
        shutting_down.store(shutdown, Ordering::Release);
        release.wait();
        let outcome = receiver.recv().unwrap();
        worker.join().unwrap();
        outcome
    }

    #[test]
    fn barriers_classify_wake_cancel_and_shutdown_deterministically_100_times() {
        for _ in 0..100 {
            assert_eq!(run_fixture(false, false), Outcome::Woken);
            assert_eq!(run_fixture(true, false), Outcome::Cancelled);
            assert_eq!(run_fixture(true, true), Outcome::Shutdown);
        }
    }
}
