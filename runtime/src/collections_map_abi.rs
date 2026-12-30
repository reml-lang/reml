//! Native map layout, borrowed lookup, persistent ownership updates, and canonical ABI.
use super::collections_container_abi::runtime_collect_duplicate_key_error;
use super::collections_error_abi::runtime_collect_list_error;
use super::collections_key_abi::{
    key_layout_source, reml_collection_key_layout_attach, reml_collection_key_layout_inherit,
    KeyLayoutOwner,
};
use super::{
    dec_ref, inc_ref, ok_result, reml_get_type_tag, reml_std_collections_map_contains_key,
    reml_tuple_from, reml_tuple_get, reml_unbox_string, runtime_build_ptr_list_payload,
    runtime_collect_ptr_list, runtime_string_from_abi, List_u002Eiter, Map_u002Eempty_map,
    Map_u002Einsert, REML_TAG_MAP, REML_TAG_STRING, REML_TAG_TUPLE,
};
use reml_contracts::stdlib::PairCollectorKind;
use std::ffi::c_void;

unsafe extern "C" {
    fn reml_option_some(value: *mut c_void) -> *mut c_void;
    fn reml_box_string(value: crate::parse::ffi::reml_string_t) -> *mut c_void;
    /// Key-ordered entry list of a map, built on first use. Read entries only through this.
    fn reml_map_entries(map: *mut c_void) -> *mut RemlCollectionsMapEntry;
    /// O(log n) lookup. Stores the borrowed value and returns true when the key is present.
    fn reml_map_find(map: *mut c_void, key: usize, value_out: *mut usize) -> bool;
}

#[repr(C)]
struct RemlCollectionsMapEntry {
    key: usize,
    value: usize,
    next: *mut RemlCollectionsMapEntry,
}

#[cfg(test)]
#[repr(C)]
struct RemlCollectionsMapHandle {
    head: *mut RemlCollectionsMapEntry,
    root: *mut c_void,
}

/// Builds an owned map from borrowed input and transfers the previous local map owner.
pub(super) unsafe fn runtime_map_insert_borrowed_values_owned_map(
    map: *mut c_void,
    key: *mut c_void,
    value: *mut c_void,
) -> *mut c_void {
    let next = unsafe { Map_u002Einsert(map, key as usize, value as usize) };
    unsafe { dec_ref(map) };
    next
}

/// Transfers owned map, key, and value inputs into a persistent map and releases the caller's temporary owners.
pub(super) unsafe fn runtime_map_insert_owned_local(
    map: *mut c_void,
    key: *mut c_void,
    value: *mut c_void,
) -> *mut c_void {
    let next = unsafe { runtime_map_insert_borrowed_values_owned_map(map, key, value) };
    unsafe {
        dec_ref(key);
        dec_ref(value);
    }
    next
}

#[no_mangle]
pub extern "C" fn Map_u002Efrom_list(entries: *mut c_void) -> *mut c_void {
    unsafe { runtime_map_from_list(entries, std::ptr::null_mut()) }
}

unsafe fn runtime_map_from_list(entries: *mut c_void, layout: *mut c_void) -> *mut c_void {
    let values = unsafe { runtime_collect_ptr_list(entries) };
    let mut map = unsafe { Map_u002Eempty_map() };
    unsafe { reml_collection_key_layout_attach(map, layout) };
    for pair_ptr in values {
        if pair_ptr.is_null() {
            continue;
        }
        let key = unsafe { reml_tuple_get(pair_ptr, 0) };
        let value = unsafe { reml_tuple_get(pair_ptr, 1) };
        map = unsafe { runtime_map_insert_borrowed_values_owned_map(map, key, value) };
    }
    map
}

#[export_name = "reml_std_collections_map_from_list"]
pub extern "C" fn reml_std_collections_map_from_list_export(entries: *mut c_void) -> *mut c_void {
    Map_u002Efrom_list(entries)
}

#[no_mangle]
pub unsafe extern "C" fn reml_map_from_list_typed(
    entries: *mut c_void,
    data: *const u8,
    length: i64,
) -> *mut c_void {
    let Some(layout) = (unsafe { KeyLayoutOwner::new(data, length) }) else {
        return std::ptr::null_mut();
    };
    unsafe { runtime_map_from_list(entries, layout.get()) }
}

