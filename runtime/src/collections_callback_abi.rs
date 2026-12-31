//! Collector witness callback validation, push and finish operations, and builder ownership.
use super::collections_error_abi::{runtime_collect_error, runtime_collect_list_error};
use super::collections_iter_owner::runtime_iter_values_from_input;
#[cfg(test)]
use super::reml_field_access;
use super::reml_unbox_bool;
use super::{
    dec_ref, inc_ref, ok_result, reml_adt_new, reml_adt_payload, reml_call_propagating,
    reml_is_ctor_tag, reml_panic_generation, reml_record_pattern_field, reml_result_err_payload,
    RESULT_TAG_ERR, RESULT_TAG_OK,
};
use std::ffi::c_void;

/// Static witness callback ABI for `Iter.collect`.
///
/// The compiler passes `push` and `finish` as closures from the selected `Collector` witness.
/// Module-local dictionary tags stay private. This call consumes the builder.
#[export_name = "reml_std_collections_iter_collect_callbacks"]
pub extern "C" fn reml_std_collections_iter_collect_callbacks_export(
    iter_ptr: *mut c_void,
    builder: *mut c_void,
    limit: i64,
    push: *mut c_void,
    finish: *mut c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        let mut callbacks = CollectorCallbacks {
            builder,
            push,
            finish,
        };
        let (limit, values) = match prepare_collect_input(iter_ptr, limit, &mut callbacks) {
            Ok(input) => input,
            Err(error) => return error,
        };
        for (index, value) in values.into_iter().enumerate() {
            if index >= limit {
                return collect_limit_result(&mut callbacks);
            }
            if let Err(error) = collect_push_step(&mut callbacks, value) {
                return error;
            }
        }
        collect_finish_result(&mut callbacks)
    })
}

/// Static witness callback ABI for `Iter.try_collect`.
///
/// Consumes the builder and maps item and collector errors to distinct variants.
#[export_name = "reml_std_collections_iter_try_collect_callbacks"]
pub extern "C" fn reml_std_collections_iter_try_collect_callbacks_export(
    iter_ptr: *mut c_void,
    builder: *mut c_void,
    push: *mut c_void,
    finish: *mut c_void,
) -> *mut c_void {
    try_collect_callbacks(iter_ptr, builder, push, finish, false)
}

/// Detects iteration or witness panics, releases the builder, and propagates the panic to the caller.
#[no_mangle]
pub extern "C" fn reml_iter_try_collect_propagating(
    iter_ptr: *mut c_void,
    builder: *mut c_void,
    push: *mut c_void,
    finish: *mut c_void,
) -> *mut c_void {
    try_collect_callbacks(
        iter_ptr,
        builder,
        push,
        finish,
        cfg!(feature = "iter_ffi_exports"),
    )
}

fn try_collect_callbacks(
    iter_ptr: *mut c_void,
    builder: *mut c_void,
    push: *mut c_void,
    finish: *mut c_void,
    propagating: bool,
) -> *mut c_void {
    let mut callbacks = CollectorCallbacks {
        builder,
        push,
        finish,
    };
    if !callbacks.valid() {
        callbacks.release_builder();
        return iterator_error("Iter.try_collect requires builder push/finish callbacks");
    }
    let checkpoint = propagating.then(|| unsafe { reml_panic_generation() });
    #[cfg(feature = "iter_ffi_exports")]
    {
        use std::ops::ControlFlow;
        let visited = unsafe {
            crate::prelude::iter::ffi::visit_iter_with_errors(
                iter_ptr,
                propagating,
                "std.collections.iter.try_collect",
                |item| match try_collect_step(&mut callbacks, item, checkpoint) {
                    Ok(()) => ControlFlow::Continue(()),
                    Err(result) => ControlFlow::Break(result),
                },
            )
        };
        match visited {
            Ok(Some(ControlFlow::Continue(()))) => {}
            Ok(Some(ControlFlow::Break(result))) => {
                callbacks.release_builder();
                return result;
            }
            Ok(None) => {
                callbacks.release_builder();
                return iterator_error("Iter.try_collect received an invalid iterator");
            }
            Err(failure) => {
                callbacks.release_builder();
                let error = super::collections_error_abi::runtime_iter_source_error(
                    *failure,
                    "Iter.try_collect input iterator failed",
                );
                return wrap_iterator_error(error);
            }
        }
    }
    #[cfg(not(feature = "iter_ffi_exports"))]
    {
        let Some(values) = (unsafe { runtime_iter_values_from_input(iter_ptr) }) else {
            callbacks.release_builder();
            return iterator_error("Iter.try_collect received an invalid iterator");
        };
        for item in values {
            if let Err(error) = try_collect_step(&mut callbacks, item, checkpoint) {
                return error;
            }
        }
    }
    try_collect_finish_result(&mut callbacks, checkpoint)
}

