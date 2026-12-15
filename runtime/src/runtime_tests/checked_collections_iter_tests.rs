use super::{
    dec_ref, inc_ref, reml_adt_payload, reml_box_i64, reml_foreign_owner_new,
    reml_foreign_owner_payload, reml_get_type_tag, reml_is_ctor_tag,
    reml_runtime_collections_iter_checked_from_v1,
    reml_runtime_collections_iter_collect_checked_v1, reml_runtime_collections_iter_release_v1,
    reml_unbox_string, runtime_box_iter_values, runtime_box_iter_values_owned,
    runtime_collect_ptr_list, runtime_list_push_back_owned_local, runtime_string_from_abi,
    with_checked_iter_values, Iter_u002Ecollect_list, List_u002Eempty, RemlRecord, REML_TAG_RECORD,
    REML_TAG_STRING, RESULT_TAG_ERR,
};
use crate::buffer_abi::{
    reml_buffer_get_v1, reml_buffer_len_checked_v1, reml_std_collections_iter_collect_buffer_v1,
};
use crate::collections_container_abi::{
    reml_iter_collect_list_propagating, reml_iter_collect_set_propagating,
    reml_std_collections_iter_collect_set_export,
};
use crate::collections_error_abi::runtime_read_iterator_collector_audit;
use crate::collections_map_abi::runtime_map_entries;
use crate::collections_set_abi::runtime_set_values;
use std::cell::Cell;
use std::ffi::c_void;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

thread_local! {
    static CHILD_RELEASES: Cell<usize> = const { Cell::new(0) };
}

const COLLECT_LIST: [extern "C" fn(*mut c_void) -> *mut c_void; 2] =
    [Iter_u002Ecollect_list, reml_iter_collect_list_propagating];

unsafe extern "C" fn release_child(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut u8) });
        CHILD_RELEASES.set(CHILD_RELEASES.get() + 1);
    }
}

unsafe extern "C" {
    fn List_u002Eiter(value: *mut c_void) -> *mut c_void;
}

fn error_code(result: crate::abi::AbiResult) -> Vec<u8> {
    unsafe {
        std::slice::from_raw_parts(
            result.error_code.data,
            result.error_code.length.max(0) as usize,
        )
    }
    .to_vec()
}

#[test]
fn checked_iterator_generation_detects_stale_and_double_release() {
    let legacy = runtime_box_iter_values(vec![std::ptr::null_mut()]);
    let handle = reml_runtime_collections_iter_checked_from_v1(legacy);
    assert_eq!(handle.status, 0);
    assert_eq!(
        reml_runtime_collections_iter_collect_checked_v1(handle.handle).status,
        0
    );

    let stale = crate::abi::AbiOwnedHandle {
        pointer: handle.handle.pointer,
        generation: handle.handle.generation.saturating_add(1),
    };
    let generation_error = reml_runtime_collections_iter_release_v1(stale);
    assert_eq!(
        error_code(generation_error),
        b"runtime.abi.handle_generation_mismatch"
    );

    assert_eq!(
        reml_runtime_collections_iter_release_v1(handle.handle).status,
        0
    );
    let released = reml_runtime_collections_iter_release_v1(handle.handle);
    assert_eq!(error_code(released), b"runtime.abi.handle_released");

    unsafe { dec_ref(legacy) };
}

#[test]
fn last_materialized_iter_owner_releases_each_owned_element_once() {
    CHILD_RELEASES.set(0);
    let payload = Box::into_raw(Box::new(7_u8)) as *mut c_void;
    let child = unsafe { reml_foreign_owner_new(payload, release_child as *mut c_void) };
    let iter = runtime_box_iter_values_owned(vec![child]);

    unsafe { inc_ref(iter) };
    unsafe { dec_ref(iter) };
    assert_eq!(CHILD_RELEASES.get(), 0);
    unsafe { dec_ref(iter) };
    assert_eq!(CHILD_RELEASES.get(), 1);
}