#[no_mangle]
pub unsafe extern "C" fn reml_map_empty_typed(data: *const u8, length: i64) -> *mut c_void {
    let Some(layout) = (unsafe { KeyLayoutOwner::new(data, length) }) else {
        return std::ptr::null_mut();
    };
    let map = unsafe { Map_u002Eempty_map() };
    unsafe { reml_collection_key_layout_attach(map, layout.get()) };
    map
}

#[no_mangle]
pub extern "C" fn Map_u002Eget(
    map_ptr: *mut c_void,
    key: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    if map_ptr.is_null() {
        return std::ptr::null_mut();
    }
    if unsafe { reml_get_type_tag(map_ptr) } != REML_TAG_MAP {
        return std::ptr::null_mut();
    }
    let boxed_key = unsafe { reml_box_string(key) };
    let mut value = 0usize;
    let found = unsafe { reml_map_find(map_ptr, boxed_key as usize, &mut value) };
    unsafe { dec_ref(boxed_key) };
    if found {
        return value as *mut c_void;
    }
    std::ptr::null_mut()
}

/// Canonical type-erased generic ABI for `Map.get`. Uses the key equality rules shared with
/// insertion and membership checks and retains a matching value independently of the input map.
#[export_name = "reml_std_collections_map_get"]
pub extern "C" fn reml_std_collections_map_get_export(
    map_ptr: *mut c_void,
    key: *mut c_void,
) -> *mut c_void {
    if map_ptr.is_null() || unsafe { reml_get_type_tag(map_ptr) } != REML_TAG_MAP {
        return std::ptr::null_mut();
    }
    let mut value = 0usize;
    if unsafe { reml_map_find(map_ptr, key as usize, &mut value) } {
        let value = value as *mut c_void;
        unsafe { inc_ref(value) };
        return unsafe { reml_option_some(value) };
    }
    std::ptr::null_mut()
}

/// Canonical type-erased generic ABI for `Map.from_pairs`.
/// Returns an error containing `CollectError::DuplicateKey` on duplicate keys.
#[export_name = "reml_std_collections_map_from_pairs"]
pub extern "C" fn reml_std_collections_map_from_pairs_export(pairs: *mut c_void) -> *mut c_void {
    unsafe { runtime_map_from_pairs(pairs, std::ptr::null_mut()) }
}

#[no_mangle]
pub unsafe extern "C" fn reml_map_from_pairs_typed(
    pairs: *mut c_void,
    data: *const u8,
    length: i64,
) -> *mut c_void {
    let Some(layout) = (unsafe { KeyLayoutOwner::new(data, length) }) else {
        return unsafe { runtime_collect_list_error("collections.map.invalid_key_layout") };
    };
    unsafe { runtime_map_from_pairs(pairs, layout.get()) }
}

unsafe fn runtime_map_from_pairs(pairs: *mut c_void, layout: *mut c_void) -> *mut c_void {
    let mut map = unsafe { Map_u002Eempty_map() };
    unsafe { reml_collection_key_layout_attach(map, layout) };
    for pair in unsafe { runtime_collect_ptr_list(pairs) } {
        let (key, value) = match unsafe { checked_map_pair(map, pair) } {
            Ok(fields) => fields,
            Err(failure) => {
                let error = unsafe { map_pair_error(map, failure) };
                unsafe { dec_ref(map) };
                return error;
            }
        };
        map = unsafe { runtime_map_insert_borrowed_values_owned_map(map, key, value) };
    }
    ok_result(map)
}

#[no_mangle]
pub extern "C" fn Map_u002Econtains(
    map_ptr: *mut c_void,
    key: crate::parse::ffi::reml_string_t,
) -> bool {
    !Map_u002Eget(map_ptr, key).is_null()
}

#[export_name = "reml_std_collections_map_contains"]
pub extern "C" fn reml_std_collections_map_contains_export(
    map_ptr: *mut c_void,
    key: crate::parse::ffi::reml_string_t,
) -> bool {
    Map_u002Econtains(map_ptr, key)
}

