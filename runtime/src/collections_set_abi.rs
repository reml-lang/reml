//! Native set layout, borrowed views, persistent ownership, and set operations.
use super::collections_key_abi::{
    key_layout_source, reml_collection_key_equals_in, reml_collection_key_layout_attach,
    reml_collection_key_layout_inherit, reml_collection_key_order_in, KeyLayoutOwner,
};
use super::{
    dec_ref, inc_ref, reml_get_type_tag, reml_set_contains, reml_set_insert, reml_set_new,
    runtime_build_ptr_list_payload, runtime_collect_ptr_list, RemlArray, REML_TAG_ARRAY,
    REML_TAG_SET,
};
use std::ffi::c_void;

#[repr(C)]
struct RemlCollectionsSetHandle {
    len: i64,
    capacity: i64,
    items: *mut *mut c_void,
    root: *mut c_void,
}

unsafe extern "C" {
    /// Elements of a set in order, built on first use. Read elements only through this.
    fn reml_set_items(set: *mut c_void) -> *mut *mut c_void;
}

/// Checks the type tag and recorded sizes without building the element array. Use it where a
/// set is only inserted into or searched, so those calls stay O(log n).
unsafe fn runtime_set_is_valid(set_ptr: *mut c_void) -> bool {
    if set_ptr.is_null() || unsafe { reml_get_type_tag(set_ptr) } != REML_TAG_SET {
        return false;
    }
    let handle = unsafe { &*(set_ptr as *const RemlCollectionsSetHandle) };
    handle.len >= 0 && handle.capacity >= handle.len
}

pub(super) unsafe fn runtime_set_values<'a>(set_ptr: *mut c_void) -> Option<&'a [*mut c_void]> {
    if set_ptr.is_null() || unsafe { reml_get_type_tag(set_ptr) } != REML_TAG_SET {
        return None;
    }
    let handle = unsafe { &*(set_ptr as *const RemlCollectionsSetHandle) };
    if handle.len < 0 || handle.capacity < handle.len {
        return None;
    }
    if handle.len == 0 {
        return Some(&[]);
    }
    let items = unsafe { reml_set_items(set_ptr) };
    if items.is_null() {
        return None;
    }
    Some(unsafe { std::slice::from_raw_parts(items, handle.len as usize) })
}

pub(super) fn collections_set_into_ptr(
    values: Vec<*mut c_void>,
    retain_values: bool,
) -> *mut c_void {
    fill_set(unsafe { reml_set_new() }, values, retain_values)
}

fn fill_set(mut set: *mut c_void, values: Vec<*mut c_void>, retain_values: bool) -> *mut c_void {
    for value in values {
        let next = unsafe { reml_set_insert(set, value) };
        unsafe { dec_ref(set) };
        set = next;
        if !retain_values {
            unsafe { dec_ref(value) };
        }
    }
    set
}

#[no_mangle]
pub extern "C" fn Set_u002Efrom_list(values: *mut c_void) -> *mut c_void {
    unsafe { set_from_list(values, std::ptr::null_mut()) }
}

unsafe fn set_from_list(values: *mut c_void, layout: *mut c_void) -> *mut c_void {
    let set = unsafe { reml_set_new() };
    unsafe { reml_collection_key_layout_attach(set, layout) };
    let mut incoming = unsafe { set_input_values(values) };
    incoming.sort_by(|left, right| {
        (unsafe { reml_collection_key_order_in(set, *left as usize, *right as usize) }).cmp(&0)
    });
    incoming.dedup_by(|left, right| unsafe {
        reml_collection_key_equals_in(set, *left as usize, *right as usize)
    });
    fill_set(set, incoming, true)
}

#[no_mangle]
pub unsafe extern "C" fn reml_set_from_list_typed(
    values: *mut c_void,
    data: *const u8,
    length: i64,
) -> *mut c_void {
    let Some(layout) = (unsafe { KeyLayoutOwner::new(data, length) }) else {
        return std::ptr::null_mut();
    };
    unsafe { set_from_list(values, layout.get()) }
}

#[no_mangle]
pub unsafe extern "C" fn reml_set_empty_typed(data: *const u8, length: i64) -> *mut c_void {
    let Some(layout) = (unsafe { KeyLayoutOwner::new(data, length) }) else {
        return std::ptr::null_mut();
    };
    let set = unsafe { reml_set_new() };
    unsafe { reml_collection_key_layout_attach(set, layout.get()) };
    set
}

fn set_result(source: *const c_void, values: Vec<*mut c_void>) -> *mut c_void {
    let set = unsafe { reml_set_new() };
    unsafe { reml_collection_key_layout_inherit(set, source) };
    fill_set(set, values, true)
}

#[no_mangle]
pub extern "C" fn Set_u002Eempty_set() -> *mut c_void {
    unsafe { reml_set_new() }
}

