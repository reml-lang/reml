//! Legacy and canonical list ABI, callback iteration, and owned result construction.
use super::collections_callback_abi::runtime_iter_predicate;
use super::collections_error_abi::{runtime_bounds_error, runtime_bounds_error_with_kind};
use super::collections_iter_owner::RetainedIterInput;
use super::collections_value_abi::runtime_collection_value_equals;
use super::native_value_codec::RemlArray;
#[cfg(test)]
use super::reml_array_from;
use super::{
    callback, dec_ref, inc_ref, ok_result, reml_box_i64, reml_collection_value_compare,
    reml_get_type_tag, reml_tuple_from, reml_tuple_get, reml_unbox_i64, List_u002Eempty,
    List_u002Eiter, List_u002Epush_back, List_u002Epush_front, REML_TAG_ARRAY, REML_TAG_LIST,
};
use std::ffi::c_void;

unsafe extern "C" {
    fn reml_private_mem_alloc_try(size: usize) -> *mut c_void;
    fn reml_set_type_tag(value: *mut c_void, tag: u32);
    fn List_u002Ehead(list: *mut c_void) -> *mut c_void;
    fn List_u002Eis_empty(list: *mut c_void) -> bool;
    fn List_u002Elength(list: *mut c_void) -> i64;
    fn reml_std_collections_list_len(list: *mut c_void) -> i64;
    fn List_u002Erange(start: i64, end: i64) -> *mut c_void;
    fn List_u002Epop_front(list: *mut c_void) -> *mut c_void;
    fn reml_std_collections_list_singleton(value: *mut c_void) -> *mut c_void;
}

pub extern "C" fn reml_runtime_list_head(list: *mut c_void) -> *mut c_void {
    unsafe { List_u002Ehead(list) }
}

pub extern "C" fn reml_runtime_list_range(start: i64, end: i64) -> *mut c_void {
    unsafe { List_u002Erange(start, end) }
}

pub extern "C" fn reml_runtime_list_pop_front(list: *mut c_void) -> *mut c_void {
    unsafe { List_u002Epop_front(list) }
}

pub extern "C" fn reml_runtime_std_collections_list_pop_front(list: *mut c_void) -> *mut c_void {
    reml_runtime_list_pop_front(list)
}

#[export_name = "List_u002Ereverse"]
pub extern "C" fn reml_runtime_list_reverse(list: *mut c_void) -> *mut c_void {
    let mut reversed = unsafe { List_u002Eempty() };
    for value in unsafe { runtime_collect_ptr_list(list) } {
        reversed = unsafe { runtime_list_push_front_owned_local(reversed, value) };
    }
    reversed
}

#[export_name = "std_u002Ecollections_u002Elist_u002Ereverse"]
pub extern "C" fn reml_runtime_std_collections_list_reverse(list: *mut c_void) -> *mut c_void {
    reml_runtime_list_reverse(list)
}

#[export_name = "List_u002Efilter"]
pub extern "C" fn reml_runtime_list_filter(
    list: *mut c_void,
    predicate: *mut c_void,
) -> *mut c_void {
    callback::propagating(|| {
        let items = unsafe { runtime_collect_ptr_list(list) };
        let mut kept = Vec::with_capacity(items.len());
        for value in items {
            if runtime_iter_predicate(predicate, value) {
                kept.push(value);
            }
            if callback::panicked() {
                return std::ptr::null_mut();
            }
        }
        unsafe { runtime_build_ptr_list_payload(&kept) }
    })
}

#[export_name = "std_u002Ecollections_u002Elist_u002Efilter"]
pub extern "C" fn reml_runtime_std_collections_list_filter(
    list: *mut c_void,
    predicate: *mut c_void,
) -> *mut c_void {
    reml_runtime_list_filter(list, predicate)
}

