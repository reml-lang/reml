//! Structural value comparison for configuration witnesses.
use super::data_value_abi::runtime_json_from_value;
use super::{
    inc_ref, reml_collection_value_compare, reml_get_type_tag, REML_TAG_ADT, REML_TAG_ARRAY,
    REML_TAG_BOOL, REML_TAG_CELL, REML_TAG_CHAR, REML_TAG_FLOAT, REML_TAG_FOREIGN_OWNER,
    REML_TAG_INT, REML_TAG_LIST, REML_TAG_MAP, REML_TAG_RECORD, REML_TAG_REF, REML_TAG_SET,
    REML_TAG_STRING, REML_TAG_TABLE, REML_TAG_TUPLE, REML_TAG_VEC,
};
use std::{collections::HashSet, ffi::c_void};

#[repr(C)]
struct RuntimeConfigSequence {
    len: i64,
    items: *mut *mut c_void,
}

#[repr(C)]
pub(super) struct RuntimeConfigRecord {
    pub(super) field_count: i64,
    pub(super) values: *mut *mut c_void,
}

#[repr(C)]
struct RuntimeConfigAdt {
    tag: i32,
    payload: *mut c_void,
}

#[repr(C)]
struct RuntimeConfigListNode {
    head: *mut c_void,
    tail: *mut RuntimeConfigListNode,
}

#[repr(C)]
struct RuntimeConfigSetLike {
    len: i64,
    capacity: i64,
    items: *mut *mut c_void,
}

#[repr(C)]
struct RuntimeConfigMapEntry {
    key: usize,
    value: usize,
    next: *mut RuntimeConfigMapEntry,
}

#[repr(C)]
struct RuntimeConfigMapLike {
    head: *mut RuntimeConfigMapEntry,
    /// Present on `Map` objects (tree root). Tables end after `head`, so this is never read for them.
    root: *mut c_void,
}

unsafe extern "C" {
    fn reml_map_entries(map: *mut c_void) -> *mut RuntimeConfigMapEntry;
    fn reml_set_items(set: *mut c_void) -> *mut *mut c_void;
}

/// Elements of a set-like value. A `Set` builds its ordered array on first use; a `Vec` keeps it.
unsafe fn set_like_items(value: *mut c_void) -> *mut *mut c_void {
    if unsafe { reml_get_type_tag(value) } == REML_TAG_SET {
        unsafe { reml_set_items(value) }
    } else {
        unsafe { (*value.cast::<RuntimeConfigSetLike>()).items }
    }
}
/// First entry of a map-like value. A `Map` builds its ordered list on first use.
unsafe fn map_like_head(value: *mut c_void) -> *mut RuntimeConfigMapEntry {
    if unsafe { reml_get_type_tag(value) } == REML_TAG_MAP {
        unsafe { reml_map_entries(value) }
    } else {
        unsafe { (*value.cast::<RuntimeConfigMapLike>()).head }
    }
}

#[repr(C)]
struct RuntimeConfigSingleValue {
    value: *mut c_void,
}

pub(super) unsafe fn runtime_config_witness_retain(value: *mut c_void) -> *mut c_void {
    unsafe { inc_ref(value) };
    value
}

pub(super) unsafe fn runtime_config_witness_equal(left: *mut c_void, right: *mut c_void) -> bool {
    unsafe { equal_value(left, right, &mut HashSet::new(), 0) }
}

