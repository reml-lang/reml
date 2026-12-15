//! Tests list results, rejection behavior, and ownership.
use super::*;

pub(super) fn list_facade_exports_cover_basic_sequence_ops() {
    let mut list = unsafe { List_u002Eempty() };
    assert!(reml_runtime_list_is_empty(list));

    list = unsafe { List_u002Epush_back(list, reml_box_i64(1)) };
    list = unsafe { List_u002Epush_back(list, reml_box_i64(2)) };
    list = unsafe { List_u002Epush_back(list, reml_box_i64(3)) };
    assert!(!reml_runtime_list_is_empty(list));
    assert_eq!(reml_runtime_list_length(list), 3);

    let popped = reml_runtime_list_pop_front(list);
    assert_eq!(unsafe { reml_unbox_i64(reml_tuple_get(popped, 0)) }, 1);
    let tail = unsafe { reml_tuple_get(popped, 1) };
    assert_eq!(unsafe { collect_i64_list(tail) }, vec![2, 3]);

    let reversed = reml_runtime_list_reverse(list);
    assert_eq!(unsafe { collect_i64_list(reversed) }, vec![3, 2, 1]);

    let zipped = reml_runtime_list_zip(list, reversed);
    assert_eq!(reml_runtime_list_length(zipped), 3);
}

pub(super) fn p50_list_any_and_contains_short_circuit_on_first_match() {
    let mut list = unsafe { List_u002Eempty() };
    for value in 1..=4 {
        let boxed = unsafe { reml_box_i64(value) };
        list = unsafe { runtime_list_push_back_owned_local(list, boxed) };
        unsafe { dec_ref(boxed) };
    }
    let predicate = unsafe {
        reml_closure_new(
            std::ptr::null_mut(),
            p50_list_predicate_callback as *mut c_void,
        )
    };
    P50_LIST_PREDICATE_CALL_COUNT.store(0, Ordering::SeqCst);
    assert!(reml_std_collections_list_any_export(list, predicate));
    assert_eq!(P50_LIST_PREDICATE_CALL_COUNT.load(Ordering::SeqCst), 2);
    let needle = unsafe { reml_box_i64(3) };
    assert!(reml_std_collections_list_contains_export(list, needle));
    let missing = unsafe { reml_box_i64(9) };
    assert!(!reml_std_collections_list_contains_export(list, missing));
    unsafe {
        dec_ref(needle);
        dec_ref(missing);
        dec_ref(predicate);
        dec_ref(list);
    }
}

pub(super) fn p50_list_transforms_preserve_tuple_order_and_persistent_ownership() {
    let mut input = unsafe { List_u002Eempty() };
    for value in 1..=3 {
        let boxed = unsafe { reml_box_i64(value) };
        input = unsafe { runtime_list_push_back_owned_local(input, boxed) };
        unsafe { dec_ref(boxed) };
    }
    let closure =
        unsafe { reml_closure_new(std::ptr::null_mut(), p50_list_map_callback as *mut c_void) };
    P50_LIST_MAP_CALL_COUNT.store(0, Ordering::SeqCst);
    let mapped = reml_std_collections_list_map_export(input, closure);
    assert_eq!(P50_LIST_MAP_CALL_COUNT.load(Ordering::SeqCst), 3);
    unsafe { dec_ref(input) };
    assert_eq!(unsafe { collect_i64_list(mapped) }, vec![10, 20, 30]);

    let popped = reml_std_collections_list_pop_back_export(mapped);
    assert!(!popped.is_null());
    unsafe { dec_ref(mapped) };
    assert_eq!(
        unsafe { collect_i64_list(reml_tuple_get(popped, 0)) },
        vec![10, 20]
    );
    assert_eq!(unsafe { reml_unbox_i64(reml_tuple_get(popped, 1)) }, 30);
    assert!(reml_std_collections_list_pop_back_export(std::ptr::null_mut()).is_null());

    let nine = unsafe { reml_box_i64(9) };
    let singleton = reml_std_collections_list_singleton_export(nine);
    unsafe { dec_ref(nine) };
    assert_eq!(unsafe { collect_i64_list(singleton) }, vec![9]);
    let zero = unsafe { reml_box_i64(0) };
    let pushed_front = unsafe { List_u002Epush_front(singleton, zero) };
    unsafe { dec_ref(zero) };
    assert_eq!(unsafe { collect_i64_list(pushed_front) }, vec![0, 9]);
    let ten = unsafe { reml_box_i64(10) };
    let pushed_back = unsafe { List_u002Epush_back(singleton, ten) };
    unsafe { dec_ref(ten) };
    assert_eq!(unsafe { collect_i64_list(pushed_back) }, vec![9, 10]);
    assert_eq!(unsafe { collect_i64_list(singleton) }, vec![9]);

    let reversed = reml_runtime_list_reverse(pushed_back);
    assert_eq!(unsafe { collect_i64_list(reversed) }, vec![10, 9]);
    let range = reml_runtime_list_range(-1, 2);
    assert_eq!(unsafe { collect_i64_list(range) }, vec![-1, 0, 1]);
    let empty_range = reml_runtime_list_range(2, 2);
    assert!(empty_range.is_null());

    unsafe {
        for owner in [
            popped,
            singleton,
            pushed_front,
            pushed_back,
            reversed,
            range,
            closure,
        ] {
            dec_ref(owner);
        }
    }
}

