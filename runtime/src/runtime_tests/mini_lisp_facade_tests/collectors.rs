//! Tests collector results, rejection behavior, and ownership.
use super::*;

pub(super) fn p50_list_from_iter_and_insert_return_typed_results() {
    let one = unsafe { reml_box_i64(1) };
    let three = unsafe { reml_box_i64(3) };
    let mut list = unsafe { List_u002Eempty() };
    list = unsafe { runtime_list_push_back_owned_local(list, one) };
    list = unsafe { runtime_list_push_back_owned_local(list, three) };
    unsafe {
        dec_ref(one);
        dec_ref(three);
    }

    let iter = unsafe { List_u002Eiter(list) };
    let converted = reml_std_collections_list_from_iter_export(iter);
    assert!(unsafe { reml_is_ctor_tag(converted, RESULT_TAG_OK) });
    let converted_list = unsafe { reml_adt_payload(converted) };
    assert_eq!(unsafe { collect_i64_list(converted_list) }, vec![1, 3]);

    let two = unsafe { reml_box_i64(2) };
    let inserted = reml_std_collections_list_insert_export(list, 1, two);
    unsafe { dec_ref(two) };
    assert!(unsafe { reml_is_ctor_tag(inserted, RESULT_TAG_OK) });
    assert_eq!(
        unsafe { collect_i64_list(reml_adt_payload(inserted)) },
        vec![1, 2, 3]
    );
    assert_eq!(unsafe { collect_i64_list(list) }, vec![1, 3]);

    let zero = unsafe { reml_box_i64(0) };
    let rejected = reml_std_collections_list_insert_export(list, -1, zero);
    unsafe { dec_ref(zero) };
    assert!(unsafe { reml_is_ctor_tag(rejected, RESULT_TAG_ERR) });
    let bounds = unsafe { reml_adt_payload(rejected) };
    let kind = unsafe { reml_field_access(bounds, c"0".as_ptr()) };
    let index = unsafe { reml_field_access(bounds, c"1".as_ptr()) };
    let length = unsafe { reml_field_access(bounds, c"2".as_ptr()) };
    assert!(unsafe { reml_is_ctor_tag(kind, 0) });
    assert_eq!(unsafe { reml_unbox_i64(index) }, -1);
    assert_eq!(unsafe { reml_unbox_i64(length) }, 2);

    unsafe {
        dec_ref(iter);
        dec_ref(converted);
        dec_ref(inserted);
        dec_ref(rejected);
        dec_ref(list);
    }
}

pub(super) fn p50_iter_chunks_and_windows_return_nested_lists_and_typed_errors() {
    let mut list = unsafe { List_u002Eempty() };
    for value in 1..=5 {
        let boxed = unsafe { reml_box_i64(value) };
        list = unsafe { runtime_list_push_back_owned_local(list, boxed) };
        unsafe { dec_ref(boxed) };
    }

    let chunks_iter = unsafe { List_u002Eiter(list) };
    let chunks = reml_std_collections_iter_chunks_export(chunks_iter, 2);
    assert!(unsafe { reml_is_ctor_tag(chunks, RESULT_TAG_OK) });
    let chunk_owner = unsafe { reml_adt_payload(chunks) };
    let chunk_lists =
        unsafe { runtime_iter_values_from_input(chunk_owner) }.expect("chunks result iter values");
    assert_eq!(chunk_lists.len(), 3);
    assert_eq!(unsafe { collect_i64_list(chunk_lists[0]) }, vec![1, 2]);
    assert_eq!(unsafe { collect_i64_list(chunk_lists[1]) }, vec![3, 4]);
    assert_eq!(unsafe { collect_i64_list(chunk_lists[2]) }, vec![5]);

    let windows_iter = unsafe { List_u002Eiter(list) };
    let windows = reml_std_collections_iter_windows_export(windows_iter, 3);
    assert!(unsafe { reml_is_ctor_tag(windows, RESULT_TAG_OK) });
    let window_owner = unsafe { reml_adt_payload(windows) };
    let window_lists = unsafe { runtime_iter_values_from_input(window_owner) }
        .expect("windows result iter values");
    assert_eq!(window_lists.len(), 3);
    assert_eq!(unsafe { collect_i64_list(window_lists[0]) }, vec![1, 2, 3]);
    assert_eq!(unsafe { collect_i64_list(window_lists[1]) }, vec![2, 3, 4]);
    assert_eq!(unsafe { collect_i64_list(window_lists[2]) }, vec![3, 4, 5]);

    let invalid_iter = unsafe { List_u002Eiter(list) };
    let rejected = reml_std_collections_iter_chunks_export(invalid_iter, 0);
    assert!(unsafe { reml_is_ctor_tag(rejected, RESULT_TAG_ERR) });
    let error = unsafe { reml_adt_payload(rejected) };
    let kind = unsafe { reml_field_access(error, c"0".as_ptr()) };
    assert!(unsafe { reml_is_ctor_tag(kind, 1) });

    unsafe {
        dec_ref(chunks_iter);
        dec_ref(chunks);
        dec_ref(windows_iter);
        dec_ref(windows);
        dec_ref(invalid_iter);
        dec_ref(rejected);
        dec_ref(list);
    }
}