#[test]
fn collect_list_owns_elements_independently_of_source_and_iter() {
    for collect in COLLECT_LIST {
        CHILD_RELEASES.set(0);
        let mut list = unsafe { List_u002Eempty() };
        for value in [1_u8, 2, 3] {
            let payload = Box::into_raw(Box::new(value)) as *mut c_void;
            let child = unsafe { reml_foreign_owner_new(payload, release_child as *mut c_void) };
            list = unsafe { runtime_list_push_back_owned_local(list, child) };
            unsafe { dec_ref(child) };
        }

        let iter = unsafe { List_u002Eiter(list) };
        unsafe { dec_ref(list) };
        let collected = collect(iter);
        assert!(unsafe { reml_is_ctor_tag(collected, 0) });
        let outcome = unsafe { &*reml_adt_payload(collected).cast::<RemlRecord>() };
        assert_eq!(outcome.field_count, 2);
        let fields = unsafe { std::slice::from_raw_parts(outcome.values, 2) };
        assert_eq!(unsafe { reml_get_type_tag(fields[1]) }, REML_TAG_RECORD);
        let audit = unsafe { &*fields[1].cast::<RemlRecord>() };
        assert_eq!(audit.field_count, 4);
        let audit = unsafe { std::slice::from_raw_parts(audit.values, 4) };
        assert!(audit[..3].iter().all(|value| value.is_null()));
        assert_eq!(unsafe { runtime_map_entries(audit[3]) }, Some(Vec::new()));

        unsafe { dec_ref(iter) };
        assert_eq!(CHILD_RELEASES.get(), 0);
        let values = unsafe { runtime_collect_ptr_list(fields[0]) };
        assert_eq!(values.len(), 3);
        for (value, expected) in values.into_iter().zip([1_u8, 2, 3]) {
            assert_eq!(
                unsafe { *reml_foreign_owner_payload(value).cast::<u8>() },
                expected
            );
        }
        unsafe { dec_ref(collected) };
        assert_eq!(CHILD_RELEASES.get(), 3);
    }
}

#[test]
fn collect_list_returns_an_owned_stable_error_for_invalid_input() {
    let invalid = unsafe { reml_box_i64(42) };
    for collect in COLLECT_LIST {
        let collected = collect(invalid);
        assert!(unsafe { reml_is_ctor_tag(collected, RESULT_TAG_ERR) });
        let error = unsafe { reml_adt_payload(collected) };
        assert_eq!(unsafe { reml_get_type_tag(error) }, REML_TAG_RECORD);
        let error = unsafe { &*error.cast::<RemlRecord>() };
        assert_eq!(error.field_count, 6);
        let fields = unsafe { std::slice::from_raw_parts(error.values, 6) };
        assert!(unsafe { reml_is_ctor_tag(fields[0], 4) });
        assert_eq!(unsafe { reml_get_type_tag(fields[1]) }, REML_TAG_STRING);
        assert_eq!(
            unsafe { runtime_string_from_abi(reml_unbox_string(fields[1])) },
            "collections.iter.invalid_input"
        );
        assert_eq!(unsafe { reml_get_type_tag(fields[3]) }, REML_TAG_RECORD);
        unsafe { dec_ref(collected) };
    }
    unsafe { dec_ref(invalid) };
}

#[test]
fn collect_list_returns_empty_success_for_null_input() {
    for collect in COLLECT_LIST {
        let collected = collect(std::ptr::null_mut());
        assert!(unsafe { reml_is_ctor_tag(collected, 0) });
        let outcome = unsafe { &*reml_adt_payload(collected).cast::<RemlRecord>() };
        assert_eq!(outcome.field_count, 2);
        assert!(unsafe { (*outcome.values).is_null() });
        unsafe { dec_ref(collected) };
    }
}

#[test]
fn collect_buffer_keeps_each_owner_until_the_buffer_is_released() {
    use crate::buffer_abi::{reml_buffer_from_iter_checked_v1, reml_buffer_get_v1};

    CHILD_RELEASES.set(0);
    let items = (0_u8..9)
        .map(|value| {
            let payload = Box::into_raw(Box::new(value)).cast();
            unsafe { reml_foreign_owner_new(payload, release_child as *mut c_void) }
        })
        .collect();
    let iter = runtime_box_iter_values_owned(items);
    let result = unsafe { reml_buffer_from_iter_checked_v1(iter) };
    assert!(unsafe { reml_is_ctor_tag(result, 0) });
    unsafe { dec_ref(iter) };
    assert_eq!(CHILD_RELEASES.get(), 0);
    let buffer = unsafe { reml_adt_payload(result) };
    for expected in 0_u8..9 {
        let mut element = std::ptr::null_mut();
        assert!(unsafe { reml_buffer_get_v1(buffer, i64::from(expected), &mut element) });
        assert_eq!(
            unsafe { *reml_foreign_owner_payload(element).cast::<u8>() },
            expected
        );
        unsafe { dec_ref(element) };
    }
    assert_eq!(CHILD_RELEASES.get(), 0);
    unsafe { dec_ref(result) };
    assert_eq!(CHILD_RELEASES.get(), 9);
}

