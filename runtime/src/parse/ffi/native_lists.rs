//! Native List and Array tag and shape checks, cycles and node limits, and string element decoding.
use super::native_strings::string_from_value;
use super::{reml_array_t, reml_get_type_tag, reml_list_node_t, REML_TAG_ARRAY, REML_TAG_LIST};
use crate::abi::AbiSliceInput;
use std::{collections::HashSet, ffi::c_void};
/// Expands an array or list into a sequence of nodes.
const FFI_LIST_NODE_LIMIT: usize = 65_536;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListDecodeError {
    InvalidArray,
    UnexpectedTag(u32),
    Cycle,
    NodeLimitExceeded,
    InvalidProfile,
    InvalidElement,
}

/// Expands an untagged linked list while checking for cycles and enforcing the node limit.
///
/// # Safety
///
/// Every pointer reachable from `first` must point to a readable `reml_list_node_t`.
pub(super) unsafe fn decode_linked_list_nodes(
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

pub(super) fn list_nodes_from_value(
    list: *mut c_void,
) -> Result<Vec<*mut c_void>, ListDecodeError> {
    if list.is_null() {
        return Ok(Vec::new());
    }
    let tag = unsafe { reml_get_type_tag(list) };
    if tag == REML_TAG_ARRAY {
        return array_nodes_from_value(list.cast());
    }
    if tag != 0 && tag != REML_TAG_LIST {
        return Err(ListDecodeError::UnexpectedTag(tag));
    }
    // SAFETY: tag 0 is the provisional ABI representation for list nodes. The
    // boundary cannot prove arbitrary foreign pointers readable; it can still
    // reject cycles and unbounded chains before consuming them indefinitely.
    unsafe { decode_linked_list_nodes(list.cast(), FFI_LIST_NODE_LIMIT) }
}

/// Converts an array or list of strings to a Rust `Vec<String>`.
pub(crate) fn string_list_from_value(list: *mut c_void) -> Result<Vec<String>, ListDecodeError> {
    list_nodes_from_value(list)?
        .into_iter()
        .map(|item| string_from_value(item).ok_or(ListDecodeError::InvalidElement))
        .collect()
}
fn array_nodes_from_value(array: *mut reml_array_t) -> Result<Vec<*mut c_void>, ListDecodeError> {
    let len = unsafe { (*array).len };
    if len > FFI_LIST_NODE_LIMIT as i64 {
        return Err(ListDecodeError::NodeLimitExceeded);
    }
    let items = unsafe { (*array).items };
    let input = AbiSliceInput::new(items.cast_const(), len);
    unsafe { input.decode() }
        .map(|items| items.to_vec())
        .map_err(|_| ListDecodeError::InvalidArray)
}
#[cfg(test)]
#[path = "native_lists_tests.rs"]
mod tests;