/// パッチが値の共有によって元の値の変更を受けないことを確認する。
pub(super) unsafe fn runtime_config_snapshot_is_immutable(value: *mut c_void) -> bool {
    let mut pending = vec![value];
    let mut visited = HashSet::new();
    while let Some(value) = pending.pop() {
        if value.is_null() || !visited.insert(value) {
            continue;
        }
        match unsafe { reml_get_type_tag(value) } {
            REML_TAG_INT | REML_TAG_FLOAT | REML_TAG_BOOL | REML_TAG_CHAR | REML_TAG_STRING => {}
            REML_TAG_TUPLE | REML_TAG_ARRAY => {
                let sequence = unsafe { &*value.cast::<RuntimeConfigSequence>() };
                if !unsafe { queue_fields(&mut pending, sequence.len, sequence.items) } {
                    return false;
                }
            }
            REML_TAG_RECORD => {
                let record = unsafe { &*value.cast::<RuntimeConfigRecord>() };
                if !unsafe { queue_fields(&mut pending, record.field_count, record.values) } {
                    return false;
                }
            }
            REML_TAG_ADT => pending.push(unsafe { (*value.cast::<RuntimeConfigAdt>()).payload }),
            REML_TAG_LIST => {
                let list = unsafe { &*value.cast::<RuntimeConfigListNode>() };
                pending.extend([list.head, list.tail.cast()]);
            }
            REML_TAG_SET => {
                let set = unsafe { &*value.cast::<RuntimeConfigSetLike>() };
                if !unsafe { queue_fields(&mut pending, set.len, set_like_items(value)) } {
                    return false;
                }
            }
            REML_TAG_MAP => {
                let mut entry = unsafe { map_like_head(value) };
                while !entry.is_null() {
                    let node = unsafe { &*entry };
                    pending.extend([node.key as *mut c_void, node.value as *mut c_void]);
                    entry = node.next;
                }
            }
            REML_TAG_FOREIGN_OWNER if unsafe { runtime_json_from_value(value) }.is_some() => {}
            _ => return false,
        }
    }
    true
}

unsafe fn queue_fields(
    pending: &mut Vec<*mut c_void>,
    count: i64,
    fields: *mut *mut c_void,
) -> bool {
    if count < 0 || (count > 0 && fields.is_null()) {
        return false;
    }
    if count > 0 {
        pending.extend_from_slice(unsafe { std::slice::from_raw_parts(fields, count as usize) });
    }
    true
}

unsafe fn equal_value(
    left: *mut c_void,
    right: *mut c_void,
    seen: &mut HashSet<(usize, usize)>,
    depth: usize,
) -> bool {
    if left == right {
        return true;
    }
    if left.is_null() || right.is_null() || depth > 128 {
        return false;
    }
    if !seen.insert((left as usize, right as usize)) {
        return true;
    }
    let left_tag = unsafe { reml_get_type_tag(left) };
    if left_tag != unsafe { reml_get_type_tag(right) } {
        return false;
    }

    match left_tag {
        REML_TAG_INT | REML_TAG_FLOAT | REML_TAG_BOOL | REML_TAG_CHAR | REML_TAG_STRING => unsafe {
            reml_collection_value_compare(left as usize, right as usize) == 0
        },
        REML_TAG_TUPLE | REML_TAG_ARRAY => unsafe { equal_sequence(left, right, seen, depth) },
        REML_TAG_RECORD => unsafe { equal_record(left, right, seen, depth) },
        REML_TAG_ADT => unsafe { equal_adt(left, right, seen, depth) },
        REML_TAG_LIST => unsafe { equal_list(left, right, seen, depth) },
        REML_TAG_SET | REML_TAG_VEC => unsafe { equal_set_like(left, right, seen, depth) },
        REML_TAG_MAP | REML_TAG_TABLE => unsafe { equal_map_like(left, right, seen, depth) },
        REML_TAG_CELL | REML_TAG_REF => unsafe { equal_single_value(left, right, seen, depth) },
        REML_TAG_FOREIGN_OWNER => unsafe {
            runtime_json_from_value(left)
                .zip(runtime_json_from_value(right))
                .is_some_and(|(left, right)| left == right)
        },
        _ => false,
    }
}

// Preserve the original nested comparison recursion without adding stack frames at the call boundary.
#[inline(always)]
unsafe fn equal_sequence(
    left: *mut c_void,
    right: *mut c_void,
    seen: &mut HashSet<(usize, usize)>,
    depth: usize,
) -> bool {
    let left = unsafe { &*(left as *const RuntimeConfigSequence) };
    let right = unsafe { &*(right as *const RuntimeConfigSequence) };
    if left.len != right.len || left.len < 0 {
        return false;
    }
    (0..left.len as usize).all(|index| unsafe {
        equal_value(
            *left.items.add(index),
            *right.items.add(index),
            seen,
            depth + 1,
        )
    })
}

