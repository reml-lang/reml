#![cfg(any(feature = "time", feature = "metrics"))]

use reml_runtime::time::{
    install_clock_provider, install_system_clock, ClockMode, Timestamp, VirtualClock,
};
use std::ffi::{c_void, CStr, CString};
use std::os::raw::c_char;
use std::ptr;
use std::sync::Arc;
use std::sync::{Mutex, OnceLock};

#[repr(C)]
struct RemlString {
    data: *const c_char,
    length: i64,
}

extern "C" {
    fn reml_box_i64(value: i64) -> *mut c_void;
    fn reml_unbox_i64(value: *mut c_void) -> i64;
    fn reml_unbox_string(value: *mut c_void) -> RemlString;
    fn reml_tuple_get(tuple_ptr: *mut c_void, index: i64) -> *mut c_void;
    fn reml_perform1(effect: *const c_char, payload: *mut c_void) -> *mut c_void;
    fn reml_effect_stack_set_stack_base(stack_base: *mut c_void);
    fn reml_std_concurrency_task_scheduler_reset_config_cache();
    fn reml_async_payload_sleep_ms(ms_handle: *mut c_void) -> *mut c_void;
    fn reml_async_payload_timeout(
        future_payload: *mut c_void,
        limit_ms_handle: *mut c_void,
        origin_handle: *mut c_void,
    ) -> *mut c_void;
    fn reml_is_ctor_Ok(ptr: *mut c_void) -> bool;
    fn reml_is_ctor_Err(ptr: *mut c_void) -> bool;
    fn reml_ctor_payload_Ok(ptr: *mut c_void) -> *mut c_void;
    fn reml_ctor_payload_Err(ptr: *mut c_void) -> *mut c_void;
    fn dec_ref(ptr: *mut c_void);
}

fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn c_effect(name: &str) -> CString {
    CString::new(name).expect("effect name must not contain NUL")
}

fn with_virtual_clock() {
    let clock = Arc::new(VirtualClock::with_start(Timestamp::from_parts(10, 0)));
    install_clock_provider(clock, ClockMode::Virtual).expect("install virtual clock");
}

fn invoke_timeout(sleep_ms: i64, limit_ms: i64) -> *mut c_void {
    let await_effect = c_effect("effect.async.await");
    let mut stack_base = 0_u8;
    unsafe {
        reml_effect_stack_set_stack_base((&mut stack_base as *mut u8).cast::<c_void>());
    }
    let sleep_handle = unsafe { reml_box_i64(sleep_ms) };
    let limit_handle = unsafe { reml_box_i64(limit_ms) };
    let future_payload = unsafe { reml_async_payload_sleep_ms(sleep_handle) };
    let timeout_payload =
        unsafe { reml_async_payload_timeout(future_payload, limit_handle, ptr::null_mut()) };
    let result = unsafe { reml_perform1(await_effect.as_ptr(), timeout_payload) };
    unsafe {
        dec_ref(sleep_handle);
        dec_ref(limit_handle);
        dec_ref(future_payload);
        dec_ref(timeout_payload);
    }
    result
}

#[test]
fn async_timeout_ready_wins_on_same_tick() {
    let _guard = env_lock();
    std::env::set_var("REML_ASYNC_SCHEDULER", "1");
    std::env::set_var("REML_ASYNC_WORKERS", "1");
    unsafe {
        reml_std_concurrency_task_scheduler_reset_config_cache();
    }
    with_virtual_clock();

    let result = invoke_timeout(10, 10);
    assert!(
        unsafe { reml_is_ctor_Ok(result) },
        "timeout should resolve as Ok"
    );
    assert!(
        !unsafe { reml_is_ctor_Err(result) },
        "same-tick race must not be timeout"
    );
    let payload = unsafe { reml_ctor_payload_Ok(result) };
    assert_eq!(
        unsafe { reml_unbox_i64(payload) },
        0,
        "sleep payload result"
    );

    unsafe {
        dec_ref(result);
    }
    install_system_clock().expect("restore system clock");
    std::env::remove_var("REML_ASYNC_SCHEDULER");
    std::env::remove_var("REML_ASYNC_WORKERS");
    unsafe {
        reml_std_concurrency_task_scheduler_reset_config_cache();
    }
}

#[test]
fn async_timeout_deadline_wins_after_ready_window() {
    let _guard = env_lock();
    std::env::set_var("REML_ASYNC_SCHEDULER", "1");
    std::env::set_var("REML_ASYNC_WORKERS", "1");
    unsafe {
        reml_std_concurrency_task_scheduler_reset_config_cache();
    }
    with_virtual_clock();

    let result = invoke_timeout(11, 10);
    assert!(
        unsafe { reml_is_ctor_Err(result) },
        "deadline should timeout"
    );
    let metadata = unsafe { reml_ctor_payload_Err(result) };
    let waited = unsafe { reml_unbox_i64(reml_tuple_get(metadata, 0)) };
    let limit = unsafe { reml_unbox_i64(reml_tuple_get(metadata, 1)) };
    let origin_ptr = unsafe { reml_tuple_get(metadata, 2) };
    let origin = unsafe { reml_unbox_string(origin_ptr) };
    let origin_text = unsafe {
        if origin.data.is_null() || origin.length <= 0 {
            String::new()
        } else {
            let bytes =
                std::slice::from_raw_parts(origin.data as *const u8, origin.length as usize);
            CStr::from_bytes_until_nul(bytes)
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|_| String::from_utf8_lossy(bytes).into_owned())
        }
    };
    assert!(
        waited >= limit,
        "timeout metadata must satisfy waited>=limit (waited={waited}, limit={limit})"
    );
    assert_eq!(limit, 10, "limit metadata should echo input");
    assert_eq!(
        origin_text, "user_deadline",
        "origin metadata should be set"
    );

    unsafe {
        dec_ref(result);
    }
    install_system_clock().expect("restore system clock");
    std::env::remove_var("REML_ASYNC_SCHEDULER");
    std::env::remove_var("REML_ASYNC_WORKERS");
    unsafe {
        reml_std_concurrency_task_scheduler_reset_config_cache();
    }
}

#[test]
fn async_timeout_virtual_clock_deterministic_order() {
    let _guard = env_lock();
    std::env::set_var("REML_ASYNC_SCHEDULER", "1");
    std::env::set_var("REML_ASYNC_WORKERS", "1");
    unsafe {
        reml_std_concurrency_task_scheduler_reset_config_cache();
    }

    let mut first: Option<bool> = None;
    for _ in 0..8 {
        with_virtual_clock();
        let result = invoke_timeout(10, 10);
        let is_ok = unsafe { reml_is_ctor_Ok(result) };
        if let Some(prev) = first {
            assert_eq!(prev, is_ok, "winner must be deterministic");
        } else {
            first = Some(is_ok);
        }
        unsafe {
            dec_ref(result);
        }
        install_system_clock().expect("restore system clock");
    }
    assert_eq!(first, Some(true), "same inputs should always choose ready");

    std::env::remove_var("REML_ASYNC_SCHEDULER");
    std::env::remove_var("REML_ASYNC_WORKERS");
    unsafe {
        reml_std_concurrency_task_scheduler_reset_config_cache();
    }
}