const CAPACITY_OVERFLOW_TAG: i32 = 1;
const ITERATOR_FAILURE_TAG: i32 = 4;
const ITEM_ERROR_TAG: i32 = 0;
const COLLECTOR_ERROR_TAG: i32 = 1;
const ITER_ERROR_TAG: i32 = 2;

// The call consumes the builder, and push and finish borrow it. Release it explicitly
// in each ABI path at the required point relative to diagnostics and retaining the result.
struct CollectorCallbacks {
    builder: *mut c_void,
    push: *mut c_void,
    finish: *mut c_void,
}

impl CollectorCallbacks {
    fn valid(&self) -> bool {
        !self.builder.is_null() && !self.push.is_null() && !self.finish.is_null()
    }

    fn release_builder(&mut self) {
        if !self.builder.is_null() {
            unsafe { dec_ref(self.builder) };
            self.builder = std::ptr::null_mut();
        }
    }

    fn call_push(&self, value: *mut c_void, propagating: bool) -> *mut c_void {
        let mut arguments = [self.builder, value];
        call_collector_witness(self.push, &mut arguments, propagating)
    }

    fn call_finish(&self, propagating: bool) -> *mut c_void {
        let mut arguments = [self.builder];
        call_collector_witness(self.finish, &mut arguments, propagating)
    }
}

fn call_collector_witness(
    closure: *mut c_void,
    arguments: &mut [*mut c_void],
    propagating: bool,
) -> *mut c_void {
    if propagating {
        unsafe { reml_call_propagating(closure, arguments.len() as i64, arguments.as_mut_ptr()) }
    } else {
        unsafe { crate::callback::call(closure, arguments) }
    }
}

fn prepare_collect_input(
    iter_ptr: *mut c_void,
    limit: i64,
    callbacks: &mut CollectorCallbacks,
) -> Result<(usize, Vec<*mut c_void>), *mut c_void> {
    if !callbacks.valid() {
        callbacks.release_builder();
        return Err(unsafe {
            runtime_collect_error(
                ITERATOR_FAILURE_TAG,
                "Iter.collect requires builder push/finish callbacks",
            )
        });
    }
    let Ok(limit) = usize::try_from(limit) else {
        callbacks.release_builder();
        return Err(unsafe {
            runtime_collect_error(
                CAPACITY_OVERFLOW_TAG,
                "Iter.collect limit must not be negative",
            )
        });
    };
    let Some(values) = (unsafe { runtime_iter_values_from_input(iter_ptr) }) else {
        callbacks.release_builder();
        return Err(unsafe {
            runtime_collect_list_error("collections.iter.collect.invalid_input")
        });
    };
    Ok((limit, values))
}

fn collect_limit_result(callbacks: &mut CollectorCallbacks) -> *mut c_void {
    let outcome = callbacks.call_finish(false);
    let result = if outcome.is_null() {
        unsafe {
            runtime_collect_error(
                CAPACITY_OVERFLOW_TAG,
                "Iter.collect exceeded configured limit",
            )
        }
    } else {
        let result = unsafe {
            runtime_collect_error(
                CAPACITY_OVERFLOW_TAG,
                "Iter.collect exceeded configured limit",
            )
        };
        unsafe { dec_ref(outcome) };
        result
    };
    callbacks.release_builder();
    result
}

