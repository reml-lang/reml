//! Tests persistent collection results, rejection behavior, and ownership.
use super::*;

pub(super) fn list_arc_keeps_shared_tail_and_iterator_alive() {
    let first = unsafe { reml_box_i64(10) };
    let second = unsafe { reml_box_i64(20) };
    let left = unsafe { List_u002Epush_front(std::ptr::null_mut(), first) };
    let right = unsafe { List_u002Epush_front(std::ptr::null_mut(), second) };
    unsafe {
        dec_ref(first);
        dec_ref(second);
    }
    assert_eq!(unsafe { reml_get_type_tag(left) }, REML_TAG_LIST);
    assert_eq!(unsafe { reml_get_type_tag(right) }, REML_TAG_LIST);

    let appended = unsafe { List_u002Eappend(left, right) };
    unsafe {
        dec_ref(left);
        dec_ref(right);
    }
    assert_eq!(unsafe { collect_i64_list(appended) }, vec![10, 20]);

    let iter = unsafe { List_u002Eiter(appended) };
    unsafe { dec_ref(appended) };
    let values = unsafe { runtime_iter_values_from_input(iter) }.expect("list iter values");
    assert_eq!(values.len(), 2);
    assert_eq!(unsafe { reml_unbox_i64(values[0]) }, 10);
    assert_eq!(unsafe { reml_unbox_i64(values[1]) }, 20);
    unsafe { dec_ref(iter) };
}

pub(super) fn map_arc_preserves_persistent_updates_and_lifetime_after_list_conversion() {
    let key_two = unsafe { reml_box_i64(2) };
    let value_two = unsafe { reml_box_i64(10) };
    let mut fields_two = [key_two, value_two];
    let pair_two = unsafe { reml_tuple_from(2, fields_two.as_mut_ptr()) };
    let mut entries = unsafe { List_u002Epush_front(std::ptr::null_mut(), pair_two) };
    unsafe {
        dec_ref(key_two);
        dec_ref(value_two);
        dec_ref(pair_two);
    }

    let key_one = unsafe { reml_box_i64(1) };
    let value_one = unsafe { reml_box_i64(5) };
    let mut fields_one = [key_one, value_one];
    let pair_one = unsafe { reml_tuple_from(2, fields_one.as_mut_ptr()) };
    entries = unsafe { runtime_list_push_back_owned_local(entries, pair_one) };
    unsafe {
        dec_ref(key_one);
        dec_ref(value_one);
        dec_ref(pair_one);
    }

    let original = Map_u002Efrom_list(entries);
    unsafe { dec_ref(entries) };
    assert_eq!(unsafe { reml_get_type_tag(original) }, REML_TAG_MAP);

    let replacement_key = unsafe { reml_box_i64(2) };
    let replacement_value = unsafe { reml_box_i64(20) };
    let updated = unsafe {
        Map_u002Einsert(
            original,
            replacement_key as usize,
            replacement_value as usize,
        )
    };
    unsafe {
        dec_ref(replacement_key);
        dec_ref(replacement_value);
    }

    let original_list = Map_u002Eto_list(original);
    let original_pair =
        unsafe { (*(original_list as *mut crate::parse::ffi::reml_list_node_t)).head };
    assert_eq!(
        unsafe { reml_unbox_i64(reml_tuple_get(original_pair, 0)) },
        1
    );
    let original_tail =
        unsafe { (*(original_list as *mut crate::parse::ffi::reml_list_node_t)).tail };
    let original_second = unsafe { (*original_tail).head };
    assert_eq!(
        unsafe { reml_unbox_i64(reml_tuple_get(original_second, 1)) },
        10
    );
    unsafe { dec_ref(original_list) };

    let updated_list = Map_u002Eto_list(updated);
    unsafe {
        dec_ref(original);
        dec_ref(updated);
    }
    let updated_pair =
        unsafe { (*(updated_list as *mut crate::parse::ffi::reml_list_node_t)).head };
    assert_eq!(
        unsafe { reml_unbox_i64(reml_tuple_get(updated_pair, 0)) },
        1
    );
    let updated_tail =
        unsafe { (*(updated_list as *mut crate::parse::ffi::reml_list_node_t)).tail };
    let updated_second = unsafe { (*updated_tail).head };
    assert_eq!(
        unsafe { reml_unbox_i64(reml_tuple_get(updated_second, 1)) },
        20
    );
    unsafe { dec_ref(updated_list) };
}

