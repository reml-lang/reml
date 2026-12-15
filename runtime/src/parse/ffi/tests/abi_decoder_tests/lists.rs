//! Existing list ABI outputs, rejection rules, and ownership.
use super::*;

pub(super) fn linked_list_decoder_preserves_order() {
    let mut first_value = 1_u8;
    let mut second_value = 2_u8;
    let mut second = reml_list_node_t {
        head: (&mut second_value as *mut u8).cast(),
        tail: std::ptr::null_mut(),
    };
    let mut first = reml_list_node_t {
        head: (&mut first_value as *mut u8).cast(),
        tail: &mut second,
    };

    // SAFETY: both stack nodes remain alive and readable for the traversal.
    let decoded = unsafe { decode_linked_list_nodes(&mut first, 2) }.unwrap();
    assert_eq!(
        decoded,
        vec![
            (&mut first_value as *mut u8).cast(),
            (&mut second_value as *mut u8).cast()
        ]
    );
}

pub(super) fn linked_list_decoder_rejects_self_cycle() {
    let mut node = reml_list_node_t {
        head: std::ptr::null_mut(),
        tail: std::ptr::null_mut(),
    };
    node.tail = &mut node;

    // SAFETY: `node` remains alive and readable; the decoder stops on revisit.
    let result = unsafe { decode_linked_list_nodes(&mut node, 2) };
    assert_eq!(result, Err(ListDecodeError::Cycle));
}

pub(super) fn linked_list_decoder_rejects_multi_node_cycle() {
    let mut first = reml_list_node_t {
        head: std::ptr::null_mut(),
        tail: std::ptr::null_mut(),
    };
    let mut second = reml_list_node_t {
        head: std::ptr::null_mut(),
        tail: &mut first,
    };
    first.tail = &mut second;

    // SAFETY: both nodes remain alive and readable; the decoder stops on revisit.
    let result = unsafe { decode_linked_list_nodes(&mut first, 3) };
    assert_eq!(result, Err(ListDecodeError::Cycle));
}

pub(super) fn linked_list_decoder_rejects_node_limit_overrun() {
    let mut third = reml_list_node_t {
        head: std::ptr::null_mut(),
        tail: std::ptr::null_mut(),
    };
    let mut second = reml_list_node_t {
        head: std::ptr::null_mut(),
        tail: &mut third,
    };
    let mut first = reml_list_node_t {
        head: std::ptr::null_mut(),
        tail: &mut second,
    };

    // SAFETY: all three nodes remain alive and readable for the traversal.
    let result = unsafe { decode_linked_list_nodes(&mut first, 2) };
    assert_eq!(result, Err(ListDecodeError::NodeLimitExceeded));
}