fn collect_push_step(
    callbacks: &mut CollectorCallbacks,
    value: *mut c_void,
) -> Result<(), *mut c_void> {
    let pushed = callbacks.call_push(value, false);
    if pushed.is_null() {
        callbacks.release_builder();
        return Err(unsafe {
            runtime_collect_error(
                ITERATOR_FAILURE_TAG,
                "Iter.collect push callback returned null",
            )
        });
    }
    if unsafe { reml_is_ctor_tag(pushed, RESULT_TAG_ERR) } {
        callbacks.release_builder();
        return Err(pushed);
    }
    if !unsafe { reml_is_ctor_tag(pushed, RESULT_TAG_OK) } {
        unsafe { dec_ref(pushed) };
        callbacks.release_builder();
        return Err(unsafe {
            runtime_collect_error(
                ITERATOR_FAILURE_TAG,
                "Iter.collect push callback returned a non-Result value",
            )
        });
    }
    unsafe { dec_ref(pushed) };
    Ok(())
}

fn collect_finish_result(callbacks: &mut CollectorCallbacks) -> *mut c_void {
    let outcome = callbacks.call_finish(false);
    callbacks.release_builder();
    if outcome.is_null() {
        return unsafe {
            runtime_collect_error(
                ITERATOR_FAILURE_TAG,
                "Iter.collect finish callback returned null",
            )
        };
    }
    ok_result(outcome)
}

/// 失敗を `TryCollectError` の選択肢に包み、`CollectFailure` で返す。
fn try_collect_error(tag: i32, payload: *mut c_void) -> *mut c_void {
    unsafe {
        let variant = reml_adt_new(tag, payload);
        reml_result_err_payload(super::runtime_owned_record(vec![variant]))
    }
}

fn iterator_error(message: &str) -> *mut c_void {
    wrap_iterator_error(unsafe { runtime_collect_error(ITERATOR_FAILURE_TAG, message) })
}

fn wrap_iterator_error(error: *mut c_void) -> *mut c_void {
    let result = try_collect_error(ITER_ERROR_TAG, unsafe { reml_adt_payload(error) });
    unsafe { dec_ref(error) };
    result
}

fn try_collect_step(
    callbacks: &mut CollectorCallbacks,
    item: *mut c_void,
    checkpoint: Option<u64>,
) -> Result<(), *mut c_void> {
    if unsafe { reml_is_ctor_tag(item, RESULT_TAG_ERR) } {
        let payload = unsafe { reml_adt_payload(item) };
        callbacks.release_builder();
        return Err(try_collect_error(ITEM_ERROR_TAG, payload));
    }
    if !unsafe { reml_is_ctor_tag(item, RESULT_TAG_OK) } {
        callbacks.release_builder();
        return Err(iterator_error(
            "Iter.try_collect item is not a Result value",
        ));
    }
    let value = unsafe { reml_adt_payload(item) };
    let pushed = callbacks.call_push(value, checkpoint.is_some());
    if checkpoint.is_some_and(|before| unsafe { reml_panic_generation() != before }) {
        unsafe { dec_ref(pushed) };
        callbacks.release_builder();
        return Err(std::ptr::null_mut());
    }
    if pushed.is_null() {
        callbacks.release_builder();
        return Err(iterator_error(
            "Iter.try_collect push callback returned null",
        ));
    }
    if unsafe { reml_is_ctor_tag(pushed, RESULT_TAG_ERR) } {
        let payload = unsafe { reml_adt_payload(pushed) };
        let result = try_collect_error(COLLECTOR_ERROR_TAG, payload);
        unsafe { dec_ref(pushed) };
        callbacks.release_builder();
        return Err(result);
    }
    if !unsafe { reml_is_ctor_tag(pushed, RESULT_TAG_OK) } {
        unsafe { dec_ref(pushed) };
        callbacks.release_builder();
        return Err(iterator_error(
            "Iter.try_collect push callback returned a non-Result value",
        ));
    }
    unsafe { dec_ref(pushed) };
    Ok(())
}