#[no_mangle]
pub extern "C" fn Map_u002Eto_list(map_ptr: *mut c_void) -> *mut c_void {
    if map_ptr.is_null() {
        return std::ptr::null_mut();
    }
    if unsafe { reml_get_type_tag(map_ptr) } != REML_TAG_MAP {
        return std::ptr::null_mut();
    }
    let mut pairs = Vec::new();
    let mut entry = unsafe { reml_map_entries(map_ptr) };
    while !entry.is_null() {
        let current = unsafe { &*entry };
        let mut fields = [current.key as *mut c_void, current.value as *mut c_void];
        pairs.push(unsafe { reml_tuple_from(fields.len() as i64, fields.as_mut_ptr()) });
        entry = current.next;
    }
    let list = unsafe { runtime_build_ptr_list_payload(&pairs) };
    for pair in pairs {
        unsafe { dec_ref(pair) };
    }
    list
}

#[export_name = "reml_std_collections_map_to_list"]
pub extern "C" fn reml_std_collections_map_to_list_export(map_ptr: *mut c_void) -> *mut c_void {
    Map_u002Eto_list(map_ptr)
}

pub(super) unsafe fn runtime_map_entries(
    map_ptr: *mut c_void,
) -> Option<Vec<(*mut c_void, *mut c_void)>> {
    if map_ptr.is_null() || unsafe { reml_get_type_tag(map_ptr) } != REML_TAG_MAP {
        return None;
    }
    let mut entries = Vec::new();
    let mut node = unsafe { reml_map_entries(map_ptr) };
    while !node.is_null() {
        let entry = unsafe { &*node };
        entries.push((entry.key as *mut c_void, entry.value as *mut c_void));
        node = entry.next;
    }
    Some(entries)
}

unsafe fn runtime_map_projection_iter(map_ptr: *mut c_void, keys: bool) -> *mut c_void {
    let Some(entries) = (unsafe { runtime_map_entries(map_ptr) }) else {
        return std::ptr::null_mut();
    };
    let values = entries
        .into_iter()
        .map(|(key, value)| if keys { key } else { value })
        .collect::<Vec<_>>();
    let list = unsafe { runtime_build_ptr_list_payload(&values) };
    let iter = unsafe { List_u002Eiter(list) };
    unsafe { dec_ref(list) };
    iter
}

#[export_name = "reml_std_collections_map_keys"]
pub extern "C" fn reml_std_collections_map_keys_export(map_ptr: *mut c_void) -> *mut c_void {
    unsafe { runtime_map_projection_iter(map_ptr, true) }
}

#[export_name = "reml_std_collections_map_values"]
pub extern "C" fn reml_std_collections_map_values_export(map_ptr: *mut c_void) -> *mut c_void {
    unsafe { runtime_map_projection_iter(map_ptr, false) }
}

#[export_name = "reml_std_collections_map_merge"]
pub extern "C" fn reml_std_collections_map_merge_export(
    base: *mut c_void,
    delta: *mut c_void,
    resolve: *mut c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        let (Some(base_entries), Some(delta_entries)) =
            (unsafe { runtime_map_entries(base) }, unsafe {
                runtime_map_entries(delta)
            })
        else {
            return std::ptr::null_mut();
        };
        if resolve.is_null() {
            return std::ptr::null_mut();
        }
        let mut merged = unsafe { Map_u002Eempty_map() };
        unsafe { reml_collection_key_layout_inherit(merged, key_layout_source(base, delta)) };
        for (key, value) in base_entries {
            merged = unsafe { runtime_map_insert_borrowed_values_owned_map(merged, key, value) };
        }
        for (key, delta_value) in delta_entries {
            let Some(value) = (unsafe { merge_delta_value(merged, key, delta_value, resolve) })
            else {
                unsafe { dec_ref(merged) };
                return std::ptr::null_mut();
            };
            merged = unsafe { runtime_map_insert_borrowed_values_owned_map(merged, key, value) };
            unsafe { dec_ref(value) };
        }
        merged
    })
}

/// 更新関数へ値の複製を渡し、結果を反映した新しい `Map` を返す。入力は変更しない。
#[export_name = "reml_std_collections_map_update"]
pub extern "C" fn reml_std_collections_map_update_export(
    map_ptr: *mut c_void,
    key: *mut c_void,
    transform: *mut c_void,
) -> *mut c_void {
    let mut value = 0usize;
    let current = unsafe { reml_map_find(map_ptr, key as usize, &mut value) }.then(|| {
        let value = value as *mut c_void;
        unsafe { inc_ref(value) };
        value
    });
    match unsafe { super::collections_table_abi::transform_option(current, transform) } {
        Err(()) => std::ptr::null_mut(),
        Ok(Some(value)) => unsafe {
            let next = Map_u002Einsert(map_ptr, key as usize, value as usize);
            dec_ref(value);
            next
        },
        Ok(None) => unsafe { super::reml_map_remove(map_ptr, key as usize, std::ptr::null_mut()) },
    }
}