#[export_name = "reml_std_collections_set_empty_set"]
pub extern "C" fn reml_std_collections_set_empty_set_export() -> *mut c_void {
    Set_u002Eempty_set()
}

#[no_mangle]
pub extern "C" fn Set_u002Einsert(set_ptr: *mut c_void, value: *mut c_void) -> *mut c_void {
    if !unsafe { runtime_set_is_valid(set_ptr) } {
        return std::ptr::null_mut();
    }
    unsafe { reml_set_insert(set_ptr, value) }
}

#[export_name = "reml_std_collections_set_insert"]
pub extern "C" fn reml_std_collections_set_insert_export(
    set_ptr: *mut c_void,
    value: *mut c_void,
) -> *mut c_void {
    Set_u002Einsert(set_ptr, value)
}

#[no_mangle]
pub extern "C" fn Set_u002Econtains(set_ptr: *mut c_void, value: *mut c_void) -> bool {
    if !unsafe { runtime_set_is_valid(set_ptr) } {
        return false;
    }
    unsafe { reml_set_contains(set_ptr, value) != 0 }
}

#[export_name = "reml_std_collections_set_contains"]
pub extern "C" fn reml_std_collections_set_contains_export(
    set_ptr: *mut c_void,
    value: *mut c_void,
) -> bool {
    Set_u002Econtains(set_ptr, value)
}

#[export_name = "reml_std_collections_set_from_list"]
pub extern "C" fn reml_std_collections_set_from_list_export(values: *mut c_void) -> *mut c_void {
    Set_u002Efrom_list(values)
}

#[no_mangle]
pub extern "C" fn Set_u002Edifference(left: *mut c_void, right: *mut c_void) -> *mut c_void {
    if left.is_null() {
        return set_result(right, Vec::new());
    }
    let Some(lhs_values) = (unsafe { runtime_set_values(left) }) else {
        return std::ptr::null_mut();
    };
    let rhs_values = if right.is_null() {
        &[]
    } else {
        let Some(values) = (unsafe { runtime_set_values(right) }) else {
            return std::ptr::null_mut();
        };
        values
    };
    let source = unsafe { key_layout_source(left, right) };
    let values = lhs_values
        .iter()
        .copied()
        .filter(|value| {
            !rhs_values.iter().any(|candidate| unsafe {
                reml_collection_key_equals_in(source, *candidate as usize, *value as usize)
            })
        })
        .collect::<Vec<_>>();
    set_result(source, values)
}

#[export_name = "reml_std_collections_set_difference"]
pub extern "C" fn reml_std_collections_set_difference_export(
    left: *mut c_void,
    right: *mut c_void,
) -> *mut c_void {
    Set_u002Edifference(left, right)
}

#[export_name = "reml_std_collections_set_intersection"]
pub extern "C" fn reml_std_collections_set_intersection_export(
    left: *mut c_void,
    right: *mut c_void,
) -> *mut c_void {
    let (Some(lhs_values), Some(rhs_values)) = (
        (unsafe { runtime_set_values(left) }),
        (unsafe { runtime_set_values(right) }),
    ) else {
        return std::ptr::null_mut();
    };
    let source = unsafe { key_layout_source(left, right) };
    let values = lhs_values
        .iter()
        .copied()
        .filter(|value| {
            rhs_values.iter().any(|candidate| unsafe {
                reml_collection_key_equals_in(source, *candidate as usize, *value as usize)
            })
        })
        .collect::<Vec<_>>();
    set_result(source, values)
}

#[export_name = "reml_std_collections_set_union"]
pub extern "C" fn reml_std_collections_set_union_export(
    left: *mut c_void,
    right: *mut c_void,
) -> *mut c_void {
    let (Some(lhs_values), Some(rhs_values)) = (
        (unsafe { runtime_set_values(left) }),
        (unsafe { runtime_set_values(right) }),
    ) else {
        return std::ptr::null_mut();
    };
    let source = unsafe { key_layout_source(left, right) };
    let mut values = lhs_values.to_vec();
    for value in rhs_values {
        if !values.iter().any(|candidate| unsafe {
            reml_collection_key_equals_in(source, *candidate as usize, *value as usize)
        }) {
            values.push(*value);
        }
    }
    set_result(source, values)
}

#[no_mangle]
pub extern "C" fn Set_u002Eto_list(set_ptr: *mut c_void) -> *mut c_void {
    let Some(values) = (unsafe { runtime_set_values(set_ptr) }) else {
        return std::ptr::null_mut();
    };
    unsafe { runtime_build_ptr_list_payload(values) }
}

#[export_name = "reml_std_collections_set_to_list"]
pub extern "C" fn reml_std_collections_set_to_list_export(set_ptr: *mut c_void) -> *mut c_void {
    Set_u002Eto_list(set_ptr)
}