pub(super) fn p50_list_seventh_preserves_generic_closures_option_ownership_and_null_unit() {
    let mut input = unsafe { List_u002Eempty() };
    for value in 1..=4 {
        let boxed = unsafe { reml_box_i64(value) };
        input = unsafe { runtime_list_push_back_owned_local(input, boxed) };
        unsafe { dec_ref(boxed) };
    }
    assert!(!reml_runtime_list_is_empty(input));
    assert!(reml_runtime_list_is_empty(unsafe { List_u002Eempty() }));

    let even =
        unsafe { reml_closure_new(std::ptr::null_mut(), p50_list_even_callback as *mut c_void) };
    P50_LIST_EVEN_CALL_COUNT.store(0, Ordering::SeqCst);
    let filtered = reml_runtime_list_filter(input, even);
    assert_eq!(P50_LIST_EVEN_CALL_COUNT.load(Ordering::SeqCst), 4);
    assert_eq!(unsafe { collect_i64_list(filtered) }, vec![2, 4]);

    P50_LIST_EVEN_CALL_COUNT.store(0, Ordering::SeqCst);
    let found = reml_std_collections_list_find_index_export(input, even);
    assert_eq!(unsafe { reml_unbox_i64(found) }, 1);
    assert_eq!(P50_LIST_EVEN_CALL_COUNT.load(Ordering::SeqCst), 2);
    assert!(reml_std_collections_list_find_index_export(std::ptr::null_mut(), even).is_null());

    let fold =
        unsafe { reml_closure_new(std::ptr::null_mut(), p50_list_fold_callback as *mut c_void) };
    let init = unsafe { reml_box_i64(10) };
    P50_LIST_FOLD_CALL_COUNT.store(0, Ordering::SeqCst);
    let sum = reml_std_collections_list_fold_export(input, init, fold);
    assert_eq!(unsafe { reml_unbox_i64(sum) }, 20);
    assert_eq!(P50_LIST_FOLD_CALL_COUNT.load(Ordering::SeqCst), 4);
    let retained_init = reml_std_collections_list_fold_export(std::ptr::null_mut(), init, fold);
    unsafe { dec_ref(input) };
    assert_eq!(unsafe { reml_unbox_i64(retained_init) }, 10);

    let for_each = unsafe {
        reml_closure_new(
            std::ptr::null_mut(),
            p50_list_for_each_callback as *mut c_void,
        )
    };
    P50_LIST_FOR_EACH_DIGITS.store(0, Ordering::SeqCst);
    assert!(reml_std_collections_list_for_each_export(filtered, for_each).is_null());
    assert_eq!(P50_LIST_FOR_EACH_DIGITS.load(Ordering::SeqCst), 24);

    let second = reml_std_collections_list_get_export(filtered, 1);
    let head = reml_runtime_list_head(filtered);
    assert!(reml_std_collections_list_get_export(filtered, -1).is_null());
    assert!(reml_std_collections_list_get_export(filtered, 2).is_null());
    unsafe { dec_ref(filtered) };
    assert_eq!(unsafe { reml_unbox_i64(second) }, 4);
    assert_eq!(unsafe { reml_unbox_i64(head) }, 2);

    unsafe {
        for owner in [
            found,
            fold,
            init,
            sum,
            retained_init,
            for_each,
            second,
            head,
            even,
        ] {
            dec_ref(owner);
        }
    }
}