#[export_name = "reml_std_collections_map_remove"]
pub extern "C" fn reml_std_collections_map_remove_export(
    map_ptr: *mut c_void,
    key: *mut c_void,
) -> *mut c_void {
    let remainder = unsafe { super::reml_map_remove(map_ptr, key as usize, std::ptr::null_mut()) };
    if remainder.is_null() {
        return std::ptr::null_mut();
    }
    let removed = reml_std_collections_map_get_export(map_ptr, key);
    let mut fields = [removed, remainder];
    let result = unsafe { reml_tuple_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(removed);
        dec_ref(remainder);
    }
    result
}

pub(super) unsafe fn runtime_boxed_string_equals_abi(
    value: *mut c_void,
    other: &crate::parse::ffi::reml_string_t,
) -> bool {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_STRING {
        return false;
    }
    let lhs = unsafe { runtime_string_from_abi(reml_unbox_string(value)) };
    let rhs = unsafe {
        runtime_string_from_abi(crate::parse::ffi::reml_string_t {
            data: other.data,
            length: other.length,
        })
    };
    lhs == rhs
}

enum MapPairFailure {
    ExpectedTuple,
    DuplicateKey(*mut c_void),
}

unsafe fn checked_map_pair(
    map: *mut c_void,
    pair: *mut c_void,
) -> Result<(*mut c_void, *mut c_void), MapPairFailure> {
    if pair.is_null() || unsafe { reml_get_type_tag(pair) } != REML_TAG_TUPLE {
        return Err(MapPairFailure::ExpectedTuple);
    }
    let key = unsafe { reml_tuple_get(pair, 0) };
    let value = unsafe { reml_tuple_get(pair, 1) };
    if unsafe { reml_std_collections_map_contains_key(map, key) } {
        return Err(MapPairFailure::DuplicateKey(key));
    }
    Ok((key, value))
}

unsafe fn map_pair_error(map: *const c_void, failure: MapPairFailure) -> *mut c_void {
    match failure {
        MapPairFailure::ExpectedTuple => unsafe {
            runtime_collect_list_error("collections.map.from_pairs.expected_tuple")
        },
        MapPairFailure::DuplicateKey(key) => unsafe {
            runtime_collect_duplicate_key_error(
                map,
                key,
                PairCollectorKind::Map,
                "Map.from_pairs rejected duplicate key",
            )
        },
    }
}

unsafe fn merge_delta_value(
    map: *mut c_void,
    key: *mut c_void,
    delta_value: *mut c_void,
    resolve: *mut c_void,
) -> Option<*mut c_void> {
    let existing = {
        let mut value = 0usize;
        (unsafe { reml_map_find(map, key as usize, &mut value) }).then_some(value as *mut c_void)
    };
    if let Some(existing_value) = existing {
        let mut args = [existing_value, delta_value];
        let resolved = unsafe { crate::callback::call(resolve, &mut args) };
        (!resolved.is_null()).then_some(resolved)
    } else {
        unsafe { inc_ref(delta_value) };
        Some(delta_value)
    }
}

#[cfg(all(test, not(feature = "metrics")))]
mod map_owner_tests {
    use super::*;
    use crate::{reml_box_i64, reml_unbox_i64};
    #[test]
    fn table_freeze_preserves_entries_after_the_owners_release() {
        use crate::buffer_abi::{reml_table_insert_checked_v2, reml_table_share_checked_v2};
        use crate::collections_table_abi::{
            reml_table_freeze_checked_v2, reml_table_new_checked_v2,
        };

        let table = reml_table_new_checked_v2();
        unsafe {
            reml_table_insert_checked_v2(table, reml_box_i64(1), reml_box_i64(10));
        }
        let alias = unsafe { reml_table_share_checked_v2(table) };
        unsafe {
            reml_table_insert_checked_v2(alias, reml_box_i64(1), reml_box_i64(20));
            reml_table_insert_checked_v2(alias, reml_box_i64(2), reml_box_i64(30));
            dec_ref(alias);
        }
        let map = unsafe { reml_table_freeze_checked_v2(table) };
        unsafe { dec_ref(table) };
        assert_eq!(unsafe { reml_get_type_tag(map) }, crate::REML_TAG_MAP);
        let first = unsafe { &*reml_map_entries(map) };
        assert_eq!(unsafe { reml_unbox_i64(first.key as *mut c_void) }, 1);
        assert_eq!(unsafe { reml_unbox_i64(first.value as *mut c_void) }, 20);
        let second = unsafe { &*first.next };
        assert_eq!(unsafe { reml_unbox_i64(second.key as *mut c_void) }, 2);
        assert_eq!(unsafe { reml_unbox_i64(second.value as *mut c_void) }, 30);
        unsafe { dec_ref(map) };
    }
}