#[inline(always)]
unsafe fn equal_record(
    left: *mut c_void,
    right: *mut c_void,
    seen: &mut HashSet<(usize, usize)>,
    depth: usize,
) -> bool {
    let left = unsafe { &*(left as *const RuntimeConfigRecord) };
    let right = unsafe { &*(right as *const RuntimeConfigRecord) };
    if left.field_count != right.field_count || left.field_count < 0 {
        return false;
    }
    (0..left.field_count as usize).all(|index| unsafe {
        equal_value(
            *left.values.add(index),
            *right.values.add(index),
            seen,
            depth + 1,
        )
    })
}

#[inline(always)]
unsafe fn equal_adt(
    left: *mut c_void,
    right: *mut c_void,
    seen: &mut HashSet<(usize, usize)>,
    depth: usize,
) -> bool {
    let left = unsafe { &*(left as *const RuntimeConfigAdt) };
    let right = unsafe { &*(right as *const RuntimeConfigAdt) };
    left.tag == right.tag && unsafe { equal_value(left.payload, right.payload, seen, depth + 1) }
}

#[inline(always)]
unsafe fn equal_list(
    mut left: *mut c_void,
    mut right: *mut c_void,
    seen: &mut HashSet<(usize, usize)>,
    depth: usize,
) -> bool {
    loop {
        let left_node = unsafe { &*left.cast::<RuntimeConfigListNode>() };
        let right_node = unsafe { &*right.cast::<RuntimeConfigListNode>() };
        if !unsafe { equal_value(left_node.head, right_node.head, seen, depth + 1) } {
            return false;
        }
        left = left_node.tail.cast();
        right = right_node.tail.cast();
        if left == right {
            return true;
        }
        if left.is_null()
            || right.is_null()
            || unsafe {
                reml_get_type_tag(left) != REML_TAG_LIST
                    || reml_get_type_tag(right) != REML_TAG_LIST
            }
        {
            return false;
        }
        if !seen.insert((left as usize, right as usize)) {
            return true;
        }
    }
}

#[inline(always)]
unsafe fn equal_set_like(
    left_ptr: *mut c_void,
    right_ptr: *mut c_void,
    seen: &mut HashSet<(usize, usize)>,
    depth: usize,
) -> bool {
    let left = unsafe { &*(left_ptr as *const RuntimeConfigSetLike) };
    let right = unsafe { &*(right_ptr as *const RuntimeConfigSetLike) };
    if left.len != right.len || left.len < 0 {
        return false;
    }
    let (left_items, right_items) =
        unsafe { (set_like_items(left_ptr), set_like_items(right_ptr)) };
    if left.len > 0 && (left_items.is_null() || right_items.is_null()) {
        return false;
    }
    (0..left.len as usize).all(|index| unsafe {
        equal_value(
            *left_items.add(index),
            *right_items.add(index),
            seen,
            depth + 1,
        )
    })
}

#[inline(always)]
unsafe fn equal_map_like(
    left: *mut c_void,
    right: *mut c_void,
    seen: &mut HashSet<(usize, usize)>,
    depth: usize,
) -> bool {
    let mut left = unsafe { map_like_head(left) };
    let mut right = unsafe { map_like_head(right) };
    while !left.is_null() && !right.is_null() {
        let left_entry = unsafe { &*left };
        let right_entry = unsafe { &*right };
        if !unsafe {
            equal_value(
                left_entry.key as *mut c_void,
                right_entry.key as *mut c_void,
                seen,
                depth + 1,
            )
        } || !unsafe {
            equal_value(
                left_entry.value as *mut c_void,
                right_entry.value as *mut c_void,
                seen,
                depth + 1,
            )
        } {
            return false;
        }
        left = left_entry.next;
        right = right_entry.next;
    }
    left.is_null() && right.is_null()
}