pub(super) fn p50_second_list_map_routes_preserve_order_bounds_and_persistent_owners() {
    unsafe fn integer_list(values: &[i64]) -> *mut c_void {
        let mut list = unsafe { List_u002Eempty() };
        for value in values {
            let boxed = unsafe { reml_box_i64(*value) };
            list = unsafe { runtime_list_push_back_owned_local(list, boxed) };
            unsafe { dec_ref(boxed) };
        }
        list
    }

    unsafe fn integer_map(entries: &[(i64, i64)]) -> *mut c_void {
        let mut map = unsafe { Map_u002Eempty_map() };
        for (key, value) in entries {
            let key = unsafe { reml_box_i64(*key) };
            let value = unsafe { reml_box_i64(*value) };
            map = unsafe { runtime_map_insert_borrowed_values_owned_map(map, key, value) };
            unsafe {
                dec_ref(key);
                dec_ref(value);
            }
        }
        map
    }

    let list = unsafe { integer_list(&[10, 20, 30]) };
    assert_eq!(reml_std_collections_list_len_export(list), 3);
    let removed = reml_std_collections_list_remove_export(list, 1);
    assert!(unsafe { reml_is_ctor_tag(removed, RESULT_TAG_OK) });
    let pair = unsafe { reml_adt_payload(removed) };
    assert_eq!(unsafe { reml_unbox_i64(reml_tuple_get(pair, 0)) }, 20);
    assert_eq!(
        unsafe { collect_i64_list(reml_tuple_get(pair, 1)) },
        vec![10, 30]
    );
    let start = unsafe { reml_box_i64(0) };
    let end = unsafe { reml_box_i64(2) };
    let mut range_fields = [start, end];
    let range = unsafe { reml_tuple_from(2, range_fields.as_mut_ptr()) };
    let slice = reml_std_collections_list_slice_export(list, range);
    assert!(unsafe { reml_is_ctor_tag(slice, RESULT_TAG_OK) });
    assert_eq!(
        unsafe { collect_i64_list(reml_adt_payload(slice)) },
        vec![10, 20]
    );
    let invalid_start = unsafe { reml_box_i64(2) };
    let invalid_end = unsafe { reml_box_i64(1) };
    let mut invalid_fields = [invalid_start, invalid_end];
    let invalid_range = unsafe { reml_tuple_from(2, invalid_fields.as_mut_ptr()) };
    let invalid = reml_std_collections_list_slice_export(list, invalid_range);
    assert!(unsafe { reml_is_ctor_tag(invalid, RESULT_TAG_ERR) });
    let invalid_kind = unsafe { reml_field_access(reml_adt_payload(invalid), c"0".as_ptr()) };
    assert!(unsafe { reml_is_ctor_tag(invalid_kind, 2) });
    let iter = reml_std_collections_list_to_iter_export(list);
    assert_eq!(
        unsafe { runtime_iter_values_from_input(iter) }
            .unwrap()
            .into_iter()
            .map(|value| unsafe { reml_unbox_i64(value) })
            .collect::<Vec<_>>(),
        vec![10, 20, 30]
    );

    let base = unsafe { integer_map(&[(2, 20), (1, 10)]) };
    let delta = unsafe { integer_map(&[(3, 30), (2, 5)]) };
    let keys = reml_std_collections_map_keys_export(base);
    let values = reml_std_collections_map_values_export(base);
    let project = |iter| {
        unsafe { runtime_iter_values_from_input(iter) }
            .unwrap()
            .into_iter()
            .map(|value| unsafe { reml_unbox_i64(value) })
            .collect::<Vec<_>>()
    };
    assert_eq!(project(keys), vec![1, 2]);
    assert_eq!(project(values), vec![10, 20]);
    let resolver = unsafe {
        reml_closure_new(
            std::ptr::null_mut(),
            p50_map_resolve_callback as *mut c_void,
        )
    };
    P50_MAP_RESOLVE_COUNT.store(0, Ordering::SeqCst);
    let merged = reml_std_collections_map_merge_export(base, delta, resolver);
    assert_eq!(P50_MAP_RESOLVE_COUNT.load(Ordering::SeqCst), 1);
    let merged_values = reml_std_collections_map_values_export(merged);
    assert_eq!(project(merged_values), vec![10, 25, 30]);
    let key = unsafe { reml_box_i64(2) };
    let removed_map = reml_std_collections_map_remove_export(merged, key);
    assert_eq!(
        unsafe { reml_unbox_i64(reml_tuple_get(removed_map, 0)) },
        25
    );
    let remainder = unsafe { reml_tuple_get(removed_map, 1) };
    let remainder_values = reml_std_collections_map_values_export(remainder);
    assert_eq!(project(remainder_values), vec![10, 30]);

    unsafe {
        for owner in [
            removed,
            range,
            slice,
            invalid_range,
            invalid,
            iter,
            list,
            keys,
            values,
            resolver,
            merged_values,
            removed_map,
            remainder_values,
            merged,
            base,
            delta,
            key,
            start,
            end,
            invalid_start,
            invalid_end,
        ] {
            dec_ref(owner);
        }
    }
}