pub(super) fn set_arc_preserves_value_equality_persistent_updates_and_deterministic_order() {
    let two = unsafe { reml_box_i64(2) };
    let one = unsafe { reml_box_i64(1) };
    let mut original = Set_u002Eempty_set();
    let next = Set_u002Einsert(original, two);
    unsafe { dec_ref(original) };
    original = next;
    let next = Set_u002Einsert(original, one);
    unsafe { dec_ref(original) };
    original = next;
    unsafe {
        dec_ref(two);
        dec_ref(one);
    }
    assert_eq!(unsafe { reml_get_type_tag(original) }, REML_TAG_SET);

    let equal_two = unsafe { reml_box_i64(2) };
    assert!(Set_u002Econtains(original, equal_two));
    let unchanged = Set_u002Einsert(original, equal_two);
    unsafe { dec_ref(equal_two) };
    assert_eq!(unsafe { runtime_set_values(unchanged) }.unwrap().len(), 2);

    let list = Set_u002Eto_list(unchanged);
    unsafe {
        dec_ref(original);
        dec_ref(unchanged);
    }
    let values = unsafe { collect_i64_list(list) };
    assert_eq!(values, vec![1, 2]);
    unsafe { dec_ref(list) };
}

pub(super) fn p50_collections_eighth_preserves_stable_sort_zip_and_generic_map_ownership() {
    unsafe fn integer_list(values: &[i64]) -> *mut c_void {
        let mut list = unsafe { List_u002Eempty() };
        for value in values {
            let boxed = unsafe { reml_box_i64(*value) };
            list = unsafe { runtime_list_push_back_owned_local(list, boxed) };
            unsafe { dec_ref(boxed) };
        }
        list
    }

    unsafe fn pair(key: i64, value: i64) -> *mut c_void {
        let key = unsafe { reml_box_i64(key) };
        let value = unsafe { reml_box_i64(value) };
        let mut fields = [key, value];
        let pair = unsafe { reml_tuple_from(2, fields.as_mut_ptr()) };
        unsafe {
            dec_ref(key);
            dec_ref(value);
        }
        pair
    }

    unsafe fn pair_list(entries: &[(i64, i64)]) -> *mut c_void {
        let mut list = unsafe { List_u002Eempty() };
        for (key, value) in entries {
            let pair = unsafe { pair(*key, *value) };
            list = unsafe { runtime_list_push_back_owned_local(list, pair) };
            unsafe { dec_ref(pair) };
        }
        list
    }

    let input = unsafe { integer_list(&[31, 12, 21, 14]) };
    let selector = unsafe {
        reml_closure_new(
            std::ptr::null_mut(),
            p50_list_sort_key_callback as *mut c_void,
        )
    };
    P50_LIST_SORT_KEY_CALL_COUNT.store(0, Ordering::SeqCst);
    let sorted = reml_std_collections_list_sort_by_export(input, selector);
    assert_eq!(P50_LIST_SORT_KEY_CALL_COUNT.load(Ordering::SeqCst), 4);
    unsafe { dec_ref(input) };
    assert_eq!(unsafe { collect_i64_list(sorted) }, vec![31, 21, 12, 14]);

    let left = unsafe { integer_list(&[1, 2, 3]) };
    let right = unsafe { integer_list(&[10, 20]) };
    let zipped = reml_runtime_list_zip(left, right);
    let zipped_values = unsafe { runtime_collect_ptr_list(zipped) };
    assert_eq!(zipped_values.len(), 2);
    assert_eq!(
        unsafe { reml_unbox_i64(reml_tuple_get(zipped_values[0], 0)) },
        1
    );
    assert_eq!(
        unsafe { reml_unbox_i64(reml_tuple_get(zipped_values[0], 1)) },
        10
    );
    assert_eq!(
        unsafe { reml_unbox_i64(reml_tuple_get(zipped_values[1], 0)) },
        2
    );
    assert_eq!(
        unsafe { reml_unbox_i64(reml_tuple_get(zipped_values[1], 1)) },
        20
    );

    let empty = unsafe { Map_u002Eempty_map() };
    let key = unsafe { reml_box_i64(7) };
    let value = unsafe { reml_box_i64(70) };
    let inserted = unsafe { reml_std_collections_map_insert(empty, key, value) };
    let equal_key = unsafe { reml_box_i64(7) };
    assert!(unsafe { reml_std_collections_map_contains_key(inserted, equal_key) });
    let retained = reml_std_collections_map_get_export(inserted, equal_key);
    unsafe { dec_ref(inserted) };
    assert_eq!(unsafe { reml_unbox_i64(retained) }, 70);

    // Insertion borrows the input map, which remains independent of the updated map.
    let persistent_empty = unsafe { Map_u002Eempty_map() };
    let persistent_key = unsafe { reml_box_i64(8) };
    let original_value = unsafe { reml_box_i64(41) };
    let original = unsafe {
        reml_std_collections_map_insert(persistent_empty, persistent_key, original_value)
    };
    let updated_value = unsafe { reml_box_i64(42) };
    let updated =
        unsafe { reml_std_collections_map_insert(original, persistent_key, updated_value) };
    let original_result = reml_std_collections_map_get_export(original, persistent_key);
    let updated_result = reml_std_collections_map_get_export(updated, persistent_key);
    assert_eq!(unsafe { reml_unbox_i64(original_result) }, 41);
    assert_eq!(unsafe { reml_unbox_i64(updated_result) }, 42);

    // C14 resource regression: repeated persistent updates must stay bounded and
    // leave the final owner usable after every predecessor has been released.
    let mut repeated = unsafe { Map_u002Eempty_map() };
    for value in 0..1_000 {
        let key = unsafe { reml_box_i64(9) };
        let value = unsafe { reml_box_i64(value) };
        repeated = unsafe { runtime_map_insert_owned_local(repeated, key, value) };
    }
    let repeated_key = unsafe { reml_box_i64(9) };
    let repeated_result = reml_std_collections_map_get_export(repeated, repeated_key);
    assert_eq!(unsafe { reml_unbox_i64(repeated_result) }, 999);
    unsafe {
        dec_ref(repeated_key);
        dec_ref(repeated);
    }

    let last_wins_pairs = unsafe { pair_list(&[(1, 10), (1, 11)]) };
    let from_list = reml_std_collections_map_from_list_export(last_wins_pairs);
    let one = unsafe { reml_box_i64(1) };
    let last = reml_std_collections_map_get_export(from_list, one);
    assert_eq!(unsafe { reml_unbox_i64(last) }, 11);

    let unique_pairs = unsafe { pair_list(&[(2, 20), (3, 30)]) };
    let result = reml_std_collections_map_from_pairs_export(unique_pairs);
    assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
    let map = unsafe { reml_adt_payload(result) };
    unsafe {
        inc_ref(map);
        dec_ref(unique_pairs);
        dec_ref(result);
    }
    let two = unsafe { reml_box_i64(2) };
    let twenty = reml_std_collections_map_get_export(map, two);
    assert_eq!(unsafe { reml_unbox_i64(twenty) }, 20);

    let duplicate_pairs = unsafe { pair_list(&[(4, 40), (4, 41)]) };
    let duplicate = reml_std_collections_map_from_pairs_export(duplicate_pairs);
    assert!(unsafe { reml_is_ctor_tag(duplicate, RESULT_TAG_ERR) });

    unsafe {
        for owner in [
            sorted,
            selector,
            left,
            right,
            zipped,
            empty,
            key,
            value,
            equal_key,
            retained,
            persistent_empty,
            persistent_key,
            original_value,
            original,
            updated_value,
            updated,
            original_result,
            updated_result,
            last_wins_pairs,
            from_list,
            one,
            last,
            map,
            two,
            twenty,
            duplicate_pairs,
            duplicate,
        ] {
            dec_ref(owner);
        }
    }
}