pub(super) fn p50_iter_collect_callback_abi_preserves_limit_error_and_short_circuit() {
    unsafe fn list_and_iter() -> (*mut c_void, *mut c_void) {
        let mut list = unsafe { List_u002Eempty() };
        for value in 1..=3 {
            let boxed = unsafe { reml_box_i64(value) };
            list = unsafe { runtime_list_push_back_owned_local(list, boxed) };
            unsafe { dec_ref(boxed) };
        }
        let iter = unsafe { List_u002Eiter(list) };
        (list, iter)
    }

    let push = unsafe {
        reml_closure_new(
            std::ptr::null_mut(),
            p50_collect_push_callback as *mut c_void,
        )
    };
    let finish = unsafe {
        reml_closure_new(
            std::ptr::null_mut(),
            p50_collect_finish_callback as *mut c_void,
        )
    };

    P50_COLLECT_PUSH_COUNT.store(0, Ordering::SeqCst);
    P50_COLLECT_FAIL_AT.store(-1, Ordering::SeqCst);
    let (list, iter) = unsafe { list_and_iter() };
    let builder = unsafe { reml_box_i64(0) };
    let success =
        reml_std_collections_iter_collect_callbacks_export(iter, builder, 3, push, finish);
    assert!(unsafe { reml_is_ctor_tag(success, RESULT_TAG_OK) });
    let outcome = unsafe { reml_adt_payload(success) };
    let value = unsafe { reml_field_access(outcome, c"0".as_ptr()) };
    assert_eq!(unsafe { reml_unbox_i64(value) }, 3);
    assert_eq!(P50_COLLECT_PUSH_COUNT.load(Ordering::SeqCst), 3);
    unsafe {
        dec_ref(success);
        dec_ref(iter);
        dec_ref(list);
    }

    P50_COLLECT_PUSH_COUNT.store(0, Ordering::SeqCst);
    let (list, iter) = unsafe { list_and_iter() };
    let builder = unsafe { reml_box_i64(0) };
    let limited =
        reml_std_collections_iter_collect_callbacks_export(iter, builder, 2, push, finish);
    assert!(unsafe { reml_is_ctor_tag(limited, RESULT_TAG_ERR) });
    let error = unsafe { reml_adt_payload(limited) };
    let kind = unsafe { reml_field_access(error, c"0".as_ptr()) };
    assert!(unsafe { reml_is_ctor_tag(kind, 1) });
    assert_eq!(P50_COLLECT_PUSH_COUNT.load(Ordering::SeqCst), 2);
    unsafe {
        dec_ref(limited);
        dec_ref(iter);
        dec_ref(list);
    }

    P50_COLLECT_PUSH_COUNT.store(0, Ordering::SeqCst);
    P50_COLLECT_FAIL_AT.store(1, Ordering::SeqCst);
    let (list, iter) = unsafe { list_and_iter() };
    let builder = unsafe { reml_box_i64(0) };
    let rejected =
        reml_std_collections_iter_collect_callbacks_export(iter, builder, 3, push, finish);
    assert!(unsafe { reml_is_ctor_tag(rejected, RESULT_TAG_ERR) });
    let error = unsafe { reml_adt_payload(rejected) };
    let kind = unsafe { reml_field_access(error, c"0".as_ptr()) };
    assert!(unsafe { reml_is_ctor_tag(kind, 7) });
    assert_eq!(P50_COLLECT_PUSH_COUNT.load(Ordering::SeqCst), 2);
    P50_COLLECT_FAIL_AT.store(-1, Ordering::SeqCst);
    unsafe {
        dec_ref(rejected);
        dec_ref(iter);
        dec_ref(list);
        dec_ref(push);
        dec_ref(finish);
    }
}