#[test]
fn collect_buffer_preserves_order_element_ownership_and_audit() {
    CHILD_RELEASES.set(0);
    let values = (0_u8..9)
        .map(|value| {
            let payload = Box::into_raw(Box::new(value)).cast();
            unsafe { reml_foreign_owner_new(payload, release_child as *mut c_void) }
        })
        .collect();
    let iter = runtime_box_iter_values_owned(values);
    unsafe {
        #[cfg(feature = "iter_ffi_exports")]
        {
            use crate::collections_error_abi::runtime_box_iterator_collector_audit;
            use reml_contracts::stdlib::IteratorCollectorAudit;

            let source = IteratorCollectorAudit {
                audit_id: Some("collect-buffer/test".into()),
                change_set: Some(serde_json::json!({"step": 2})),
                capability: Some("test.read".into()),
                metadata:
                    serde_json::json!({"source.label": "test", "collector.items_accepted": 37})
                        .as_object()
                        .unwrap()
                        .clone(),
            };
            let audit = runtime_box_iterator_collector_audit(source);
            crate::prelude::iter::ffi::merge_iterator_collector_audit(iter, audit);
            dec_ref(audit);
        }

        let result = reml_std_collections_iter_collect_buffer_v1(iter);
        assert!(reml_is_ctor_tag(result, 0));
        dec_ref(iter);
        assert_eq!(CHILD_RELEASES.get(), 0);
        let outcome = &*reml_adt_payload(result).cast::<RemlRecord>();
        assert_eq!(outcome.field_count, 2);
        let buffer = *outcome.values;
        assert_eq!(reml_buffer_len_checked_v1(buffer), 9);
        for expected in 0_u8..9 {
            let mut value = std::ptr::null_mut();
            assert!(reml_buffer_get_v1(buffer, i64::from(expected), &mut value));
            assert_eq!(*reml_foreign_owner_payload(value).cast::<u8>(), expected);
            dec_ref(value);
        }
        let audit = runtime_read_iterator_collector_audit(*outcome.values.add(1)).unwrap();
        assert_eq!(audit.metadata["collector.items_accepted"], 9);
        #[cfg(feature = "iter_ffi_exports")]
        {
            assert_eq!(audit.audit_id.as_deref(), Some("collect-buffer/test"));
            assert_eq!(audit.change_set, Some(serde_json::json!({"step": 2})));
            assert_eq!(audit.capability.as_deref(), Some("test.read"));
            assert_eq!(audit.metadata["source.label"], "test");
        }
        dec_ref(result);
    }
    assert_eq!(CHILD_RELEASES.get(), 9);
}

#[test]
fn collect_buffer_distinguishes_empty_and_invalid_input() {
    unsafe {
        let empty = reml_std_collections_iter_collect_buffer_v1(std::ptr::null_mut());
        assert!(reml_is_ctor_tag(empty, 0));
        let outcome = &*reml_adt_payload(empty).cast::<RemlRecord>();
        assert_eq!(reml_buffer_len_checked_v1(*outcome.values), 0);
        let audit = runtime_read_iterator_collector_audit(*outcome.values.add(1)).unwrap();
        assert_eq!(audit.metadata["collector.items_accepted"], 0);
        dec_ref(empty);

        let invalid = reml_box_i64(42);
        let rejected = reml_std_collections_iter_collect_buffer_v1(invalid);
        assert!(reml_is_ctor_tag(rejected, RESULT_TAG_ERR));
        let error = &*reml_adt_payload(rejected).cast::<RemlRecord>();
        assert_eq!(error.field_count, 6);
        assert!(reml_is_ctor_tag(*error.values, 4));
        let audit = runtime_read_iterator_collector_audit(*error.values.add(3)).unwrap();
        assert_eq!(audit.metadata["collector.items_accepted"], 0);
        dec_ref(rejected);
        dec_ref(invalid);
    }
}

#[test]
fn collect_set_deduplicates_distinct_string_owners_by_value_and_owns_result() {
    for collect in [
        reml_iter_collect_set_propagating,
        reml_std_collections_iter_collect_set_export,
    ] {
        let values = ["甲", "乙", "甲"]
            .into_iter()
            .map(|value| unsafe { crate::runtime_box_string(value) })
            .collect();
        let iter = runtime_box_iter_values_owned(values);
        let result = collect(iter);
        assert!(unsafe { reml_is_ctor_tag(result, 0) });
        unsafe { dec_ref(iter) };
        let outcome = unsafe { &*reml_adt_payload(result).cast::<RemlRecord>() };
        assert_eq!(outcome.field_count, 2);
        let values = unsafe { runtime_set_values(*outcome.values) }.unwrap();
        let text: Vec<_> = values
            .iter()
            .map(|&value| unsafe { runtime_string_from_abi(reml_unbox_string(value)) })
            .collect();
        assert_eq!(text, ["乙", "甲"]);
        unsafe { dec_ref(result) };
    }
}

