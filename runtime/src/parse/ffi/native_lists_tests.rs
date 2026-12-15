//! Compares cycles, node limits, shape, tags, rejected elements, and borrow order with the original List and Array code.
use super::*;
unsafe fn before_decode_linked_list_nodes(
    first: *mut reml_list_node_t,
    limit: usize,
) -> Result<Vec<*mut c_void>, ListDecodeError> {
    let mut values = Vec::new();
    let mut visited = HashSet::new();
    let mut node = first;
    while !node.is_null() {
        if !visited.insert(node as usize) {
            return Err(ListDecodeError::Cycle);
        }
        if values.len() >= limit {
            return Err(ListDecodeError::NodeLimitExceeded);
        }
        // SAFETY: caller guarantees that every node reached from `first` is readable.
        unsafe {
            values.push((*node).head);
            node = (*node).tail;
        }
    }
    Ok(values)
}

fn before_list_nodes_from_value(list: *mut c_void) -> Result<Vec<*mut c_void>, ListDecodeError> {
    if list.is_null() {
        return Ok(Vec::new());
    }
    let tag = unsafe { reml_get_type_tag(list) };
    if tag == REML_TAG_ARRAY {
        let array = list as *mut reml_array_t;
        let len = unsafe { (*array).len };
        if len > FFI_LIST_NODE_LIMIT as i64 {
            return Err(ListDecodeError::NodeLimitExceeded);
        }
        let items = unsafe { (*array).items };
        let input = AbiSliceInput::new(items.cast_const(), len);
        return unsafe { input.decode() }
            .map(|items| items.to_vec())
            .map_err(|_| ListDecodeError::InvalidArray);
    }
    if tag != 0 && tag != REML_TAG_LIST {
        return Err(ListDecodeError::UnexpectedTag(tag));
    }
    // SAFETY: tag 0 is the provisional ABI representation for list nodes. The
    // boundary cannot prove arbitrary foreign pointers readable; it can still
    // reject cycles and unbounded chains before consuming them indefinitely.
    unsafe { before_decode_linked_list_nodes(list.cast(), FFI_LIST_NODE_LIMIT) }
}

fn before_string_list_from_value(list: *mut c_void) -> Result<Vec<String>, ListDecodeError> {
    before_list_nodes_from_value(list)?
        .into_iter()
        .map(|item| string_from_value(item).ok_or(ListDecodeError::InvalidElement))
        .collect()
}
use super::super::{
    box_string_from_str, dec_ref, list_push_back_owned_local, reml_box_bool, List_u002Eempty,
};
unsafe extern "C" {
    #[link_name = "reml_array_from"]
    fn native_array(len: i64, items: *mut *mut c_void) -> *mut c_void;
}
#[test]
fn linked_lists_preserve_cycle_limit_and_order_validation() {
    for size in [0usize, 1, 2, 16, 65536] {
        let mut nodes = (0..size)
            .map(|i| reml_list_node_t {
                head: (i + 1) as *mut c_void,
                tail: std::ptr::null_mut(),
            })
            .collect::<Vec<_>>();
        for i in 0..size.saturating_sub(1) {
            nodes[i].tail = unsafe { nodes.as_mut_ptr().add(i + 1) };
        }
        let first = if size == 0 {
            std::ptr::null_mut()
        } else {
            nodes.as_mut_ptr()
        };
        for limit in [0, 1, size, size.saturating_sub(1), size + 1] {
            assert_eq!(
                unsafe { before_decode_linked_list_nodes(first, limit) },
                unsafe { decode_linked_list_nodes(first, limit) }
            );
        }
        if size > 0 {
            nodes[size - 1].tail = first;
            for limit in [size - 1, size, size + 1] {
                assert_eq!(
                    unsafe { before_decode_linked_list_nodes(first, limit) },
                    unsafe { decode_linked_list_nodes(first, limit) }
                );
            }
            assert_eq!(
                unsafe { decode_linked_list_nodes(first, size) },
                Err(ListDecodeError::Cycle)
            );
        }
    }
}
#[test]
fn native_arrays_preserve_shape_node_limit_and_tag_validation() {
    let mut items = [std::ptr::null_mut(), std::ptr::null_mut()];
    let array = unsafe { native_array(2, items.as_mut_ptr()) };
    assert_eq!(unsafe { reml_get_type_tag(array) }, REML_TAG_ARRAY);
    let view = array.cast::<reml_array_t>();
    let saved_len = unsafe { (*view).len };
    let saved_items = unsafe { (*view).items };
    for len in [i64::MIN, -1, 0, 1, 2, FFI_LIST_NODE_LIMIT as i64 + 1] {
        unsafe { (*view).len = len };
        assert_eq!(
            before_list_nodes_from_value(array),
            list_nodes_from_value(array)
        );
    }
    for len in [0, 1] {
        unsafe {
            (*view).len = len;
            (*view).items = std::ptr::null_mut()
        };
        assert_eq!(
            before_list_nodes_from_value(array),
            list_nodes_from_value(array)
        );
    }
    unsafe {
        (*view).len = saved_len;
        (*view).items = saved_items;
        dec_ref(array)
    };
    let invalid = unsafe { reml_box_bool(1) };
    assert_eq!(
        before_list_nodes_from_value(invalid),
        list_nodes_from_value(invalid)
    );
    assert_eq!(
        list_nodes_from_value(invalid),
        Err(ListDecodeError::UnexpectedTag(3))
    );
    unsafe { dec_ref(invalid) };
    assert_eq!(
        before_list_nodes_from_value(std::ptr::null_mut()),
        list_nodes_from_value(std::ptr::null_mut())
    );
}
#[test]
fn native_string_lists_preserve_order_invalid_item_errors_and_borrowed_owners() {
    let values = [
        box_string_from_str("あ").ptr(),
        box_string_from_str("").ptr(),
        box_string_from_str("duplicate").ptr(),
        box_string_from_str("duplicate").ptr(),
    ];
    let mut list = unsafe { List_u002Eempty() };
    for value in values {
        list = unsafe { list_push_back_owned_local(list, value) };
    }
    assert_eq!(
        before_string_list_from_value(list),
        string_list_from_value(list)
    );
    assert_eq!(
        string_list_from_value(list).unwrap(),
        ["あ", "", "duplicate", "duplicate"]
    );
    let mut items = values;
    let array = unsafe { native_array(items.len() as i64, items.as_mut_ptr()) };
    assert_eq!(
        before_string_list_from_value(array),
        string_list_from_value(array)
    );
    assert_eq!(string_list_from_value(list), string_list_from_value(array));
    let invalid = unsafe { reml_box_bool(1) };
    let bad = unsafe { list_push_back_owned_local(list, invalid) };
    assert_eq!(
        before_string_list_from_value(bad),
        string_list_from_value(bad)
    );
    assert_eq!(
        string_list_from_value(bad),
        Err(ListDecodeError::InvalidElement)
    );
    unsafe {
        dec_ref(bad);
        dec_ref(array);
        dec_ref(invalid);
        for value in values {
            dec_ref(value)
        }
    };
}