pub(super) fn p50_iter_try_collect_separates_item_and_collector_errors_and_short_circuits() {
    let push = unsafe {
        reml_closure_new(
            std::ptr::null_mut(),
            p50_collect_push_callback as *mut c_void,
        )
    };
    let finish = unsafe {
        reml_closure_new(
            std::ptr::null_mut(),
            p50_collect_finish_callback as *mut c_void,
        )
    };

    P50_COLLECT_PUSH_COUNT.store(0, Ordering::SeqCst);
    P50_COLLECT_FAIL_AT.store(-1, Ordering::SeqCst);
    let success_iter = runtime_box_iter_values_owned(vec![
        ok_result(unsafe { reml_box_i64(1) }),
        ok_result(unsafe { reml_box_i64(2) }),
    ]);
    let success = reml_std_collections_iter_try_collect_callbacks_export(
        success_iter,
        unsafe { reml_box_i64(0) },
        push,
        finish,
    );
    assert!(unsafe { reml_is_ctor_tag(success, RESULT_TAG_OK) });
    assert_eq!(unsafe { reml_unbox_i64(collect_outcome_value(success)) }, 2);
    assert_eq!(P50_COLLECT_PUSH_COUNT.load(Ordering::SeqCst), 2);
    unsafe {
        dec_ref(success);
        dec_ref(success_iter);
    }

    P50_COLLECT_PUSH_COUNT.store(0, Ordering::SeqCst);
    let item_error = unsafe { reml_result_err_payload(runtime_box_string("item")) };
    let item_error_iter = runtime_box_iter_values_owned(vec![
        ok_result(unsafe { reml_box_i64(1) }),
        item_error,
        ok_result(unsafe { reml_box_i64(99) }),
    ]);
    let item_failure = reml_std_collections_iter_try_collect_callbacks_export(
        item_error_iter,
        unsafe { reml_box_i64(0) },
        push,
        finish,
    );
    assert!(unsafe { reml_is_ctor_tag(item_failure, RESULT_TAG_ERR) });
    let error = unsafe { reml_field_access(reml_adt_payload(item_failure), c"0".as_ptr()) };
    assert!(unsafe { reml_is_ctor_tag(error, 0) });
    assert_eq!(P50_COLLECT_PUSH_COUNT.load(Ordering::SeqCst), 1);
    unsafe {
        dec_ref(item_failure);
        dec_ref(item_error_iter);
    }

    P50_COLLECT_PUSH_COUNT.store(0, Ordering::SeqCst);
    P50_COLLECT_FAIL_AT.store(1, Ordering::SeqCst);
    let collector_iter = runtime_box_iter_values_owned(vec![
        ok_result(unsafe { reml_box_i64(1) }),
        ok_result(unsafe { reml_box_i64(2) }),
        ok_result(unsafe { reml_box_i64(99) }),
    ]);
    let collector_failure = reml_std_collections_iter_try_collect_callbacks_export(
        collector_iter,
        unsafe { reml_box_i64(0) },
        push,
        finish,
    );
    assert!(unsafe { reml_is_ctor_tag(collector_failure, RESULT_TAG_ERR) });
    let error = unsafe { reml_field_access(reml_adt_payload(collector_failure), c"0".as_ptr()) };
    assert!(unsafe { reml_is_ctor_tag(error, 1) });
    assert_eq!(P50_COLLECT_PUSH_COUNT.load(Ordering::SeqCst), 2);
    P50_COLLECT_FAIL_AT.store(-1, Ordering::SeqCst);
    unsafe {
        dec_ref(collector_failure);
        dec_ref(collector_iter);
        dec_ref(push);
        dec_ref(finish);
    }
}