#[cfg(test)]
mod map_boundary_tests {
    use super::*;
    use crate::{
        reml_adt_payload, reml_box_i64, reml_field_access, reml_is_ctor_tag, reml_unbox_i64,
        reml_unbox_string, runtime_box_string, RESULT_TAG_ERR,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    unsafe extern "C" {
        fn reml_closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
    }
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    static MODE: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" fn resolve(
        _env: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 2);
        CALLS.fetch_add(1, Ordering::SeqCst);
        if MODE.load(Ordering::SeqCst) == 0 {
            std::ptr::null_mut()
        } else {
            unsafe { reml_box_i64(reml_unbox_i64(*argv) + reml_unbox_i64(*argv.add(1))) }
        }
    }

    #[test]
    fn map_merge_short_circuits_on_null_and_owns_success_and_projections_independently() {
        let base = unsafe {
            runtime_map_insert_owned_local(Map_u002Eempty_map(), reml_box_i64(1), reml_box_i64(10))
        };
        let delta = unsafe {
            runtime_map_insert_owned_local(Map_u002Eempty_map(), reml_box_i64(1), reml_box_i64(20))
        };
        let delta =
            unsafe { runtime_map_insert_owned_local(delta, reml_box_i64(2), reml_box_i64(30)) };
        let callback = unsafe { reml_closure_new(std::ptr::null_mut(), resolve as *mut c_void) };
        assert!(reml_std_collections_map_merge_export(base, delta, std::ptr::null_mut()).is_null());
        MODE.store(0, Ordering::SeqCst);
        CALLS.store(0, Ordering::SeqCst);
        assert!(reml_std_collections_map_merge_export(base, delta, callback).is_null());
        assert_eq!(CALLS.load(Ordering::SeqCst), 1);
        assert_eq!(unsafe { runtime_map_entries(base) }.unwrap().len(), 1);
        assert_eq!(unsafe { runtime_map_entries(delta) }.unwrap().len(), 2);
        MODE.store(1, Ordering::SeqCst);
        CALLS.store(0, Ordering::SeqCst);
        let merged = reml_std_collections_map_merge_export(base, delta, callback);
        assert_eq!(CALLS.load(Ordering::SeqCst), 1);
        let key = unsafe { reml_box_i64(1) };
        let retained = reml_std_collections_map_get_export(merged, key);
        let keys = reml_std_collections_map_keys_export(merged);
        let values = reml_std_collections_map_values_export(merged);
        let removed = reml_std_collections_map_remove_export(merged, key);
        unsafe {
            dec_ref(base);
            dec_ref(delta);
            dec_ref(merged);
            dec_ref(key);
            dec_ref(callback);
        }
        assert_eq!(unsafe { reml_unbox_i64(retained) }, 30);
        let projected_keys = unsafe { crate::runtime_iter_values_from_input(keys) }.unwrap();
        assert_eq!(
            projected_keys
                .iter()
                .map(|v| unsafe { reml_unbox_i64(*v) })
                .collect::<Vec<_>>(),
            vec![1, 2]
        );
        let projected_values = unsafe { crate::runtime_iter_values_from_input(values) }.unwrap();
        assert_eq!(
            projected_values
                .iter()
                .map(|v| unsafe { reml_unbox_i64(*v) })
                .collect::<Vec<_>>(),
            vec![30, 30]
        );
        assert_eq!(unsafe { reml_unbox_i64(reml_tuple_get(removed, 0)) }, 30);
        assert_eq!(
            unsafe { runtime_map_entries(reml_tuple_get(removed, 1)) }
                .unwrap()
                .len(),
            1
        );
        unsafe {
            dec_ref(retained);
            dec_ref(keys);
            dec_ref(values);
            dec_ref(removed);
        }
    }

    #[test]
    fn map_from_pairs_rejects_bad_types_and_duplicates_and_legacy_lookup_borrows() {
        let text = unsafe { runtime_box_string("key") };
        let value = unsafe { reml_box_i64(42) };
        let map = unsafe {
            runtime_map_insert_borrowed_values_owned_map(Map_u002Eempty_map(), text, value)
        };
        let string_key = crate::parse::ffi::reml_string_t {
            data: b"key".as_ptr(),
            length: 3,
        };
        assert_eq!(Map_u002Eget(map, string_key), value);
        assert!(Map_u002Econtains(map, string_key));
        let owned = reml_std_collections_map_get_export(map, text);
        let mut fields = [text, value];
        let pair = unsafe { reml_tuple_from(2, fields.as_mut_ptr()) };
        let duplicates = unsafe { runtime_build_ptr_list_payload(&[pair, pair]) };
        let invalid = unsafe { runtime_build_ptr_list_payload(&[std::ptr::null_mut()]) };
        let invalid_error = reml_std_collections_map_from_pairs_export(invalid);
        assert!(unsafe { reml_is_ctor_tag(invalid_error, RESULT_TAG_ERR) });
        let message = unsafe { reml_field_access(reml_adt_payload(invalid_error), c"1".as_ptr()) };
        assert_eq!(
            unsafe { runtime_string_from_abi(reml_unbox_string(message)) },
            "collections.map.from_pairs.expected_tuple"
        );
        let duplicate_error = reml_std_collections_map_from_pairs_export(duplicates);
        assert!(unsafe { reml_is_ctor_tag(duplicate_error, RESULT_TAG_ERR) });
        let duplicate_key =
            unsafe { reml_field_access(reml_adt_payload(duplicate_error), c"4".as_ptr()) };
        unsafe {
            dec_ref(map);
            dec_ref(text);
            dec_ref(value);
            dec_ref(pair);
            dec_ref(duplicates);
            dec_ref(invalid);
        }
        assert_eq!(
            unsafe { runtime_string_from_abi(reml_unbox_string(duplicate_key)) },
            "key"
        );
        assert_eq!(unsafe { reml_unbox_i64(owned) }, 42);
        unsafe {
            dec_ref(owned);
            dec_ref(duplicate_error);
            dec_ref(invalid_error);
        }
    }

    #[test]
    fn map_remove_deletes_directly_and_preserves_previous_versions() {
        let mut map = unsafe { Map_u002Eempty_map() };
        for i in 0..64 {
            map = unsafe {
                runtime_map_insert_owned_local(map, reml_box_i64(i), reml_box_i64(i * 10))
            };
        }
        let snapshot = map;
        unsafe { inc_ref(snapshot) };

        let missing_key = unsafe { reml_box_i64(999) };
        let missing_res = reml_std_collections_map_remove_export(map, missing_key);
        assert!(unsafe { reml_tuple_get(missing_res, 0) }.is_null());
        assert_eq!(
            unsafe { runtime_map_entries(reml_tuple_get(missing_res, 1)) }
                .unwrap()
                .len(),
            64
        );
        unsafe {
            dec_ref(missing_key);
            dec_ref(missing_res);
        }

        for i in (0..64).step_by(2) {
            let key = unsafe { reml_box_i64(i) };
            let res = reml_std_collections_map_remove_export(map, key);
            let removed = unsafe { reml_tuple_get(res, 0) };
            assert_eq!(unsafe { reml_unbox_i64(removed) }, i * 10);
            let next = unsafe { reml_tuple_get(res, 1) };
            unsafe { inc_ref(next) };
            unsafe {
                dec_ref(map);
                dec_ref(key);
                dec_ref(res);
            }
            map = next;
        }

        let remaining = unsafe { runtime_map_entries(map) }.unwrap();
        assert_eq!(remaining.len(), 32);
        for (idx, (k, v)) in remaining.iter().enumerate() {
            let expected = (idx as i64) * 2 + 1;
            assert_eq!(unsafe { reml_unbox_i64(*k) }, expected);
            assert_eq!(unsafe { reml_unbox_i64(*v) }, expected * 10);
        }
        assert_eq!(unsafe { runtime_map_entries(snapshot) }.unwrap().len(), 64);
        unsafe {
            dec_ref(map);
            dec_ref(snapshot);
        }
    }
}