/// Canonical type-erased generic ABI for `List.map`.
/// Retains the callback result in the list before releasing the temporary result owner.
#[export_name = "reml_std_collections_list_map"]
pub extern "C" fn reml_std_collections_list_map_export(
    list: *mut c_void,
    closure: *mut c_void,
) -> *mut c_void {
    if closure.is_null() {
        return unsafe { List_u002Eempty() };
    }
    callback::propagating(|| {
        let items = unsafe { runtime_collect_ptr_list(list) };
        let mut results = Vec::with_capacity(items.len());
        for value in items {
            results.push(unsafe { list_call_one(closure, value) });
            if callback::panicked() {
                break;
            }
        }
        let mapped = if callback::panicked() {
            std::ptr::null_mut()
        } else {
            unsafe { runtime_build_ptr_list_payload(&results) }
        };
        for result in results {
            unsafe { dec_ref(result) };
        }
        mapped
    })
}

/// Canonical type-erased generic ABI for `List.pop_back`.
/// Retains the remainder and last element in an owned tuple without changing the input.
#[export_name = "reml_std_collections_list_pop_back"]
pub extern "C" fn reml_std_collections_list_pop_back_export(list: *mut c_void) -> *mut c_void {
    let values = unsafe { runtime_collect_ptr_list(list) };
    let Some((&last, prefix)) = values.split_last() else {
        return std::ptr::null_mut();
    };
    let rest = unsafe { runtime_build_ptr_list_payload(prefix) };
    let mut tuple_values = [rest, last];
    let result = unsafe { reml_tuple_from(tuple_values.len() as i64, tuple_values.as_mut_ptr()) };
    unsafe { dec_ref(rest) };
    result
}

/// Canonical type-erased generic ABI for `List.find_index`.
/// Stops at the first match and returns its index in a new owned box.
#[export_name = "reml_std_collections_list_find_index"]
pub extern "C" fn reml_std_collections_list_find_index_export(
    list: *mut c_void,
    predicate: *mut c_void,
) -> *mut c_void {
    if predicate.is_null() {
        return std::ptr::null_mut();
    }
    callback::propagating(|| {
        let found = unsafe { runtime_collect_ptr_list(list) }
            .into_iter()
            .position(|value| runtime_iter_predicate(predicate, value) || callback::panicked());
        match found {
            Some(index) if !callback::panicked() => unsafe {
                reml_box_i64(i64::try_from(index).unwrap_or(i64::MAX))
            },
            _ => std::ptr::null_mut(),
        }
    })
}

/// Canonical type-erased generic ABI for `List.fold`.
/// Retains the borrowed initial value and replaces the accumulator with each owned callback result.
#[export_name = "reml_std_collections_list_fold"]
pub extern "C" fn reml_std_collections_list_fold_export(
    list: *mut c_void,
    init: *mut c_void,
    closure: *mut c_void,
) -> *mut c_void {
    unsafe { inc_ref(init) };
    let mut state = init;
    if closure.is_null() {
        return state;
    }
    let before = unsafe { crate::reml_panic_generation() };
    for value in unsafe { RetainedIterInput::from_list(list) } {
        let mut args = [state, value];
        let next = unsafe { crate::reml_call_propagating(closure, 2, args.as_mut_ptr()) };
        unsafe { dec_ref(state) };
        if unsafe { crate::reml_panic_generation() } != before {
            return std::ptr::null_mut();
        }
        state = next;
    }
    state
}

/// Canonical type-erased generic ABI for `List.for_each`. Releases each callback result
/// and returns Reml unit as a null pointer.
#[export_name = "reml_std_collections_list_for_each"]
pub extern "C" fn reml_std_collections_list_for_each_export(
    list: *mut c_void,
    closure: *mut c_void,
) -> *mut c_void {
    if closure.is_null() {
        return std::ptr::null_mut();
    }
    callback::propagating(|| {
        for value in unsafe { runtime_collect_ptr_list(list) } {
            let result = unsafe { list_call_one(closure, value) };
            unsafe { dec_ref(result) };
            if callback::panicked() {
                break;
            }
        }
        std::ptr::null_mut()
    })
}