pub(super) fn p50_collections_ninth_preserves_map_ref_set_value_equality_and_ownership() {
    let empty = unsafe { Map_u002Eempty_map() };
    let key_two = unsafe { reml_box_i64(2) };
    let value_twenty = unsafe { reml_box_i64(20) };
    let map_two = unsafe { reml_std_collections_map_insert(empty, key_two, value_twenty) };
    let key_one = unsafe { reml_box_i64(1) };
    let value_ten = unsafe { reml_box_i64(10) };
    let map = unsafe { reml_std_collections_map_insert(map_two, key_one, value_ten) };
    unsafe {
        for owner in [empty, map_two, key_two, value_twenty, key_one, value_ten] {
            dec_ref(owner);
        }
    }
    let pairs = Map_u002Eto_list(map);
    unsafe { dec_ref(map) };
    let entries = unsafe { runtime_collect_ptr_list(pairs) };
    assert_eq!(entries.len(), 2);
    assert_eq!(unsafe { reml_unbox_i64(reml_tuple_get(entries[0], 0)) }, 1);
    assert_eq!(unsafe { reml_unbox_i64(reml_tuple_get(entries[0], 1)) }, 10);
    assert_eq!(unsafe { reml_unbox_i64(reml_tuple_get(entries[1], 0)) }, 2);
    assert_eq!(unsafe { reml_unbox_i64(reml_tuple_get(entries[1], 1)) }, 20);
    unsafe { dec_ref(pairs) };

    collections_slot_snapshot();

    let set0 = Set_u002Eempty_set();
    let seven = unsafe { reml_box_i64(7) };
    let set = Set_u002Einsert(set0, seven);
    unsafe {
        dec_ref(set0);
        dec_ref(seven);
    }
    let equal_seven = unsafe { reml_box_i64(7) };
    assert!(reml_std_collections_set_contains_export(set, equal_seven));
    unsafe {
        dec_ref(equal_seven);
        dec_ref(set);
    }
}

