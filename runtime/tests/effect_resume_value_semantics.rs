// Windows には弱いシンボルの代替がないため、Rust 側の定義をリンクに含める。
#[cfg(windows)]
use reml_runtime as _;

use reml_runtime as _;
use std::ffi::{c_char, c_void, CString};
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "../src/test_threads.rs"]
mod test_threads;

#[repr(C)]
pub struct reml_resume_frame_t {
    _private: [u8; 0],
}

#[link(name = "reml_runtime", kind = "static")]
extern "C" {
    fn reml_effect_stack_set_stack_base(stack_base: *mut c_void);
    fn reml_effect_stack_push(
        effect_name: *const c_char,
        handler_ptr: *mut c_void,
        resume_fn_ptr: *mut c_void,
        handler_env_ptr: *mut c_void,
        handle_scope_ptr: *mut c_void,
    ) -> i32;
    fn reml_effect_stack_pop(out_frame: *mut c_void) -> i32;
    fn reml_effect_handle_run(
        target: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void,
        env: *mut c_void,
    ) -> *mut c_void;
    fn reml_effect_handle_run_owned_v1(
        target: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void,
        env: *mut c_void,
    ) -> *mut c_void;
    fn reml_foreign_owner_new(payload: *mut c_void, release: *mut c_void) -> *mut c_void;
    fn reml_foreign_owner_payload(owner: *mut c_void) -> *mut c_void;
    fn dec_ref(value: *mut c_void);
    fn reml_perform1(effect: *const c_char, payload: *mut c_void) -> *mut c_void;
    fn reml_resume_trampoline(frame: *mut reml_resume_frame_t, payload: *mut c_void)
        -> *mut c_void;
    fn reml_resume_invoke(resume_ptr: *mut c_void, payload: *mut c_void) -> *mut c_void;
    fn reml_std_concurrency_task_resume_return_if_needed(value: *mut c_void) -> *mut c_void;
    fn reml_box_i64(value: i64) -> *mut c_void;
    fn reml_unbox_i64(value: *mut c_void) -> i64;
}

extern "C" fn aborting_handler(
    _resume: *mut c_void,
    _payload: *mut c_void,
    _env: *mut c_void,
) -> *mut c_void {
    unsafe { reml_box_i64(42) }
}

extern "C" fn aborting_target(scope: *mut c_void, env: *mut c_void) -> *mut c_void {
    let effect = env.cast::<c_char>();
    unsafe {
        reml_effect_stack_push(
            effect,
            aborting_handler as *mut c_void,
            counter_resume as *mut c_void,
            std::ptr::null_mut(),
            scope,
        );
        let _ = reml_perform1(effect, std::ptr::null_mut());
        panic!("a non-resuming handler must abort the target continuation");
    }
}

extern "C" fn counter_resume(frame: *mut reml_resume_frame_t, payload: *mut c_void) -> *mut c_void {
    unsafe { reml_resume_trampoline(frame, payload) }
}

extern "C" fn counter_next_handler(
    resume: *mut c_void,
    _payload: *mut c_void,
    _env: *mut c_void,
) -> *mut c_void {
    unsafe {
        let one = reml_box_i64(1);
        reml_resume_invoke(resume, one)
    }
}

unsafe fn perform_counter_next(effect: *const c_char) -> i64 {
    let value = reml_perform1(effect, std::ptr::null_mut());
    reml_unbox_i64(value)
}

unsafe fn sum_pair(effect: *const c_char) -> *mut c_void {
    let first = perform_counter_next(effect);
    let second = perform_counter_next(effect);
    reml_box_i64(first + second)
}

#[test]
#[cfg_attr(
    windows,
    ignore = "stack-copy continuation resume requires Windows x64 unwind support"
)]
fn resumed_handler_result_returns_to_handle_boundary_once() {
    let mut stack_base = 0_u8;
    let effect = CString::new("Counter::next").expect("effect literal should be valid");
    unsafe {
        reml_effect_stack_set_stack_base((&mut stack_base as *mut u8).cast());
        assert_eq!(
            reml_effect_stack_push(
                effect.as_ptr(),
                counter_next_handler as *mut c_void,
                counter_resume as *mut c_void,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            1
        );
        let target_result = sum_pair(effect.as_ptr());
        let handled = reml_std_concurrency_task_resume_return_if_needed(target_result);
        assert_eq!(reml_effect_stack_pop(std::ptr::null_mut()), 1);
        assert_eq!(
            reml_unbox_i64(handled),
            2,
            "two Counter::next performs should each resume with 1 and complete once"
        );
    }
}

#[test]
fn non_resuming_handler_aborts_to_matching_handle_boundary() {
    let mut stack_base = 0_u8;
    let effect = CString::new("Abort::raise").expect("effect literal should be valid");
    unsafe {
        reml_effect_stack_set_stack_base((&mut stack_base as *mut u8).cast());
        let handled = reml_effect_handle_run(aborting_target, effect.as_ptr().cast_mut().cast());
        assert_eq!(reml_unbox_i64(handled), 42);
        assert_eq!(
            reml_effect_stack_pop(std::ptr::null_mut()),
            0,
            "aborting a handle must unwind its effect frames"
        );
    }
}

static CAPTURE_RELEASES: AtomicUsize = AtomicUsize::new(0);

extern "C" fn release_capture(payload: *mut c_void) {
    unsafe { drop(Box::from_raw(payload.cast::<CString>())) };
    CAPTURE_RELEASES.fetch_add(1, Ordering::Relaxed);
}

extern "C" fn normal_owned_target(_scope: *mut c_void, _env: *mut c_void) -> *mut c_void {
    unsafe { reml_box_i64(42) }
}

extern "C" fn aborting_owned_target(scope: *mut c_void, env: *mut c_void) -> *mut c_void {
    let name = unsafe { &*reml_foreign_owner_payload(env).cast::<CString>() };
    aborting_target(scope, name.as_ptr().cast_mut().cast())
}

#[test]
fn owned_handler_capture_is_released_on_return_and_abort() {
    let mut stack_base = 0_u8;
    let initial = CAPTURE_RELEASES.load(Ordering::Relaxed);
    unsafe {
        reml_effect_stack_set_stack_base((&mut stack_base as *mut u8).cast());
        for (index, target) in [
            normal_owned_target as extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void,
            aborting_owned_target,
        ]
        .into_iter()
        .enumerate()
        {
            let name = Box::new(CString::new("Abort::raise").unwrap());
            let owner =
                reml_foreign_owner_new(Box::into_raw(name).cast(), release_capture as *mut c_void);
            let result = reml_effect_handle_run_owned_v1(target, owner);
            assert_eq!(reml_unbox_i64(result), 42);
            dec_ref(result);
            assert_eq!(
                CAPTURE_RELEASES.load(Ordering::Relaxed),
                initial + index + 1
            );
        }
    }
}