#[no_mangle]
pub extern "C" fn Set_u002Eis_empty(set_ptr: *mut c_void) -> bool {
    set_ptr.is_null()
        || (unsafe { runtime_set_is_valid(set_ptr) }
            && unsafe { (*(set_ptr as *const RemlCollectionsSetHandle)).len } == 0)
}

#[export_name = "reml_std_collections_set_is_empty"]
pub extern "C" fn reml_std_collections_set_is_empty_export(set_ptr: *mut c_void) -> bool {
    Set_u002Eis_empty(set_ptr)
}

#[export_name = "reml_std_collections_set_retain_v1"]
/// Adds a shared owner for the set.
///
/// # Safety
///
/// `set_ptr` must be null or a live Reml reference-counted set handle returned by this runtime.
pub unsafe extern "C" fn reml_std_collections_set_retain(set_ptr: *mut c_void) {
    if !set_ptr.is_null() {
        unsafe { inc_ref(set_ptr) };
    }
}

#[export_name = "reml_std_collections_set_release_v1"]
/// Releases one shared owner for the set.
///
/// # Safety
///
/// `set_ptr` must be null or a live Reml reference-counted set handle with the corresponding owner.
pub unsafe extern "C" fn reml_std_collections_set_release(set_ptr: *mut c_void) {
    if !set_ptr.is_null() {
        unsafe { dec_ref(set_ptr) };
    }
}

unsafe fn set_input_values(values: *mut c_void) -> Vec<*mut c_void> {
    if values.is_null() {
        Vec::new()
    } else if unsafe { reml_get_type_tag(values) } == REML_TAG_ARRAY {
        let array = unsafe { &*(values as *const RemlArray) };
        if array.items.is_null() || array.len <= 0 {
            Vec::new()
        } else {
            (0..array.len)
                .map(|index| unsafe { *array.items.add(index as usize) })
                .collect::<Vec<_>>()
        }
    } else {
        unsafe { runtime_collect_ptr_list(values) }
    }
}

#[cfg(test)]
mod set_boundary_tests {
    use super::*;
    use crate::{reml_box_i64, reml_unbox_i64};

    #[test]
    fn set_view_checks_type_length_capacity_and_nil_precedence() {
        let invalid = unsafe { reml_box_i64(7) };
        assert!(unsafe { runtime_set_values(invalid) }.is_none());
        assert!(unsafe { runtime_set_values(std::ptr::null_mut()) }.is_none());
        assert!(Set_u002Eis_empty(std::ptr::null_mut()));
        assert!(!Set_u002Eis_empty(invalid));
        let empty = Set_u002Edifference(std::ptr::null_mut(), invalid);
        assert!(unsafe { runtime_set_values(empty) }.unwrap().is_empty());
        assert!(reml_std_collections_set_union_export(std::ptr::null_mut(), empty).is_null());
        assert!(
            reml_std_collections_set_intersection_export(empty, std::ptr::null_mut()).is_null()
        );
        let handle = empty as *mut RemlCollectionsSetHandle;
        let original_capacity = unsafe { (*handle).capacity };
        unsafe {
            (*handle).len = -1;
        }
        assert!(unsafe { runtime_set_values(empty) }.is_none());
        unsafe {
            (*handle).len = 1;
            (*handle).capacity = 0;
        }
        assert!(unsafe { runtime_set_values(empty) }.is_none());
        unsafe {
            (*handle).capacity = 1;
        }
        assert!(unsafe { runtime_set_values(empty) }.is_none());
        unsafe {
            (*handle).len = 0;
            (*handle).capacity = original_capacity;
        }
        assert!(unsafe { runtime_set_values(empty) }.unwrap().is_empty());
        unsafe {
            dec_ref(empty);
            dec_ref(invalid);
        }
    }

    #[test]
    fn array_conversion_and_set_operations_own_elements_independently_of_inputs() {
        let first = unsafe { reml_box_i64(1) };
        let equal = unsafe { reml_box_i64(1) };
        let second = unsafe { reml_box_i64(2) };
        let mut items = [first, equal, second];
        let array = unsafe { crate::reml_array_from(3, items.as_mut_ptr()) };
        let original = Set_u002Efrom_list(array);
        let right = collections_set_into_ptr(vec![second], true);
        let difference = Set_u002Edifference(original, right);
        let intersection = reml_std_collections_set_intersection_export(original, right);
        let union = reml_std_collections_set_union_export(original, right);
        unsafe {
            dec_ref(array);
            dec_ref(first);
            dec_ref(equal);
            dec_ref(second);
            dec_ref(original);
            dec_ref(right);
        }
        for (set, expected) in [
            (difference, vec![1]),
            (intersection, vec![2]),
            (union, vec![1, 2]),
        ] {
            let actual = unsafe { runtime_set_values(set) }
                .unwrap()
                .iter()
                .map(|v| unsafe { reml_unbox_i64(*v) })
                .collect::<Vec<_>>();
            assert_eq!(actual, expected);
            unsafe { dec_ref(set) };
        }
    }
}
