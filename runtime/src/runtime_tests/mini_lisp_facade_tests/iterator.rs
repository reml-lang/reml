//! Tests iterator results, rejection behavior, and ownership.
use super::*;

#[test]
fn iter_facade_exports_cover_direct_transform_ops() {
    let mut list = unsafe { List_u002Eempty() };
    list = unsafe { List_u002Epush_back(list, reml_box_i64(1)) };
    list = unsafe { List_u002Epush_back(list, reml_box_i64(2)) };
    list = unsafe { List_u002Epush_back(list, reml_box_i64(3)) };

    let mapped =
        reml_std_collections_iter_map_export(unsafe { List_u002Eiter(list) }, std::ptr::null_mut());
    let filtered = reml_std_collections_iter_filter_export(
        unsafe { List_u002Eiter(list) },
        std::ptr::null_mut(),
    );
    let dropped = reml_std_collections_iter_drop_export(unsafe { List_u002Eiter(list) }, 1);
    let taken = reml_std_collections_iter_take_export(unsafe { List_u002Eiter(list) }, 2);
    let zipped = reml_std_collections_iter_zip_export(unsafe { List_u002Eiter(list) }, unsafe {
        List_u002Eiter(list)
    });

    for (iter, expected) in [(mapped, 3), (filtered, 3), (dropped, 2), (taken, 2)] {
        let collected = Iter_u002Ecollect_list(iter);
        assert!(unsafe { reml_is_ctor_Ok(collected) });
        let payload = unsafe { collect_outcome_value(collected) };
        assert_eq!(unsafe { runtime_collect_ptr_list(payload) }.len(), expected);
    }
    let collected = Iter_u002Ecollect_list(zipped);
    assert!(unsafe { reml_is_ctor_Ok(collected) });
    assert_eq!(
        unsafe { runtime_collect_ptr_list(collect_outcome_value(collected)) }.len(),
        3
    );
}

#[test]
fn p50_iter_flat_map_calls_once_per_outer_element_and_transfers_inner_owner() {
    let outer_values = vec![unsafe { reml_box_i64(1) }, unsafe { reml_box_i64(2) }];
    let outer = runtime_box_iter_values_owned(outer_values);
    let closure =
        unsafe { reml_closure_new(std::ptr::null_mut(), p50_flat_map_callback as *mut c_void) };

    P50_FLAT_MAP_CALL_COUNT.store(0, Ordering::SeqCst);
    let flattened = reml_std_collections_iter_flat_map_export(outer, closure);
    assert_eq!(P50_FLAT_MAP_CALL_COUNT.load(Ordering::SeqCst), 0);
    assert_eq!(
        unsafe { runtime_iter_values_from_input(flattened) }
            .expect("flat_map output")
            .into_iter()
            .map(|value| unsafe { reml_unbox_i64(value) })
            .collect::<Vec<_>>(),
        vec![1, 11, 2, 12]
    );
    assert_eq!(P50_FLAT_MAP_CALL_COUNT.load(Ordering::SeqCst), 2);

    unsafe {
        dec_ref(flattened);
        dec_ref(closure);
        dec_ref(outer);
    }
}

#[test]
fn p50_try_fold_keeps_generic_state_and_short_circuits_on_first_error() {
    let closure =
        unsafe { reml_closure_new(std::ptr::null_mut(), p50_try_fold_callback as *mut c_void) };
    let init = unsafe { reml_box_i64(10) };

    P50_TRY_FOLD_CALL_COUNT.store(0, Ordering::SeqCst);
    let success =
        runtime_box_iter_values_owned(vec![unsafe { reml_box_i64(1) }, unsafe { reml_box_i64(2) }]);
    let result = reml_std_collections_iter_try_fold_export(success, init, closure);
    assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
    assert_eq!(unsafe { reml_unbox_i64(reml_adt_payload(result)) }, 13);
    assert_eq!(P50_TRY_FOLD_CALL_COUNT.load(Ordering::SeqCst), 2);
    unsafe {
        dec_ref(result);
        dec_ref(success);
    }

    P50_TRY_FOLD_CALL_COUNT.store(0, Ordering::SeqCst);
    let failure = runtime_box_iter_values_owned(vec![
        unsafe { reml_box_i64(1) },
        unsafe { reml_box_i64(3) },
        unsafe { reml_box_i64(99) },
    ]);
    let result = reml_std_collections_iter_try_fold_export(failure, init, closure);
    assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
    assert_eq!(P50_TRY_FOLD_CALL_COUNT.load(Ordering::SeqCst), 2);
    unsafe {
        dec_ref(result);
        dec_ref(failure);
        dec_ref(init);
        dec_ref(closure);
    }
}