#[test]
fn collect_set_distinguishes_empty_and_invalid_input() {
    let invalid = unsafe { reml_box_i64(42) };
    for collect in [
        reml_iter_collect_set_propagating,
        reml_std_collections_iter_collect_set_export,
    ] {
        let empty = collect(std::ptr::null_mut());
        assert!(unsafe { reml_is_ctor_tag(empty, 0) });
        let outcome = unsafe { &*reml_adt_payload(empty).cast::<RemlRecord>() };
        assert_eq!(
            unsafe { runtime_set_values(*outcome.values) },
            Some(&[][..])
        );
        unsafe { dec_ref(empty) };

        let rejected = collect(invalid);
        assert!(unsafe { reml_is_ctor_tag(rejected, RESULT_TAG_ERR) });
        let error = unsafe { &*reml_adt_payload(rejected).cast::<RemlRecord>() };
        assert_eq!(error.field_count, 6);
        assert!(unsafe { reml_is_ctor_tag(*error.values, 4) });
        let message = unsafe { reml_unbox_string(*error.values.add(1)) };
        assert_eq!(
            unsafe { runtime_string_from_abi(message) },
            "collections.iter.collect_set.invalid_input"
        );
        unsafe { dec_ref(rejected) };
    }
    unsafe { dec_ref(invalid) };
}

#[test]
fn checked_iterator_release_waits_for_inflight_borrow() {
    let legacy = runtime_box_iter_values(vec![std::ptr::null_mut()]);
    let handle = reml_runtime_collections_iter_checked_from_v1(legacy);
    assert_eq!(handle.status, 0);
    let pointer = handle.handle.pointer as usize;
    let generation = handle.handle.generation;

    let (borrow_started_tx, borrow_started_rx) = mpsc::channel();
    let (borrow_finish_tx, borrow_finish_rx) = mpsc::channel();
    let borrower = thread::spawn(move || {
        let handle = crate::abi::AbiOwnedHandle {
            pointer: pointer as *mut std::ffi::c_void,
            generation,
        };
        with_checked_iter_values(handle, |_| {
            borrow_started_tx.send(()).expect("borrow start signal");
            borrow_finish_rx.recv().expect("borrow finish signal");
        })
        .is_ok()
    });
    borrow_started_rx
        .recv_timeout(Duration::from_secs(1))
        .expect("borrow should acquire registry lock");

    let (release_started_tx, release_started_rx) = mpsc::channel();
    let (release_done_tx, release_done_rx) = mpsc::channel();
    let releaser = thread::spawn(move || {
        let handle = crate::abi::AbiOwnedHandle {
            pointer: pointer as *mut std::ffi::c_void,
            generation,
        };
        release_started_tx.send(()).expect("release start signal");
        let status = reml_runtime_collections_iter_release_v1(handle).status;
        release_done_tx.send(status).expect("release done signal");
    });
    release_started_rx
        .recv_timeout(Duration::from_secs(1))
        .expect("release thread should start");
    assert!(matches!(
        release_done_rx.recv_timeout(Duration::from_millis(100)),
        Err(mpsc::RecvTimeoutError::Timeout)
    ));

    borrow_finish_tx.send(()).expect("finish borrow");
    assert!(borrower.join().expect("borrow thread"));
    assert_eq!(
        release_done_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("release should finish after borrow"),
        0
    );
    releaser.join().expect("release thread");

    unsafe { dec_ref(legacy) };
}

#[test]
fn checked_iterator_registry_recovers_after_borrow_panic_poisoning() {
    let legacy = runtime_box_iter_values(vec![std::ptr::null_mut()]);
    let handle = reml_runtime_collections_iter_checked_from_v1(legacy);
    assert_eq!(handle.status, 0);

    let panic = crate::abi::catch_abi_unwind(|| {
        let _ = with_checked_iter_values(handle.handle, |_| {
            panic!("checked iterator borrow panic");
        });
    });
    assert!(panic.is_err());

    assert_eq!(
        reml_runtime_collections_iter_collect_checked_v1(handle.handle).status,
        0
    );
    assert_eq!(
        reml_runtime_collections_iter_release_v1(handle.handle).status,
        0
    );

    unsafe { dec_ref(legacy) };
}