/// Canonical type-erased generic ABI for `List.get`. Out-of-range indices return null for `None`.
/// A successful result owns its option payload independently of the input list.
#[export_name = "reml_std_collections_list_get"]
pub extern "C" fn reml_std_collections_list_get_export(
    list: *mut c_void,
    index: i64,
) -> *mut c_void {
    let Ok(index) = usize::try_from(index) else {
        return std::ptr::null_mut();
    };
    let Some(value) = (unsafe { borrowed_list_item(list, index) }) else {
        return std::ptr::null_mut();
    };
    unsafe { inc_ref(value) };
    value
}

/// Reads the item at `index` without visiting the items after it.
unsafe fn borrowed_list_item(list: *mut c_void, index: usize) -> Option<*mut c_void> {
    if list.is_null() {
        return None;
    }
    if unsafe { reml_get_type_tag(list) } == REML_TAG_ARRAY {
        let array = unsafe { &*list.cast::<RemlArray>() };
        let len = usize::try_from(array.len).unwrap_or(0);
        return (index < len && !array.items.is_null()).then(|| unsafe { *array.items.add(index) });
    }
    let mut node = list.cast::<crate::parse::ffi::reml_list_node_t>();
    for _ in 0..index {
        if node.is_null() {
            return None;
        }
        node = unsafe { (*node).tail };
    }
    (!node.is_null()).then(|| unsafe { (*node).head })
}

/// Canonical type-erased generic ABI for `List.sort_by`.
/// Calls the key selector exactly once per item and preserves input order for equal keys.
#[export_name = "reml_std_collections_list_sort_by"]
pub extern "C" fn reml_std_collections_list_sort_by_export(
    list: *mut c_void,
    selector: *mut c_void,
) -> *mut c_void {
    let values = unsafe { runtime_collect_ptr_list(list) };
    if selector.is_null() {
        return unsafe { runtime_build_ptr_list_payload(&values) };
    }
    callback::propagating(|| {
        let mut keyed = list_selector_keys(values, selector);
        let result = if callback::panicked() {
            std::ptr::null_mut()
        } else {
            sort_list_keys(&mut keyed);
            let sorted = keyed.iter().map(|(value, _)| *value).collect::<Vec<_>>();
            unsafe { runtime_build_ptr_list_payload(&sorted) }
        };
        for (_, key) in keyed {
            unsafe { dec_ref(key) };
        }
        result
    })
}

/// Canonical generic value ABI, separate from the historical i64 singleton ABI.
pub extern "C" fn reml_std_collections_list_singleton_export(value: *mut c_void) -> *mut c_void {
    unsafe { reml_std_collections_list_singleton(value) }
}

pub extern "C" fn reml_runtime_list_is_empty(list: *mut c_void) -> bool {
    unsafe { List_u002Eis_empty(list) }
}

pub extern "C" fn reml_runtime_std_collections_list_is_empty(list: *mut c_void) -> bool {
    reml_runtime_list_is_empty(list)
}

pub extern "C" fn reml_runtime_list_length(list: *mut c_void) -> i64 {
    unsafe { List_u002Elength(list) }
}

pub extern "C" fn reml_runtime_std_collections_list_length(list: *mut c_void) -> i64 {
    reml_runtime_list_length(list)
}

pub extern "C" fn reml_std_collections_list_len_export(list: *mut c_void) -> i64 {
    unsafe { reml_std_collections_list_len(list) }
}

/// Type-erased generic ABI for `List.any`. Stops at the first match.
#[export_name = "reml_std_collections_list_any"]
pub extern "C" fn reml_std_collections_list_any_export(
    list: *mut c_void,
    predicate: *mut c_void,
) -> bool {
    if predicate.is_null() {
        return false;
    }
    callback::propagating(|| {
        unsafe { runtime_collect_ptr_list(list) }
            .into_iter()
            .any(|value| runtime_iter_predicate(predicate, value) || callback::panicked())
    })
}

/// Type-erased generic ABI for `List.contains`. Short-circuits using canonical collection equality.
#[export_name = "reml_std_collections_list_contains"]
pub extern "C" fn reml_std_collections_list_contains_export(
    list: *mut c_void,
    value: *mut c_void,
) -> bool {
    unsafe { runtime_collect_ptr_list(list) }
        .into_iter()
        .any(|candidate| unsafe { runtime_collection_value_equals(candidate, value) })
}

