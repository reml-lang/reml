//! Collector witness callback validation, push and finish operations, and builder ownership.
use super::collections_error_abi::{
    runtime_box_iterator_collector_audit, runtime_collect_error, runtime_collect_error_with_audit,
    runtime_collect_list_error, runtime_read_iterator_collector_audit,
};
use super::collections_iter_owner::runtime_iter_values_from_input;
use super::reml_unbox_bool;
use super::{
    dec_ref, inc_ref, ok_result, reml_adt_new, reml_adt_payload, reml_call_propagating,
    reml_field_access, reml_is_ctor_tag, reml_panic_generation, reml_record_pattern_field,
    reml_result_err_payload, RESULT_TAG_ERR, RESULT_TAG_OK,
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
    try_collect_callbacks(iter_ptr, builder, push, finish, false, false)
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
        false,
        cfg!(feature = "iter_ffi_exports"),
    )
}

/// Applies audit metadata for the selected collector's associated error type.
#[no_mangle]
pub extern "C" fn reml_iter_try_collect_audited(
    iter_ptr: *mut c_void,
    builder: *mut c_void,
    push: *mut c_void,
    finish: *mut c_void,
    standard_error: i64,
    propagating: i64,
) -> *mut c_void {
    try_collect_callbacks(
        iter_ptr,
        builder,
        push,
        finish,
        standard_error == 1,
        propagating == 1 && cfg!(feature = "iter_ffi_exports"),
    )
}

