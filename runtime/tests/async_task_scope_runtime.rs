// Windows には弱いシンボルの代替がないため、Rust 側の定義をリンクに含める。
#[cfg(windows)]
use reml_runtime as _;

use std::ffi::{c_void, CString};
use std::os::raw::{c_char, c_int};
use std::sync::{Mutex, OnceLock};

// The native effect dispatcher reads the time effect from the Rust runtime
// (`reml_runtime_time_effect_now`), so link the crate alongside the C archive.
use reml_runtime as _;

#[link(name = "reml_runtime", kind = "static")]
extern "C" {
    fn reml_box_i64(value: i64) -> *mut c_void;
    fn reml_unbox_i64(value: *mut c_void) -> i64;
    fn dec_ref(ptr: *mut c_void);
    fn reml_perform1(effect: *const c_char, payload: *mut c_void) -> *mut c_void;
    fn reml_std_concurrency_task_cancel_token_new() -> *mut c_void;
    fn reml_std_concurrency_task_cancel_token_cancel(token_ptr: *mut c_void) -> c_int;
    fn reml_std_concurrency_task_cancel_token_free(token_ptr: *mut c_void) -> c_int;
    fn reml_std_concurrency_task_sleep_ms_cancelable(ms: i64, token_ptr: *mut c_void) -> c_int;
    fn reml_std_concurrency_task_scheduler_reset_config_cache();
    fn reml_std_concurrency_task_payload_sleep_ms_cancelable(
        ms_handle: *mut c_void,
        token_handle: *mut c_void,
    ) -> *mut c_void;
    fn reml_std_concurrency_task_cancel_token_new_handle() -> *mut c_void;
    fn reml_std_concurrency_task_bind_cancel_token(
        task_value: *mut c_void,
        token_value: *mut c_void,
    ) -> c_int;
    fn reml_std_concurrency_task_scope_begin(origin: *const c_char) -> u64;
    fn reml_std_concurrency_task_scope_enter(scope_id: u64);
    fn reml_std_concurrency_task_scope_leave(scope_id: u64);
    fn reml_std_concurrency_task_scope_end(scope_id: u64);
    fn reml_std_concurrency_task_scope_snapshot(
        scope_id: u64,
        out_total: *mut i64,
        out_completed: *mut i64,
        out_pending: *mut i64,
    ) -> c_int;
    fn reml_std_concurrency_task_scope_cleanup_stats(
        scope_id: u64,
        out_joined: *mut i64,
        out_cancelled: *mut i64,
        out_leaked: *mut i64,
    ) -> c_int;
}

fn c_effect(name: &str) -> CString {
    CString::new(name).expect("effect name must not contain NUL")
}

fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[test]
fn task_scope_join_removes_task_and_records_join_cleanup() {
    let _guard = env_lock();
    let origin = CString::new("tests.async.task_scope").expect("origin literal");
    let spawn_effect = c_effect("effect.async.spawn");
    let join_effect = c_effect("effect.async.join");

    let scope_id = unsafe { reml_std_concurrency_task_scope_begin(origin.as_ptr()) };
    assert_ne!(scope_id, 0, "scope id should be non-zero");
    unsafe {
        reml_std_concurrency_task_scope_enter(scope_id);
    }

    let payload = unsafe { reml_box_i64(42) };
    assert!(!payload.is_null(), "boxed payload should be allocated");
    let task = unsafe { reml_perform1(spawn_effect.as_ptr(), payload) };
    assert!(!task.is_null(), "spawn should return task handle");

    let (total_before, completed_before, pending_before) = snapshot_scope(scope_id);
    assert_eq!(total_before, 1, "spawned task should be tracked in scope");
    assert_eq!(
        completed_before + pending_before,
        1,
        "tracked task should be completed or pending"
    );

    let joined = unsafe { reml_perform1(join_effect.as_ptr(), task) };
    let value = unsafe { reml_unbox_i64(joined) };
    assert_eq!(value, 42, "join should return spawned value");

    let (total_after, completed_after, pending_after) = snapshot_scope(scope_id);
    assert_eq!(
        (total_after, completed_after, pending_after),
        (0, 0, 0),
        "joined task should be excluded from scope cleanup targets"
    );

    let (joined_count, cancelled_count, leaked_count) = cleanup_scope(scope_id);
    assert_eq!(joined_count, 1, "joined cleanup should be recorded");
    assert_eq!(cancelled_count, 0, "cancel cleanup should not be recorded");
    assert_eq!(leaked_count, 0, "leak cleanup should not be recorded");

    unsafe {
        dec_ref(task);
        dec_ref(joined);
        reml_std_concurrency_task_scope_leave(scope_id);
        reml_std_concurrency_task_scope_end(scope_id);
    }
}