#[export_name = "List_u002Ezip"]
pub extern "C" fn reml_runtime_list_zip(left: *mut c_void, right: *mut c_void) -> *mut c_void {
    let left_values = unsafe { runtime_collect_ptr_list(left) };
    let right_values = unsafe { runtime_collect_ptr_list(right) };
    let mut pairs = Vec::with_capacity(left_values.len().min(right_values.len()));
    for (left_value, right_value) in left_values.into_iter().zip(right_values.into_iter()) {
        let mut fields = [left_value, right_value];
        pairs.push(unsafe { reml_tuple_from(fields.len() as i64, fields.as_mut_ptr()) });
    }
    let zipped = unsafe { runtime_build_ptr_list_payload(&pairs) };
    for pair in pairs {
        unsafe { dec_ref(pair) };
    }
    zipped
}

#[export_name = "std_u002Ecollections_u002Elist_u002Ezip"]
pub extern "C" fn reml_runtime_std_collections_list_zip(
    left: *mut c_void,
    right: *mut c_void,
) -> *mut c_void {
    reml_runtime_list_zip(left, right)
}

/// Type-erased generic ABI for `list.from_iter`. Traverses the iterator and returns an owned list in a result.
#[export_name = "reml_std_collections_list_from_iter"]
pub extern "C" fn reml_std_collections_list_from_iter_export(iter_ptr: *mut c_void) -> *mut c_void {
    let result = super::collections_container_abi::runtime_collect_list_propagating(
        iter_ptr,
        "std.collections.list.from_iter",
        "collections.list.from_iter.invalid_input",
    );
    if !unsafe { super::reml_is_ctor_tag(result, super::RESULT_TAG_OK) } {
        return result;
    }
    unsafe {
        let outcome = super::reml_adt_payload(result);
        let value = super::reml_record_pattern_field(outcome, c"value".as_ptr(), c"0".as_ptr());
        inc_ref(value);
        dec_ref(result);
        ok_result(value)
    }
}

/// Type-erased generic ABI for `list.insert`. Returns a new list in a result without changing the input.
#[export_name = "reml_std_collections_list_insert"]
pub extern "C" fn reml_std_collections_list_insert_export(
    list: *mut c_void,
    index: i64,
    value: *mut c_void,
) -> *mut c_void {
    let mut values = unsafe { runtime_collect_ptr_list(list) };
    let Some(position) = list_index_position(index, values.len(), true) else {
        return unsafe { runtime_bounds_error(index, values.len(), "List.insert") };
    };
    values.insert(position, value);
    ok_result(unsafe { runtime_build_ptr_list_payload(&values) })
}

#[export_name = "reml_std_collections_list_to_iter"]
pub extern "C" fn reml_std_collections_list_to_iter_export(list: *mut c_void) -> *mut c_void {
    unsafe { List_u002Eiter(list) }
}