fn try_collect_callbacks(
    iter_ptr: *mut c_void,
    builder: *mut c_void,
    push: *mut c_void,
    finish: *mut c_void,
    standard_error: bool,
    propagating: bool,
) -> *mut c_void {
    let mut callbacks = CollectorCallbacks {
        builder,
        push,
        finish,
    };
    let mut progress = TryCollectProgress {
        iter: iter_ptr,
        accepted: 0,
        standard_error,
    };
    if !callbacks.valid() {
        callbacks.release_builder();
        return progress.iterator_error("Iter.try_collect requires builder push/finish callbacks");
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
                |item| match try_collect_step(&mut callbacks, item, checkpoint, &mut progress) {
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
                return progress.iterator_error("Iter.try_collect received an invalid iterator");
            }
            Err(failure) => {
                callbacks.release_builder();
                let error = super::collections_error_abi::runtime_iter_source_error(
                    *failure,
                    "Iter.try_collect input iterator failed",
                );
                return progress.wrap_iterator_error(error);
            }
        }
    }
    #[cfg(not(feature = "iter_ffi_exports"))]
    {
        let Some(values) = (unsafe { runtime_iter_values_from_input(iter_ptr) }) else {
            callbacks.release_builder();
            return progress.iterator_error("Iter.try_collect received an invalid iterator");
        };
        for item in values {
            if let Err(error) = try_collect_step(&mut callbacks, item, checkpoint, &mut progress) {
                return error;
            }
        }
    }
    try_collect_finish_result(&progress, &mut callbacks, checkpoint)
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
        let audit = unsafe { reml_field_access(outcome, c"1".as_ptr()) };
        let result = unsafe {
            runtime_collect_error_with_audit(
                CAPACITY_OVERFLOW_TAG,
                "Iter.collect exceeded configured limit",
                audit,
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

struct TryCollectProgress {
    iter: *mut c_void,
    accepted: u64,
    standard_error: bool,
}

impl TryCollectProgress {
    /// Combines the source audit and the callback report before returning an owned result.
    fn result(&self, value: Result<*mut c_void, *mut c_void>, audit: *mut c_void) -> *mut c_void {
        #[cfg(feature = "iter_ffi_exports")]
        let mut snapshot =
            unsafe { crate::prelude::iter::ffi::iterator_collector_audit(self.iter) }
                .unwrap_or_default();
        #[cfg(not(feature = "iter_ffi_exports"))]
        let mut snapshot = reml_contracts::stdlib::IteratorCollectorAudit::default();
        if let Some(decoded) = runtime_read_iterator_collector_audit(audit) {
            snapshot.merge(decoded);
            #[cfg(feature = "iter_ffi_exports")]
            unsafe {
                crate::prelude::iter::ffi::merge_iterator_collector_audit(self.iter, audit);
            }
        }
        snapshot.set_items_accepted(self.accepted);
        unsafe {
            let audit = runtime_box_iterator_collector_audit(snapshot);
            match value {
                Ok(value) => {
                    inc_ref(value);
                    ok_result(super::runtime_owned_record(vec![value, audit]))
                }
                Err(error) => {
                    reml_result_err_payload(super::runtime_owned_record(vec![error, audit]))
                }
            }
        }
    }

    fn error(&self, tag: i32, payload: *mut c_void, audit: *mut c_void) -> *mut c_void {
        let variant = unsafe { reml_adt_new(tag, payload) };
        self.result(Err(variant), audit)
    }

    fn iterator_error(&self, message: &str) -> *mut c_void {
        let error = unsafe { runtime_collect_error(ITERATOR_FAILURE_TAG, message) };
        self.wrap_iterator_error(error)
    }

    fn wrap_iterator_error(&self, error: *mut c_void) -> *mut c_void {
        let payload = unsafe { reml_adt_payload(error) };
        let audit = unsafe { reml_record_pattern_field(payload, c"audit".as_ptr(), c"3".as_ptr()) };
        let result = self.error(ITER_ERROR_TAG, payload, audit);
        unsafe { dec_ref(error) };
        result
    }
}

fn try_collect_step(
    callbacks: &mut CollectorCallbacks,
    item: *mut c_void,
    checkpoint: Option<u64>,
    progress: &mut TryCollectProgress,
) -> Result<(), *mut c_void> {
    if unsafe { reml_is_ctor_tag(item, RESULT_TAG_ERR) } {
        let payload = unsafe { reml_adt_payload(item) };
        callbacks.release_builder();
        return Err(progress.error(ITEM_ERROR_TAG, payload, std::ptr::null_mut()));
    }
    if !unsafe { reml_is_ctor_tag(item, RESULT_TAG_OK) } {
        callbacks.release_builder();
        return Err(progress.iterator_error("Iter.try_collect item is not a Result value"));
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
        return Err(progress.iterator_error("Iter.try_collect push callback returned null"));
    }
    if unsafe { reml_is_ctor_tag(pushed, RESULT_TAG_ERR) } {
        let payload = unsafe { reml_adt_payload(pushed) };
        let audit = if progress.standard_error
            && crate::native_value_access::p50_record_field(payload, 3, 6).is_some()
        {
            unsafe { reml_record_pattern_field(payload, c"audit".as_ptr(), c"3".as_ptr()) }
        } else {
            std::ptr::null_mut()
        };
        let result = progress.error(COLLECTOR_ERROR_TAG, payload, audit);
        unsafe { dec_ref(pushed) };
        callbacks.release_builder();
        return Err(result);
    }
    if !unsafe { reml_is_ctor_tag(pushed, RESULT_TAG_OK) } {
        unsafe { dec_ref(pushed) };
        callbacks.release_builder();
        return Err(
            progress.iterator_error("Iter.try_collect push callback returned a non-Result value")
        );
    }
    unsafe { dec_ref(pushed) };
    progress.accepted = progress.accepted.saturating_add(1);
    Ok(())
}

fn try_collect_finish_result(
    progress: &TryCollectProgress,
    callbacks: &mut CollectorCallbacks,
    checkpoint: Option<u64>,
) -> *mut c_void {
    let outcome = callbacks.call_finish(checkpoint.is_some());
    callbacks.release_builder();
    if checkpoint.is_some_and(|before| unsafe { reml_panic_generation() != before }) {
        unsafe { dec_ref(outcome) };
        return std::ptr::null_mut();
    }
    if crate::native_value_access::p50_record_field(outcome, 1, 2).is_none() {
        unsafe { dec_ref(outcome) };
        return progress
            .iterator_error("Iter.try_collect finish callback returned an invalid outcome");
    }
    let result = unsafe {
        let value = reml_record_pattern_field(outcome, c"value".as_ptr(), c"0".as_ptr());
        let audit = reml_record_pattern_field(outcome, c"audit".as_ptr(), c"1".as_ptr());
        progress.result(Ok(value), audit)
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
        unsafe {
            crate::runtime_owned_record(vec![
                owner(2),
                crate::runtime_empty_audit_envelope_record(),
            ])
        }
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
            let audit = reml_field_access(payload, c"3".as_ptr());
            let audit = runtime_read_iterator_collector_audit(audit).expect("source audit");
            assert_eq!(
                audit.metadata["iterator.stage.source"],
                "std.collections.list.from_iter"
            );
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

    #[cfg(feature = "iter_ffi_exports")]
    unsafe extern "C" fn finish_with_audit(
        audit: *mut c_void,
        count: i64,
        _args: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(count, 1);
        unsafe {
            inc_ref(audit);
            crate::runtime_owned_record(vec![crate::reml_box_i64(42), audit])
        }
    }

    #[cfg(feature = "iter_ffi_exports")]
    unsafe extern "C" fn finish_with_named_audit(
        audit: *mut c_void,
        count: i64,
        _args: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(count, 1);
        let schema = b"audit\x1fvalue";
        unsafe {
            inc_ref(audit);
            let record = crate::runtime_owned_record(vec![audit, crate::reml_box_i64(42)]);
            crate::reml_source_metadata_register_record(
                record,
                schema.as_ptr(),
                schema.len() as i64,
            );
            record
        }
    }

    #[cfg(feature = "iter_ffi_exports")]
    unsafe extern "C" fn reject_with_captured_result(
        result: *mut c_void,
        count: i64,
        _args: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(count, 2);
        unsafe { inc_ref(result) };
        result
    }

    #[cfg(feature = "iter_ffi_exports")]
    #[test]
    fn try_collect_merges_only_the_selected_standard_collector_error() {
        use crate::collections_error_abi::{
            runtime_box_iterator_collector_audit, runtime_read_iterator_collector_audit,
        };
        use crate::prelude::iter::ffi::{
            iterator_collector_audit, test_iter_effect_labels, test_range_owner,
        };
        use reml_contracts::stdlib::IteratorCollectorAudit;
        use serde_json::json;

        let audit = IteratorCollectorAudit {
            audit_id: Some("failure-audit".into()),
            metadata: serde_json::Map::from_iter([
                ("collector.effect.mem".into(), json!(true)),
                ("collector.effect.mem_bytes".into(), json!(64)),
            ]),
            ..IteratorCollectorAudit::default()
        };
        unsafe {
            let finish = reml_closure_new(std::ptr::null_mut(), finish_with_audit as *mut c_void);
            for (standard_error, item_fails) in [(1, false), (0, false), (1, true)] {
                let record = runtime_box_iterator_collector_audit(audit.clone());
                let rejected = runtime_collect_error_with_audit(7, "push rejected", record);
                dec_ref(record);
                let error = reml_adt_payload(rejected);
                let push = reml_closure_new(rejected, reject_with_captured_result as *mut c_void);
                let item = if item_fails {
                    inc_ref(rejected);
                    rejected
                } else {
                    ok_result(crate::reml_box_i64(1))
                };
                dec_ref(rejected);
                let iter = test_range_owner(0, 0, 1, item);
                let result = reml_iter_try_collect_audited(
                    iter,
                    crate::reml_box_i64(1),
                    push,
                    finish,
                    standard_error,
                    1,
                );
                dec_ref(push);
                assert_eq!(
                    try_error_kind(result),
                    if item_fails {
                        ITEM_ERROR_TAG
                    } else {
                        COLLECTOR_ERROR_TAG
                    }
                );
                let merged = standard_error == 1 && !item_fails;
                assert_eq!(
                    iterator_collector_audit(iter),
                    merged.then(|| audit.clone())
                );
                assert_eq!(
                    test_iter_effect_labels(iter).mem_bytes,
                    if merged { 64 } else { 0 }
                );
                dec_ref(iter);
                assert_eq!(reml_adt_payload(try_result_field(result, c"0")), error);
                let mut failure_audit = if merged {
                    audit.clone()
                } else {
                    Default::default()
                };
                failure_audit.set_items_accepted(0);
                assert_eq!(
                    runtime_read_iterator_collector_audit(try_result_field(result, c"1")),
                    Some(failure_audit),
                );
                let published_audit = reml_field_access(error, c"3".as_ptr());
                assert_eq!(
                    runtime_read_iterator_collector_audit(published_audit),
                    Some(audit.clone())
                );
                dec_ref(result);
            }
            dec_ref(finish);
        }
    }

    #[cfg(feature = "iter_ffi_exports")]
    #[test]
    fn try_collect_keeps_finish_audit_after_releasing_the_outcome() {
        use crate::collections_error_abi::runtime_box_iterator_collector_audit;
        use crate::collections_iter_abi::reml_std_collections_iter_take_export;
        use crate::prelude::iter::ffi::{
            iterator_collector_audit, test_iter_effect_labels, test_range_owner,
        };
        use reml_contracts::stdlib::IteratorCollectorAudit;
        use serde_json::json;

        unsafe {
            let rust_iter = test_range_owner(2, 0, 1, std::ptr::null_mut());
            let c_iter = crate::List_u002Eiter(std::ptr::null_mut());
            let other = crate::runtime_box_iter_values_owned(Vec::new());
            let push = reml_closure_new(std::ptr::null_mut(), push as *mut c_void);
            assert!(iterator_collector_audit(other).is_none());
            for iter in [rust_iter, c_iter, other] {
                let earlier = reml_std_collections_iter_take_export(iter, 0);
                for (id, bytes, mem) in [("first", 16, true), ("second", 32, false)] {
                    let audit = runtime_box_iterator_collector_audit(IteratorCollectorAudit {
                        audit_id: Some(id.into()),
                        change_set: Some(json!({ "batch": id })),
                        capability: (id == "second").then(|| "collect".into()),
                        metadata: json!({
                            "collector.effect.mem": mem,
                            "collector.effect.mem_bytes": bytes,
                            "batch": [id, bytes],
                        })
                        .as_object()
                        .unwrap()
                        .clone(),
                    });
                    let code = if id == "first" {
                        finish_with_audit as *mut c_void
                    } else {
                        finish_with_named_audit as *mut c_void
                    };
                    let finish = reml_closure_new(audit, code);
                    dec_ref(audit);
                    let value = reml_iter_try_collect_propagating(
                        iter,
                        crate::reml_box_i64(1),
                        push,
                        finish,
                    );
                    assert!(reml_is_ctor_tag(value, RESULT_TAG_OK));
                    assert_eq!(crate::reml_unbox_i64(try_result_field(value, c"0")), 42);
                    let observed =
                        runtime_read_iterator_collector_audit(try_result_field(value, c"1"))
                            .expect("successful collection publishes audit");
                    assert_eq!(observed.metadata["collector.items_accepted"], json!(0));
                    assert_eq!(observed.audit_id.as_deref(), Some("first"));
                    assert_eq!(
                        observed.metadata["collector.effect.mem_bytes"],
                        json!(if id == "first" { 16 } else { 48 })
                    );
                    dec_ref(value);
                    dec_ref(finish);
                }
                let expected = IteratorCollectorAudit {
                    audit_id: Some("first".into()),
                    change_set: Some(json!({ "batch": "first" })),
                    capability: Some("collect".into()),
                    metadata: json!({
                        "collector.effect.mem": true,
                        "collector.effect.mem_bytes": 48,
                        "batch": ["second", 32],
                    })
                    .as_object()
                    .unwrap()
                    .clone(),
                };
                assert_eq!(iterator_collector_audit(iter).unwrap(), expected);
                assert!(iterator_collector_audit(earlier).is_none());
                let derived = reml_std_collections_iter_take_export(iter, 0);
                assert_eq!(iterator_collector_audit(derived).unwrap(), expected);
                if iter == rust_iter {
                    let effects = test_iter_effect_labels(iter);
                    assert!(effects.mem);
                    assert_eq!(effects.mem_bytes, 48);
                } else {
                    let mapped = crate::collections_iter_abi::Iter_u002Emap(iter, push);
                    assert_eq!(iterator_collector_audit(mapped).unwrap(), expected);
                    let effects = test_iter_effect_labels(mapped);
                    assert!(effects.mem);
                    assert_eq!(effects.mem_bytes, 48);
                    dec_ref(mapped);
                }
                // The derived value retains its own audit data after the original owner's final release.
                dec_ref(iter);
                assert_eq!(iterator_collector_audit(derived).unwrap(), expected);
                if iter != rust_iter {
                    // Look up the address as a registry key.
                    assert!(
                        crate::audit_context_abi::runtime_audit_context_sidecar(iter).is_none()
                    );
                }
                dec_ref(derived);
                dec_ref(earlier);
            }
            dec_ref(push);
        }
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
                    let fields = crate::p50_errors_record_fields(payload, 6).unwrap();
                    let reported =
                        runtime_read_iterator_collector_audit(try_result_field(result, c"1"))
                            .expect("iterator failure publishes audit");
                    assert_eq!(
                        reported.metadata["collector.items_accepted"],
                        serde_json::json!(u64::from(has_item))
                    );
                    assert_eq!(
                        reported.metadata["collections.error_kind"],
                        "iterator_failure"
                    );
                    assert!(reml_is_ctor_tag(fields[0], ITERATOR_FAILURE_TAG));
                    assert_eq!(
                        crate::capability_abi_decode::capability_abi_string_from_ptr(fields[2])
                            .as_deref(),
                        Some(detail)
                    );
                    let audit = crate::p50_errors_record_fields(fields[3], 4).unwrap();
                    assert_eq!(
                        crate::capability_abi_decode::capability_abi_string_from_ptr(audit[2])
                            .as_deref(),
                        Some("iter.builtin")
                    );
                    for (key, expected) in [
                        ("collections.error_kind", "iterator_failure"),
                        ("iterator.kind", "builtin_iter"),
                        ("iterator.stage.required", "stable"),
                        ("iterator.stage.mode", "exact"),
                        ("iterator.stage.actual", "stable"),
                        ("iterator.stage.source", "std.collections.iter.try_collect"),
                    ] {
                        let name = crate::runtime_box_string(key);
                        let value = crate::reml_std_collections_map_get_export(audit[3], name);
                        assert_eq!(
                            crate::runtime_json_from_value(value)
                                .unwrap()
                                .as_serde()
                                .as_str(),
                            Some(expected)
                        );
                        dec_ref(value);
                        dec_ref(name);
                    }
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