#[inline(always)]
unsafe fn equal_single_value(
    left: *mut c_void,
    right: *mut c_void,
    seen: &mut HashSet<(usize, usize)>,
    depth: usize,
) -> bool {
    let left = unsafe { (*(left as *const RuntimeConfigSingleValue)).value };
    let right = unsafe { (*(right as *const RuntimeConfigSingleValue)).value };
    unsafe { equal_value(left, right, seen, depth + 1) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        dec_ref, mem_alloc, reml_box_bool, reml_box_char, reml_box_float, reml_box_i64,
        runtime_box_string,
    };

    unsafe extern "C" {
        fn reml_set_type_tag(value: *mut c_void, tag: u32);
    }

    // Use the existing ABI layout with a native header to test invalid lengths and cycles.
    // Return the raw allocation on exit to avoid releasing borrowed fields.
    struct LayoutValue(*mut c_void);
    impl LayoutValue {
        unsafe fn new<T>(tag: u32, value: T) -> Self {
            let ptr = unsafe { mem_alloc(std::mem::size_of::<T>()) };
            assert!(!ptr.is_null());
            unsafe {
                ptr.cast::<T>().write(value);
                reml_set_type_tag(ptr, tag);
            }
            Self(ptr)
        }
    }
    impl Drop for LayoutValue {
        fn drop(&mut self) {
            unsafe {
                reml_set_type_tag(self.0, 0);
                dec_ref(self.0);
            }
        }
    }

    #[test]
    fn witness_comparison_preserves_value_kind_and_cycle_depth_check_order() {
        unsafe {
            let scalar_pairs = [
                (reml_box_i64(1), reml_box_i64(1), reml_box_i64(2)),
                (
                    reml_box_float(1.0),
                    reml_box_float(1.0),
                    reml_box_float(2.0),
                ),
                (reml_box_bool(1), reml_box_bool(1), reml_box_bool(0)),
                (reml_box_char(65), reml_box_char(65), reml_box_char(66)),
                (
                    runtime_box_string("a"),
                    runtime_box_string("a"),
                    runtime_box_string("b"),
                ),
            ];
            for (left, equal, different) in scalar_pairs {
                assert!(runtime_config_witness_equal(left, equal));
                assert!(!runtime_config_witness_equal(left, different));
                dec_ref(left);
                dec_ref(equal);
                dec_ref(different);
            }
            let left = reml_box_i64(1);
            let right = reml_box_i64(1);
            let other = reml_box_i64(2);
            assert!(runtime_config_witness_equal(
                std::ptr::null_mut(),
                std::ptr::null_mut()
            ));
            assert!(!runtime_config_witness_equal(left, std::ptr::null_mut()));
            let boolean = reml_box_bool(1);
            assert!(!runtime_config_witness_equal(left, boolean));
            dec_ref(boolean);
            let mut left_items = [left];
            let mut right_items = [right];
            for tag in [REML_TAG_TUPLE, REML_TAG_ARRAY] {
                let a = LayoutValue::new(
                    tag,
                    RuntimeConfigSequence {
                        len: 1,
                        items: left_items.as_mut_ptr(),
                    },
                );
                let b = LayoutValue::new(
                    tag,
                    RuntimeConfigSequence {
                        len: 1,
                        items: right_items.as_mut_ptr(),
                    },
                );
                let bad = LayoutValue::new(
                    tag,
                    RuntimeConfigSequence {
                        len: -1,
                        items: std::ptr::null_mut(),
                    },
                );
                assert!(runtime_config_witness_equal(a.0, b.0));
                assert!(!runtime_config_witness_equal(a.0, bad.0));
                let bad2 = LayoutValue::new(
                    tag,
                    RuntimeConfigSequence {
                        len: -1,
                        items: std::ptr::null_mut(),
                    },
                );
                assert!(!runtime_config_witness_equal(bad.0, bad2.0));
            }
            let a = LayoutValue::new(
                REML_TAG_RECORD,
                RuntimeConfigRecord {
                    field_count: 1,
                    values: left_items.as_mut_ptr(),
                },
            );
            let b = LayoutValue::new(
                REML_TAG_RECORD,
                RuntimeConfigRecord {
                    field_count: 1,
                    values: right_items.as_mut_ptr(),
                },
            );
            assert!(runtime_config_witness_equal(a.0, b.0));
            right_items[0] = other;
            assert!(!runtime_config_witness_equal(a.0, b.0));
            right_items[0] = right;
            let a = LayoutValue::new(
                REML_TAG_ADT,
                RuntimeConfigAdt {
                    tag: 1,
                    payload: left,
                },
            );
            let b = LayoutValue::new(
                REML_TAG_ADT,
                RuntimeConfigAdt {
                    tag: 1,
                    payload: right,
                },
            );
            let c = LayoutValue::new(
                REML_TAG_ADT,
                RuntimeConfigAdt {
                    tag: 2,
                    payload: right,
                },
            );
            assert!(runtime_config_witness_equal(a.0, b.0));
            assert!(!runtime_config_witness_equal(a.0, c.0));
            let a = LayoutValue::new(
                REML_TAG_LIST,
                RuntimeConfigListNode {
                    head: left,
                    tail: std::ptr::null_mut(),
                },
            );
            let b = LayoutValue::new(
                REML_TAG_LIST,
                RuntimeConfigListNode {
                    head: right,
                    tail: std::ptr::null_mut(),
                },
            );
            assert!(runtime_config_witness_equal(a.0, b.0));
            (*a.0.cast::<RuntimeConfigListNode>()).tail = a.0.cast();
            (*b.0.cast::<RuntimeConfigListNode>()).tail = b.0.cast();
            assert!(runtime_config_witness_equal(a.0, b.0));
            for tag in [REML_TAG_SET, REML_TAG_VEC] {
                let a = LayoutValue::new(
                    tag,
                    RuntimeConfigSetLike {
                        len: 1,
                        capacity: 1,
                        items: left_items.as_mut_ptr(),
                    },
                );
                let b = LayoutValue::new(
                    tag,
                    RuntimeConfigSetLike {
                        len: 1,
                        capacity: 1,
                        items: right_items.as_mut_ptr(),
                    },
                );
                assert!(runtime_config_witness_equal(a.0, b.0));
                right_items[0] = other;
                assert!(!runtime_config_witness_equal(a.0, b.0));
                right_items[0] = right;
            }
            let mut left_entry = RuntimeConfigMapEntry {
                key: left as usize,
                value: left as usize,
                next: std::ptr::null_mut(),
            };
            let mut right_entry = RuntimeConfigMapEntry {
                key: right as usize,
                value: right as usize,
                next: std::ptr::null_mut(),
            };
            for tag in [REML_TAG_MAP, REML_TAG_TABLE] {
                let a = LayoutValue::new(
                    tag,
                    RuntimeConfigMapLike {
                        head: &mut left_entry,
                        root: std::ptr::null_mut(),
                    },
                );
                let b = LayoutValue::new(
                    tag,
                    RuntimeConfigMapLike {
                        head: &mut right_entry,
                        root: std::ptr::null_mut(),
                    },
                );
                let c = LayoutValue::new(
                    tag,
                    RuntimeConfigMapLike {
                        head: std::ptr::null_mut(),
                        root: std::ptr::null_mut(),
                    },
                );
                assert!(runtime_config_witness_equal(a.0, b.0));
                assert!(!runtime_config_witness_equal(a.0, c.0));
                right_entry.value = other as usize;
                assert!(!runtime_config_witness_equal(a.0, b.0));
                right_entry.value = right as usize;
            }
            for tag in [REML_TAG_CELL, REML_TAG_REF] {
                let a = LayoutValue::new(tag, RuntimeConfigSingleValue { value: left });
                let b = LayoutValue::new(tag, RuntimeConfigSingleValue { value: right });
                assert!(runtime_config_witness_equal(a.0, b.0));
                (*a.0.cast::<RuntimeConfigSingleValue>()).value = a.0;
                (*b.0.cast::<RuntimeConfigSingleValue>()).value = b.0;
                assert!(runtime_config_witness_equal(a.0, b.0));
            }
            let a = LayoutValue::new(0, RuntimeConfigSingleValue { value: left });
            let b = LayoutValue::new(0, RuntimeConfigSingleValue { value: right });
            assert!(!runtime_config_witness_equal(a.0, b.0));
            let mut left_chain = Vec::new();
            let mut right_chain = Vec::new();
            let mut l = left;
            let mut r = right;
            for depth in 1..=129 {
                left_chain.push(LayoutValue::new(
                    REML_TAG_CELL,
                    RuntimeConfigSingleValue { value: l },
                ));
                right_chain.push(LayoutValue::new(
                    REML_TAG_CELL,
                    RuntimeConfigSingleValue { value: r },
                ));
                l = left_chain.last().unwrap().0;
                r = right_chain.last().unwrap().0;
                if depth == 128 {
                    assert!(runtime_config_witness_equal(l, r));
                }
                if depth == 129 {
                    assert!(!runtime_config_witness_equal(l, r));
                }
            }
            dec_ref(left);
            dec_ref(right);
            dec_ref(other);
        }
    }
}