#[export_name = "reml_std_collections_list_remove"]
pub extern "C" fn reml_std_collections_list_remove_export(
    list: *mut c_void,
    index: i64,
) -> *mut c_void {
    let mut values = unsafe { runtime_collect_ptr_list(list) };
    let Some(position) = list_index_position(index, values.len(), false) else {
        return unsafe { runtime_bounds_error(index, values.len(), "List.remove") };
    };
    let removed = values.remove(position);
    let remainder = unsafe { runtime_build_ptr_list_payload(&values) };
    let mut fields = [removed, remainder];
    let pair = unsafe { reml_tuple_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe { dec_ref(remainder) };
    ok_result(pair)
}

#[export_name = "reml_std_collections_list_slice"]
pub extern "C" fn reml_std_collections_list_slice_export(
    list: *mut c_void,
    range: *mut c_void,
) -> *mut c_void {
    const INVALID_RANGE_TAG: i32 = 2;
    let values = unsafe { runtime_collect_ptr_list(list) };
    let (start_index, end_index) = match list_slice_indices(range, values.len()) {
        Ok(indices) => indices,
        Err(start) => {
            return unsafe {
                runtime_bounds_error_with_kind(start, values.len(), INVALID_RANGE_TAG, "List.slice")
            }
        }
    };
    ok_result(unsafe { runtime_build_ptr_list_payload(&values[start_index..end_index]) })
}

fn list_selector_keys(
    values: Vec<*mut c_void>,
    selector: *mut c_void,
) -> Vec<(*mut c_void, *mut c_void)> {
    let mut keyed = Vec::with_capacity(values.len());
    for value in values {
        let key = unsafe { list_call_one(selector, value) };
        keyed.push((value, key));
        if callback::panicked() {
            break;
        }
    }
    keyed
}

fn sort_list_keys(keyed: &mut [(*mut c_void, *mut c_void)]) {
    keyed.sort_by(|(_, left), (_, right)| {
        unsafe { reml_collection_value_compare(*left as usize, *right as usize) }.cmp(&0)
    });
}

unsafe fn list_call_one(closure: *mut c_void, value: *mut c_void) -> *mut c_void {
    let mut args = [value];
    unsafe { callback::call(closure, &mut args) }
}

fn list_index_position(index: i64, length: usize, allow_end: bool) -> Option<usize> {
    let position = usize::try_from(index).ok()?;
    (position < length || (allow_end && position == length)).then_some(position)
}

fn list_slice_indices(range: *mut c_void, length: usize) -> Result<(usize, usize), i64> {
    if range.is_null() {
        return Err(0);
    }
    let start_value = unsafe { reml_tuple_get(range, 0) };
    let end_value = unsafe { reml_tuple_get(range, 1) };
    if start_value.is_null() || end_value.is_null() {
        return Err(0);
    }
    let start = unsafe { reml_unbox_i64(start_value) };
    let end = unsafe { reml_unbox_i64(end_value) };
    let (Ok(start_index), Ok(end_index)) = (usize::try_from(start), usize::try_from(end)) else {
        return Err(start);
    };
    if start_index > end_index || end_index > length {
        return Err(start);
    }
    Ok((start_index, end_index))
}

#[cfg(test)]
mod list_boundary_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static SELECTOR_CALLS: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "C" {
        fn reml_closure_new(env: *mut c_void, code: *mut c_void) -> *mut c_void;
    }
    unsafe extern "C" fn equal_key(
        _env: *mut c_void,
        count: i64,
        _args: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(count, 1);
        SELECTOR_CALLS.fetch_add(1, Ordering::SeqCst);
        unsafe { reml_box_i64(0) }
    }

    #[test]
    fn array_pop_front_and_stable_selection_preserve_ownership_and_single_evaluation() {
        unsafe {
            let mut items = [reml_box_i64(3), reml_box_i64(1), reml_box_i64(2)];
            let array = reml_array_from(items.len() as i64, items.as_mut_ptr());
            for item in items {
                dec_ref(item);
            }
            let pair = reml_runtime_list_pop_front(array);
            dec_ref(array);
            assert_eq!(crate::reml_unbox_i64(reml_tuple_get(pair, 0)), 3);
            let tail = reml_tuple_get(pair, 1);
            assert_eq!(
                runtime_collect_ptr_list(tail)
                    .into_iter()
                    .map(|p| crate::reml_unbox_i64(p))
                    .collect::<Vec<_>>(),
                vec![1, 2]
            );
            dec_ref(pair);
            let list =
                crate::runtime_owned_list(vec![reml_box_i64(3), reml_box_i64(1), reml_box_i64(2)]);
            SELECTOR_CALLS.store(0, Ordering::SeqCst);
            let selector = reml_closure_new(std::ptr::null_mut(), equal_key as *mut c_void);
            let sorted = reml_std_collections_list_sort_by_export(list, selector);
            assert_eq!(SELECTOR_CALLS.load(Ordering::SeqCst), 3);
            dec_ref(selector);
            dec_ref(list);
            assert_eq!(
                runtime_collect_ptr_list(sorted)
                    .into_iter()
                    .map(|p| crate::reml_unbox_i64(p))
                    .collect::<Vec<_>>(),
                vec![3, 1, 2]
            );
            dec_ref(sorted);
        }
    }

    #[test]
    fn list_index_and_slice_preserve_validation_precedence_and_bounds() {
        unsafe {
            let list = crate::runtime_owned_list(vec![reml_box_i64(10), reml_box_i64(20)]);
            let value = reml_box_i64(30);
            let inserted = reml_std_collections_list_insert_export(list, 2, value);
            assert!(crate::reml_is_ctor_tag(inserted, crate::RESULT_TAG_OK));
            dec_ref(inserted);
            dec_ref(value);
            for index in [-1, 2, 99] {
                let rejected = reml_std_collections_list_remove_export(list, index);
                assert!(crate::reml_is_ctor_tag(rejected, crate::RESULT_TAG_ERR));
                dec_ref(rejected);
            }
            let rejected = reml_std_collections_list_slice_export(list, std::ptr::null_mut());
            assert!(crate::reml_is_ctor_tag(rejected, crate::RESULT_TAG_ERR));
            dec_ref(rejected);
            for (start, end, valid) in [
                (-1, -2, false),
                (0, -1, false),
                (2, 1, false),
                (0, 3, false),
                (2, 2, true),
                (0, 2, true),
            ] {
                let mut fields = [reml_box_i64(start), reml_box_i64(end)];
                let range = reml_tuple_from(2, fields.as_mut_ptr());
                for field in fields {
                    dec_ref(field);
                }
                let result = reml_std_collections_list_slice_export(list, range);
                assert!(crate::reml_is_ctor_tag(
                    result,
                    if valid {
                        crate::RESULT_TAG_OK
                    } else {
                        crate::RESULT_TAG_ERR
                    }
                ));
                if !valid {
                    let error = crate::p50_errors_record_fields(crate::reml_adt_payload(result), 4)
                        .unwrap();
                    assert!(crate::reml_is_ctor_tag(error[0], 2));
                    assert_eq!(crate::reml_unbox_i64(error[1]), start);
                }
                dec_ref(result);
                dec_ref(range);
            }
            let mut fields = [std::ptr::null_mut(), reml_box_i64(1)];
            let range = reml_tuple_from(2, fields.as_mut_ptr());
            dec_ref(fields[1]);
            let rejected = reml_std_collections_list_slice_export(list, range);
            let error =
                crate::p50_errors_record_fields(crate::reml_adt_payload(rejected), 4).unwrap();
            assert_eq!(crate::reml_unbox_i64(error[1]), 0);
            dec_ref(rejected);
            dec_ref(range);
            assert_eq!(runtime_collect_ptr_list(list).len(), 2);
            dec_ref(list);
        }
    }
}