#[test]
fn cancel_token_cancelled_sleep_returns_cancelled() {
    let _guard = env_lock();
    let token = unsafe { reml_std_concurrency_task_cancel_token_new() };
    assert!(!token.is_null(), "cancel token should be allocated");

    let cancel_result = unsafe { reml_std_concurrency_task_cancel_token_cancel(token) };
    assert_eq!(cancel_result, 0, "cancel should succeed");

    let sleep_result = unsafe { reml_std_concurrency_task_sleep_ms_cancelable(100, token) };
    assert_eq!(sleep_result, 1, "sleep should observe cancelled token");

    let free_result = unsafe { reml_std_concurrency_task_cancel_token_free(token) };
    assert_eq!(free_result, 0, "token free should succeed");
}

#[test]
#[cfg_attr(
    windows,
    ignore = "async worker resume requires Windows x64 continuation unwind support"
)]
fn task_scope_end_timeout_cancels_pending_task() {
    let _guard = env_lock();
    let origin = CString::new("tests.async.task_scope.cancel").expect("origin literal");
    let spawn_effect = c_effect("effect.async.spawn");

    std::env::set_var("REML_ASYNC_SCHEDULER", "1");
    // Windows worker startup can exceed a few milliseconds under CI load. A
    // zero timeout tests the same immediate-cancellation contract deterministically.
    let join_timeout_ms = if cfg!(windows) { "0" } else { "5" };
    std::env::set_var("REML_ASYNC_TASK_SCOPE_JOIN_TIMEOUT_MS", join_timeout_ms);
    std::env::set_var("REML_ASYNC_TASK_SCOPE_CANCEL_GRACE_MS", "200");
    unsafe {
        reml_std_concurrency_task_scheduler_reset_config_cache();
    }

    let scope_id = unsafe { reml_std_concurrency_task_scope_begin(origin.as_ptr()) };
    assert_ne!(scope_id, 0, "scope id should be non-zero");
    unsafe {
        reml_std_concurrency_task_scope_enter(scope_id);
    }

    let token_handle = unsafe { reml_std_concurrency_task_cancel_token_new_handle() };
    assert!(!token_handle.is_null(), "token handle should be allocated");
    let ms_handle = unsafe { reml_box_i64(5_000) };
    let payload =
        unsafe { reml_std_concurrency_task_payload_sleep_ms_cancelable(ms_handle, token_handle) };
    assert!(!payload.is_null(), "sleep payload should be allocated");
    let task = unsafe { reml_perform1(spawn_effect.as_ptr(), payload) };
    assert!(!task.is_null(), "spawn should return task handle");
    let bind_ok = unsafe { reml_std_concurrency_task_bind_cancel_token(task, token_handle) };
    assert_eq!(bind_ok, 1, "task should accept cancel token binding");

    unsafe {
        reml_std_concurrency_task_scope_leave(scope_id);
        reml_std_concurrency_task_scope_end(scope_id);
    }

    let (total_after, completed_after, pending_after) = snapshot_scope(scope_id);
    assert_eq!(
        (total_after, completed_after, pending_after),
        (0, 0, 0),
        "scope end should cleanup spawned task"
    );
    let (joined_count, cancelled_count, leaked_count) = cleanup_scope(scope_id);
    assert_eq!(
        joined_count, 0,
        "timeout cancel case should not be counted as joined"
    );
    assert_eq!(cancelled_count, 1, "cancel cleanup should be recorded");
    assert_eq!(leaked_count, 0, "cancelled task should not leak");

    unsafe {
        dec_ref(ms_handle);
        dec_ref(payload);
        dec_ref(task);
        dec_ref(token_handle);
    }
    std::env::remove_var("REML_ASYNC_SCHEDULER");
    std::env::remove_var("REML_ASYNC_TASK_SCOPE_JOIN_TIMEOUT_MS");
    std::env::remove_var("REML_ASYNC_TASK_SCOPE_CANCEL_GRACE_MS");
    unsafe {
        reml_std_concurrency_task_scheduler_reset_config_cache();
    }
}

fn snapshot_scope(scope_id: u64) -> (i64, i64, i64) {
    let (mut total, mut completed, mut pending) = (0_i64, 0_i64, 0_i64);
    let ok = unsafe {
        reml_std_concurrency_task_scope_snapshot(scope_id, &mut total, &mut completed, &mut pending)
    };
    assert_eq!(ok, 1, "scope snapshot should be available");
    (total, completed, pending)
}

fn cleanup_scope(scope_id: u64) -> (i64, i64, i64) {
    let (mut joined, mut cancelled, mut leaked) = (0_i64, 0_i64, 0_i64);
    let ok = unsafe {
        reml_std_concurrency_task_scope_cleanup_stats(
            scope_id,
            &mut joined,
            &mut cancelled,
            &mut leaked,
        )
    };
    assert_eq!(ok, 1, "scope cleanup stats should be available");
    (joined, cancelled, leaked)
}