pub(super) fn p50_compatibility_collectors_preserve_container_and_duplicate_key_contracts() {
    unsafe fn integer_list(values: &[i64]) -> *mut c_void {
        let mut list = unsafe { List_u002Eempty() };
        for value in values {
            let boxed = unsafe { reml_box_i64(*value) };
            list = unsafe { runtime_list_push_back_owned_local(list, boxed) };
            unsafe { dec_ref(boxed) };
        }
        list
    }

    unsafe fn pair_list(entries: &[(i64, i64)]) -> *mut c_void {
        let mut list = unsafe { List_u002Eempty() };
        for (key, value) in entries {
            let key = unsafe { reml_box_i64(*key) };
            let value = unsafe { reml_box_i64(*value) };
            let mut fields = [key, value];
            let pair = unsafe { reml_tuple_from(2, fields.as_mut_ptr()) };
            list = unsafe { runtime_list_push_back_owned_local(list, pair) };
            unsafe {
                dec_ref(key);
                dec_ref(value);
                dec_ref(pair);
            }
        }
        list
    }

    unsafe fn assert_duplicate_key(result: *mut c_void, expected: &str) {
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
        let error = unsafe { reml_adt_payload(result) };
        let kind = unsafe { reml_field_access(error, c"0".as_ptr()) };
        let key = unsafe { reml_field_access(error, c"4".as_ptr()) };
        assert!(unsafe { reml_is_ctor_tag(kind, 2) });
        assert_eq!(
            unsafe { runtime_string_from_abi(reml_unbox_string(key)) },
            expected
        );
    }

    let values = unsafe { integer_list(&[1, 2, 2]) };
    let buffer_iter = unsafe { List_u002Eiter(values) };
    let buffer =
        unsafe { crate::buffer_abi::reml_std_collections_iter_collect_buffer_v1(buffer_iter) };
    assert!(unsafe { reml_is_ctor_tag(buffer, RESULT_TAG_OK) });
    let buffer_value = unsafe { collect_outcome_value(buffer) };
    assert_eq!(
        unsafe { crate::buffer_abi::reml_buffer_len_checked_v1(buffer_value) },
        3
    );

    let set_iter = unsafe { List_u002Eiter(values) };
    let set = reml_std_collections_iter_collect_set_export(set_iter);
    assert!(unsafe { reml_is_ctor_tag(set, RESULT_TAG_OK) });
    let set_value = unsafe { collect_outcome_value(set) };
    assert_eq!(unsafe { reml_get_type_tag(set_value) }, REML_TAG_SET);
    assert_eq!(unsafe { runtime_set_values(set_value) }.unwrap().len(), 2);

    let pairs = unsafe { pair_list(&[(1, 10), (2, 20)]) };
    let map_iter = unsafe { List_u002Eiter(pairs) };
    let map = reml_std_collections_iter_collect_map_export(map_iter);
    assert!(unsafe { reml_is_ctor_tag(map, RESULT_TAG_OK) });
    assert_eq!(
        unsafe { reml_get_type_tag(collect_outcome_value(map)) },
        REML_TAG_MAP
    );

    let table_iter = unsafe { List_u002Eiter(pairs) };
    let table = reml_std_collections_iter_collect_table_export(table_iter);
    assert!(unsafe { reml_is_ctor_tag(table, RESULT_TAG_OK) });
    assert_eq!(
        unsafe { reml_get_type_tag(collect_outcome_value(table)) },
        REML_TAG_FOREIGN_OWNER
    );

    let duplicates = unsafe { pair_list(&[(1, 10), (1, 20)]) };
    let duplicate_map_iter = unsafe { List_u002Eiter(duplicates) };
    let duplicate_map = reml_std_collections_iter_collect_map_export(duplicate_map_iter);
    unsafe { assert_duplicate_key(duplicate_map, "1") };
    let duplicate_table_iter = unsafe { List_u002Eiter(duplicates) };
    let duplicate_table = reml_std_collections_iter_collect_table_export(duplicate_table_iter);
    unsafe { assert_duplicate_key(duplicate_table, "1") };

    let invalid = unsafe { integer_list(&[1]) };
    let invalid_iter = unsafe { List_u002Eiter(invalid) };
    let invalid_map = reml_std_collections_iter_collect_map_export(invalid_iter);
    assert!(unsafe { reml_is_ctor_tag(invalid_map, RESULT_TAG_ERR) });

    unsafe {
        for owner in [
            buffer_iter,
            buffer,
            set_iter,
            set,
            values,
            map_iter,
            map,
            table_iter,
            table,
            pairs,
            duplicate_map_iter,
            duplicate_map,
            duplicate_table_iter,
            duplicate_table,
            duplicates,
            invalid_iter,
            invalid_map,
            invalid,
        ] {
            dec_ref(owner);
        }
    }
}