pub(crate) unsafe fn runtime_collect_ptr_list(list_ptr: *mut c_void) -> Vec<*mut c_void> {
    let mut values = Vec::new();
    if list_ptr.is_null() {
        return values;
    }
    if unsafe { reml_get_type_tag(list_ptr) } == REML_TAG_ARRAY {
        let array = unsafe { &*(list_ptr as *const RemlArray) };
        unsafe { collect_array_borrows(array, &mut values) };
        return values;
    }
    unsafe { collect_list_borrows(list_ptr.cast(), &mut values) };
    values
}

/// Internal boundary for reading a type-erased list's length from the random APIs.
pub(crate) unsafe fn runtime_random_list_len(list_ptr: *mut c_void) -> usize {
    if list_ptr.is_null() {
        return 0;
    }
    if unsafe { reml_get_type_tag(list_ptr) } == REML_TAG_ARRAY {
        let array = unsafe { &*list_ptr.cast::<RemlArray>() };
        return usize::try_from(array.len).unwrap_or(0);
    }
    let mut node = list_ptr.cast::<crate::parse::ffi::reml_list_node_t>();
    let mut len = 0;
    while !node.is_null() {
        len += 1;
        node = unsafe { (*node).tail };
    }
    len
}

/// Builds an independent owned list by retaining elements at the requested positions of a borrowed list.
pub(crate) unsafe fn runtime_random_build_sample(
    list_ptr: *mut c_void,
    indices: &[usize],
) -> Option<*mut c_void> {
    unsafe {
        build_sample_with(list_ptr, indices, || {
            reml_private_mem_alloc_try(std::mem::size_of::<crate::parse::ffi::reml_list_node_t>())
        })
    }
}