pub(super) fn p50_collections_tenth_preserves_persistent_set_and_table_updates() {
    unsafe extern "C" {
        fn reml_option_payload(option: *mut c_void) -> *mut c_void;
    }

    unsafe fn int_list(values: &[i64]) -> *mut c_void {
        let mut list = unsafe { List_u002Eempty() };
        for value in values {
            let boxed = unsafe { reml_box_i64(*value) };
            list = unsafe { runtime_list_push_back_owned_local(list, boxed) };
            unsafe { dec_ref(boxed) };
        }
        list
    }

    let empty = unsafe { reml_std_collections_set_empty() };
    assert!(reml_std_collections_set_is_empty_export(empty));
    assert_eq!(unsafe { reml_std_collections_set_len(empty) }, 0);

    let input = unsafe { int_list(&[3, 1, 3, 2]) };
    let original = reml_std_collections_set_from_list_export(input);
    unsafe {
        dec_ref(input);
        dec_ref(empty);
    }
    assert!(!reml_std_collections_set_is_empty_export(original));
    assert_eq!(unsafe { reml_std_collections_set_len(original) }, 3);
    let original_list = reml_std_collections_set_to_list_export(original);
    assert_eq!(unsafe { collect_i64_list(original_list) }, vec![1, 2, 3]);
    unsafe { dec_ref(original_list) };

    let four = unsafe { reml_box_i64(4) };
    let inserted = reml_std_collections_set_insert_export(original, four);
    unsafe { dec_ref(four) };
    assert_eq!(unsafe { reml_std_collections_set_len(original) }, 3);
    assert_eq!(unsafe { reml_std_collections_set_len(inserted) }, 4);

    let right_input = unsafe { int_list(&[2, 4]) };
    let right = reml_std_collections_set_from_list_export(right_input);
    unsafe { dec_ref(right_input) };
    let difference = reml_std_collections_set_difference_export(inserted, right);
    unsafe {
        dec_ref(original);
        dec_ref(inserted);
        dec_ref(right);
    }
    let difference_list = reml_std_collections_set_to_list_export(difference);
    unsafe { dec_ref(difference) };
    assert_eq!(unsafe { collect_i64_list(difference_list) }, vec![1, 3]);
    unsafe { dec_ref(difference_list) };

    use crate::buffer_abi::reml_table_insert_checked_v2;
    use crate::collections_table_abi::{reml_table_new_checked_v2, reml_table_remove_checked_v2};

    let table = reml_table_new_checked_v2();
    unsafe {
        reml_table_insert_checked_v2(table, reml_box_i64(1), reml_box_i64(10));
        reml_table_insert_checked_v2(table, reml_box_i64(1), reml_box_i64(20));
        let removed = reml_table_remove_checked_v2(table, reml_box_i64(1));
        assert_eq!(reml_unbox_i64(reml_option_payload(removed)), 20);
        assert!(reml_table_remove_checked_v2(table, reml_box_i64(1)).is_null());
        dec_ref(removed);
        dec_ref(table);
    }
}