fn try_collect_finish_result(
    callbacks: &mut CollectorCallbacks,
    checkpoint: Option<u64>,
) -> *mut c_void {
    let outcome = callbacks.call_finish(checkpoint.is_some());
    callbacks.release_builder();
    if checkpoint.is_some_and(|before| unsafe { reml_panic_generation() != before }) {
        unsafe { dec_ref(outcome) };
        return std::ptr::null_mut();
    }
    if crate::native_value_access::p50_record_field(outcome, 0, 1).is_none() {
        unsafe { dec_ref(outcome) };
        return iterator_error("Iter.try_collect finish callback returned an invalid outcome");
    }
    let result = unsafe {
        let value = reml_record_pattern_field(outcome, c"value".as_ptr(), c"0".as_ptr());
        inc_ref(value);
        ok_result(super::runtime_owned_record(vec![value]))
    };
    unsafe { dec_ref(outcome) };
    result
}

pub(super) fn runtime_iter_predicate(closure: *mut c_void, value: *mut c_void) -> bool {
    let mut args = [value];
    let result = unsafe { crate::callback::call(closure, &mut args) };
    if result.is_null() {
        return false;
    }
    let matched = unsafe { reml_unbox_bool(result) };
    unsafe { dec_ref(result) };
    matched
}

#[cfg(test)]
mod collector_boundary_tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicBool, AtomicI32, Ordering},
        Mutex,
    };
    static PUSH_MODE: AtomicI32 = AtomicI32::new(0);
    static FINISH_NULL: AtomicBool = AtomicBool::new(false);
    static EVENTS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    unsafe extern "C" {
        fn reml_closure_new(env: *mut c_void, code: *mut c_void) -> *mut c_void;
    }

    unsafe extern "C" fn release_owner(payload: *mut c_void) {
        let id = unsafe { Box::from_raw(payload.cast::<u8>()) };
        EVENTS.lock().unwrap().push(if *id == 1 {
            "builder_release"
        } else {
            "value_release"
        });
    }
    fn owner(id: u8) -> *mut c_void {
        unsafe {
            crate::reml_foreign_owner_new(
                Box::into_raw(Box::new(id)).cast(),
                release_owner as *mut c_void,
            )
        }
    }
    unsafe extern "C" fn push(
        _env: *mut c_void,
        count: i64,
        _args: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(count, 2);
        EVENTS.lock().unwrap().push("push");
        match PUSH_MODE.load(Ordering::SeqCst) {
            1 => std::ptr::null_mut(),
            2 => unsafe { crate::reml_box_i64(9) },
            3 => unsafe { runtime_collect_error(7, "push rejected") },
            _ => ok_result(std::ptr::null_mut()),
        }
    }
    unsafe extern "C" fn finish(
        _env: *mut c_void,
        count: i64,
        _args: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(count, 1);
        EVENTS.lock().unwrap().push("finish");
        if FINISH_NULL.load(Ordering::SeqCst) {
            return std::ptr::null_mut();
        }
        unsafe { crate::runtime_owned_record(vec![owner(2)]) }
    }
    fn reset(mode: i32, null: bool) {
        EVENTS.lock().unwrap().clear();
        PUSH_MODE.store(mode, Ordering::SeqCst);
        FINISH_NULL.store(null, Ordering::SeqCst);
    }
    fn events() -> Vec<&'static str> {
        EVENTS.lock().unwrap().clone()
    }
    fn error_kind(result: *mut c_void) -> i32 {
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
        let record = unsafe { reml_adt_payload(result) };
        let kind = unsafe { reml_field_access(record, c"0".as_ptr()) };
        (0..8)
            .find(|tag| unsafe { reml_is_ctor_tag(kind, *tag) })
            .unwrap()
    }
    fn try_result_field(result: *mut c_void, slot: &std::ffi::CStr) -> *mut c_void {
        unsafe { reml_field_access(reml_adt_payload(result), slot.as_ptr()) }
    }

    #[cfg(feature = "iter_ffi_exports")]
    #[test]
    fn list_from_iter_returns_the_source_failure_after_a_successful_pull() {
        use crate::prelude::iter::ffi::test_range_owner;

        unsafe {
            let source = test_range_owner(i64::MAX - 1, i64::MAX, 2, crate::reml_box_i64(7));
            let result = crate::reml_std_collections_list_from_iter_export(source);
            dec_ref(source);
            assert_eq!(error_kind(result), ITERATOR_FAILURE_TAG);
            let payload = reml_adt_payload(result);
            let detail = reml_field_access(payload, c"2".as_ptr());
            let detail = crate::capability_abi_decode::capability_abi_string_from_ptr(detail)
                .expect("source error detail");
            assert!(detail.contains("RangeOverflow"), "{detail}");
            dec_ref(result);
        }
    }

    fn try_error_kind(result: *mut c_void) -> i32 {
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
        let variant = try_result_field(result, c"0");
        (0..3)
            .find(|tag| unsafe { reml_is_ctor_tag(variant, *tag) })
            .unwrap()
    }

    #[test]
    fn collector_preserves_rejection_and_ownership_order_through_finish() {
        unsafe {
            let push = reml_closure_new(std::ptr::null_mut(), push as *mut c_void);
            let finish = reml_closure_new(std::ptr::null_mut(), finish as *mut c_void);
            reset(0, false);
            let missing = reml_std_collections_iter_collect_callbacks_export(
                std::ptr::null_mut(),
                owner(1),
                -1,
                std::ptr::null_mut(),
                finish,
            );
            assert_eq!(error_kind(missing), 4);
            assert_eq!(events(), ["builder_release"]);
            dec_ref(missing);
            reset(0, false);
            let negative = reml_std_collections_iter_collect_callbacks_export(
                std::ptr::null_mut(),
                owner(1),
                -1,
                push,
                finish,
            );
            assert_eq!(error_kind(negative), 1);
            assert_eq!(events(), ["builder_release"]);
            dec_ref(negative);
            let invalid = crate::reml_box_i64(99);
            reset(0, false);
            let rejected = reml_std_collections_iter_collect_callbacks_export(
                invalid,
                owner(1),
                10,
                push,
                finish,
            );
            assert_eq!(error_kind(rejected), 4);
            assert_eq!(events(), ["builder_release"]);
            dec_ref(rejected);
            dec_ref(invalid);
            for mode in [1, 2, 3] {
                let iter = crate::runtime_box_iter_values_owned(vec![crate::reml_box_i64(1)]);
                reset(mode, false);
                let rejected = reml_std_collections_iter_collect_callbacks_export(
                    iter,
                    owner(1),
                    10,
                    push,
                    finish,
                );
                assert_eq!(error_kind(rejected), if mode == 3 { 7 } else { 4 });
                assert_eq!(events(), ["push", "builder_release"]);
                dec_ref(rejected);
                dec_ref(iter);
            }
            let iter = crate::runtime_box_iter_values_owned(vec![crate::reml_box_i64(1)]);
            reset(0, false);
            let limited =
                reml_std_collections_iter_collect_callbacks_export(iter, owner(1), 0, push, finish);
            assert_eq!(error_kind(limited), 1);
            assert_eq!(events(), ["finish", "value_release", "builder_release"]);
            dec_ref(limited);
            dec_ref(iter);
            reset(0, true);
            let rejected = reml_std_collections_iter_collect_callbacks_export(
                std::ptr::null_mut(),
                owner(1),
                0,
                push,
                finish,
            );
            assert_eq!(error_kind(rejected), 4);
            assert_eq!(events(), ["finish", "builder_release"]);
            dec_ref(rejected);
            for mode in [1, 2, 3] {
                let iter =
                    crate::runtime_box_iter_values_owned(vec![ok_result(crate::reml_box_i64(1))]);
                reset(mode, false);
                let rejected = reml_std_collections_iter_try_collect_callbacks_export(
                    iter,
                    owner(1),
                    push,
                    finish,
                );
                assert_eq!(try_error_kind(rejected), if mode == 3 { 1 } else { 2 });
                assert_eq!(events(), ["push", "builder_release"]);
                dec_ref(rejected);
                dec_ref(iter);
            }
            let iter = crate::runtime_box_iter_values_owned(vec![crate::reml_box_i64(1)]);
            reset(0, false);
            let rejected = reml_std_collections_iter_try_collect_callbacks_export(
                iter,
                owner(1),
                push,
                finish,
            );
            assert_eq!(try_error_kind(rejected), 2);
            assert_eq!(events(), ["builder_release"]);
            dec_ref(rejected);
            dec_ref(iter);
            reset(0, false);
            let failed_item = owner(2);
            let iter =
                crate::runtime_box_iter_values_owned(vec![reml_result_err_payload(failed_item)]);
            let rejected = reml_iter_try_collect_propagating(iter, owner(1), push, finish);
            assert_eq!(try_error_kind(rejected), ITEM_ERROR_TAG);
            assert_eq!(
                reml_adt_payload(try_result_field(rejected, c"0")),
                failed_item
            );
            dec_ref(iter);
            assert_eq!(events(), ["builder_release"]);
            dec_ref(rejected);
            assert_eq!(events(), ["builder_release", "value_release"]);
            reset(0, false);
            let success = reml_std_collections_iter_try_collect_callbacks_export(
                std::ptr::null_mut(),
                owner(1),
                push,
                finish,
            );
            assert!(reml_is_ctor_tag(success, RESULT_TAG_OK));
            assert_eq!(events(), ["finish", "builder_release"]);
            dec_ref(success);
            assert_eq!(events(), ["finish", "builder_release", "value_release"]);
            reset(0, true);
            let rejected = reml_std_collections_iter_try_collect_callbacks_export(
                std::ptr::null_mut(),
                owner(1),
                push,
                finish,
            );
            assert_eq!(try_error_kind(rejected), 2);
            assert_eq!(events(), ["finish", "builder_release"]);
            dec_ref(rejected);

            #[cfg(feature = "iter_ffi_exports")]
            for call in [
                reml_std_collections_iter_try_collect_callbacks_export,
                reml_iter_try_collect_propagating,
            ] {
                use crate::prelude::iter::ffi::test_range_owner;
                for (start, end, step, has_item, detail, expected_events) in [
                    (
                        0,
                        2,
                        0,
                        false,
                        "InvalidRangeStep { step: 0 }",
                        &["builder_release"][..],
                    ),
                    (
                        i64::MAX - 1,
                        i64::MAX,
                        2,
                        true,
                        "RangeOverflow { current: 9223372036854775806, step: 2 }",
                        &["push", "value_release", "builder_release"][..],
                    ),
                ] {
                    reset(0, false);
                    let item = if has_item {
                        ok_result(owner(2))
                    } else {
                        std::ptr::null_mut()
                    };
                    let iter = test_range_owner(start, end, step, item);
                    let result = call(iter, owner(1), push, finish);
                    assert_eq!(events(), expected_events);
                    assert_eq!(try_error_kind(result), ITER_ERROR_TAG);
                    dec_ref(iter);
                    let payload = reml_adt_payload(try_result_field(result, c"0"));
                    let fields = crate::p50_errors_record_fields(payload, 5).unwrap();
                    assert!(reml_is_ctor_tag(fields[0], ITERATOR_FAILURE_TAG));
                    assert_eq!(
                        crate::capability_abi_decode::capability_abi_string_from_ptr(fields[2])
                            .as_deref(),
                        Some(detail)
                    );
                    assert_eq!(
                        crate::capability_abi_decode::capability_abi_string_from_ptr(fields[4])
                            .as_deref(),
                        Some("iter.builtin")
                    );
                    dec_ref(result);
                    assert_eq!(events(), expected_events);
                }

                reset(3, false);
                let iter = test_range_owner(i64::MAX - 1, i64::MAX, 2, ok_result(owner(2)));
                let result = call(iter, owner(1), push, finish);
                assert_eq!(try_error_kind(result), COLLECTOR_ERROR_TAG);
                assert_eq!(events(), ["push", "builder_release", "value_release"]);
                dec_ref(result);
                reset(0, false);
                let result = call(iter, owner(1), push, finish);
                assert_eq!(try_error_kind(result), ITER_ERROR_TAG);
                assert_eq!(events(), ["builder_release"]);
                dec_ref(result);
                dec_ref(iter);
            }
            dec_ref(push);
            dec_ref(finish);
        }
    }
}