unsafe fn build_sample_with(
    list_ptr: *mut c_void,
    indices: &[usize],
    mut allocate_node: impl FnMut() -> *mut c_void,
) -> Option<*mut c_void> {
    use crate::parse::ffi::reml_list_node_t;

    let mut values = Vec::new();
    values
        .try_reserve_exact(unsafe { runtime_random_list_len(list_ptr) })
        .ok()?;
    if !list_ptr.is_null() {
        if unsafe { reml_get_type_tag(list_ptr) } == REML_TAG_ARRAY {
            unsafe { collect_array_borrows(&*list_ptr.cast::<RemlArray>(), &mut values) };
        } else {
            unsafe { collect_list_borrows(list_ptr.cast(), &mut values) };
        }
    }
    let mut tail: *mut reml_list_node_t = std::ptr::null_mut();
    for &index in indices.iter().rev() {
        let Some(&head) = values.get(index) else {
            unsafe { dec_ref(tail.cast()) };
            return None;
        };
        let node = allocate_node().cast::<reml_list_node_t>();
        if node.is_null() {
            unsafe { dec_ref(tail.cast()) };
            return None;
        }
        unsafe {
            inc_ref(head);
            reml_set_type_tag(node.cast(), REML_TAG_LIST);
            node.write(reml_list_node_t { head, tail });
        }
        tail = node;
    }
    Some(tail.cast())
}

pub(crate) unsafe fn runtime_build_ptr_list_payload(values: &[*mut c_void]) -> *mut c_void {
    let mut list = unsafe { List_u002Eempty() };
    for &value in values.iter().rev() {
        list = unsafe { runtime_list_push_front_owned_local(list, value) };
    }
    list
}

/// Builds an owned List from borrowed inputs and releases the previous local list owner.
pub(crate) unsafe fn runtime_list_push_back_owned_local(
    list: *mut c_void,
    value: *mut c_void,
) -> *mut c_void {
    let next = unsafe { List_u002Epush_back(list, value) };
    unsafe { dec_ref(list) };
    next
}

/// Builds an owned List from borrowed inputs and releases the previous local list owner.
pub(crate) unsafe fn runtime_list_push_front_owned_local(
    list: *mut c_void,
    value: *mut c_void,
) -> *mut c_void {
    let next = unsafe { List_u002Epush_front(list, value) };
    unsafe { dec_ref(list) };
    next
}

unsafe fn collect_array_borrows(array: &RemlArray, values: &mut Vec<*mut c_void>) {
    if array.len <= 0 || array.items.is_null() {
        return;
    }
    for index in 0..array.len as usize {
        values.push(unsafe { *array.items.add(index) });
    }
}

unsafe fn collect_list_borrows(
    mut node: *mut crate::parse::ffi::reml_list_node_t,
    values: &mut Vec<*mut c_void>,
) {
    while !node.is_null() {
        values.push(unsafe { (*node).head });
        node = unsafe { (*node).tail };
    }
}

#[cfg(test)]
mod native_list_bridge_boundary_tests {
    use super::*;

    #[test]
    fn get_reads_lists_and_arrays_and_rejects_positions_outside_them() {
        unsafe {
            let mut items = [reml_box_i64(7), reml_box_i64(8), reml_box_i64(9)];
            let list = runtime_build_ptr_list_payload(&items);
            let array = crate::reml_array_from(3, items.as_mut_ptr());
            for item in items {
                dec_ref(item);
            }
            for source in [list, array] {
                for (index, item) in items.into_iter().enumerate() {
                    let found = reml_std_collections_list_get_export(source, index as i64);
                    assert_eq!(found, item);
                    dec_ref(found);
                }
                for index in [-1, 3, i64::MAX] {
                    assert!(reml_std_collections_list_get_export(source, index).is_null());
                }
                dec_ref(source);
            }
            assert!(reml_std_collections_list_get_export(std::ptr::null_mut(), 0).is_null());
        }
    }