pub(super) fn p50_collections_eleventh_preserves_iter_order_and_ownership_in_buffer_from_iter() {
    use crate::buffer_abi::{
        reml_buffer_from_iter_checked_v1, reml_buffer_get_checked_v1, reml_buffer_len_checked_v1,
    };
    let mut list = unsafe { List_u002Eempty() };
    for value in [3, 1, 2] {
        let boxed = unsafe { reml_box_i64(value) };
        list = unsafe { runtime_list_push_back_owned_local(list, boxed) };
        unsafe { dec_ref(boxed) };
    }
    let iter = unsafe { List_u002Eiter(list) };
    let result = unsafe { reml_buffer_from_iter_checked_v1(iter) };
    unsafe {
        dec_ref(iter);
        dec_ref(list);
        assert!(reml_is_ctor_Ok(result));
        let buffer = reml_adt_payload(result);
        assert_eq!(reml_buffer_len_checked_v1(buffer), 3);
        for (index, expected) in [3, 1, 2].into_iter().enumerate() {
            let value = reml_buffer_get_checked_v1(buffer, index as i64);
            assert_eq!(reml_unbox_i64(value), expected);
            dec_ref(value);
        }
        dec_ref(result);
    }
}

fn collections_slot_snapshot() {
    use crate::buffer_abi::{
        reml_slot_get_checked_v1, reml_slot_new_checked_v1, reml_slot_set_checked_v1,
        reml_slot_share_checked_v1,
    };

    unsafe {
        let first = reml_box_i64(20);
        let original = reml_slot_new_checked_v1(first);
        dec_ref(first);
        let shared = reml_slot_share_checked_v1(original);
        dec_ref(original);
        let snapshot = reml_slot_get_checked_v1(shared);
        let replacement = reml_box_i64(30);
        reml_slot_set_checked_v1(shared, replacement);
        dec_ref(replacement);
        let updated = reml_slot_get_checked_v1(shared);
        assert_eq!(reml_unbox_i64(updated), 30);
        dec_ref(updated);
        dec_ref(shared);
        assert_eq!(reml_unbox_i64(snapshot), 20);
        dec_ref(snapshot);
    }
}