    #[test]
    fn incomplete_sample_leaves_borrowed_list_and_its_elements_usable() {
        unsafe {
            let value = reml_box_i64(7);
            let source = runtime_build_ptr_list_payload(&[value, value]);
            let mut requested = 0;
            let output = build_sample_with(source, &[0, 1], || {
                requested += 1;
                if requested == 1 {
                    reml_private_mem_alloc_try(std::mem::size_of::<
                        crate::parse::ffi::reml_list_node_t,
                    >())
                } else {
                    std::ptr::null_mut()
                }
            });
            assert!(output.is_none());
            assert_eq!(requested, 2);
            assert_eq!(runtime_collect_ptr_list(source), [value, value]);
            assert_eq!(reml_unbox_i64(value), 7);
            dec_ref(source);
            dec_ref(value);
        }
    }
    #[test]
    fn array_snapshot_preserves_null_slots_and_sample_order() {
        unsafe {
            let one = reml_box_i64(1);
            let two = reml_box_i64(2);
            let mut children = [one, std::ptr::null_mut(), two];
            let array = reml_array_from(3, children.as_mut_ptr());
            dec_ref(one);
            dec_ref(two);
            assert_eq!(runtime_collect_ptr_list(array), children);
            assert_eq!(runtime_random_list_len(array), 3);
            assert!(runtime_random_build_sample(array, &[3]).is_none());
            let sample = runtime_random_build_sample(array, &[2, 0, 2]).unwrap();
            assert_eq!(runtime_collect_ptr_list(sample), [two, one, two]);
            dec_ref(array);
            let snapshot = runtime_collect_ptr_list(sample);
            assert_eq!(
                snapshot
                    .iter()
                    .map(|v| reml_unbox_i64(*v))
                    .collect::<Vec<_>>(),
                [2, 1, 2]
            );
            dec_ref(sample);
            let empty = reml_array_from(0, std::ptr::null_mut());
            assert!(runtime_collect_ptr_list(empty).is_empty());
            (*(empty as *mut RemlArray)).len = -1;
            assert!(runtime_collect_ptr_list(empty).is_empty());
            (*(empty as *mut RemlArray)).len = 0;
            dec_ref(empty);
            assert!(runtime_collect_ptr_list(std::ptr::null_mut()).is_empty());
        }
    }

    #[test]
    fn list_local_owner_transfer_and_sample_independent_lifetime() {
        unsafe {
            let one = reml_box_i64(1);
            let two = reml_box_i64(2);
            let mut list = List_u002Eempty();
            list = runtime_list_push_back_owned_local(list, two);
            list = runtime_list_push_front_owned_local(list, one);
            dec_ref(one);
            dec_ref(two);
            assert_eq!(runtime_collect_ptr_list(list), [one, two]);
            assert_eq!(runtime_random_list_len(list), 2);
            let sample = runtime_random_build_sample(list, &[1, 0, 1]).unwrap();
            assert_eq!(runtime_collect_ptr_list(sample), [two, one, two]);
            assert!(runtime_random_build_sample(list, &[0, 2]).is_none());
            let empty = runtime_random_build_sample(list, &[]).unwrap();
            assert!(runtime_collect_ptr_list(empty).is_empty());
            dec_ref(empty);
            dec_ref(list);
            let snapshot = runtime_collect_ptr_list(sample);
            assert_eq!(
                snapshot
                    .iter()
                    .map(|v| reml_unbox_i64(*v))
                    .collect::<Vec<_>>(),
                [2, 1, 2]
            );
            dec_ref(sample);
            let empty = runtime_build_ptr_list_payload(&[]);
            assert!(runtime_collect_ptr_list(empty).is_empty());
            dec_ref(empty);
        }
    }
}
