//! List、Set、Map、Table の収集と失敗時の所有権移動。
use super::collections_error_abi::{
    runtime_audit_envelope_record, runtime_collect_list_error, runtime_empty_audit_envelope_record,
};
use super::collections_iter_owner::runtime_iter_values_from_input;
#[cfg(test)]
use super::collections_key_abi::runtime_collect_key_display;
use super::collections_key_abi::{
    display_collection_key, reml_collection_key_layout_attach, reml_collection_key_layout_owner,
    KeyLayoutOwner,
};
use super::collections_table_abi::raw_insert_borrowed;
use super::{
    dec_ref, ok_result, reml_adt_new, reml_get_type_tag, reml_private_table_new, reml_record_from,
    reml_result_err_payload, reml_set_insert_collected, reml_std_collections_map_contains_key,
    reml_tuple_get, runtime_box_string, runtime_build_ptr_list_payload, Map_u002Eempty_map,
    Map_u002Einsert, Set_u002Eempty_set, REML_TAG_TUPLE,
};
use reml_contracts::stdlib::PairCollectorKind;
use std::ffi::c_void;

#[no_mangle]
pub extern "C" fn Iter_u002Ecollect_list(iter_ptr: *mut c_void) -> *mut c_void {
    let Some(values) = (unsafe { runtime_iter_values_from_input(iter_ptr) }) else {
        return unsafe { runtime_collect_list_error("collections.iter.invalid_input") };
    };
    unsafe { runtime_collect_outcome_result(runtime_build_ptr_list_payload(&values)) }
}

/// Borrows the input and releases collected elements if an upstream panic occurs.
#[no_mangle]
pub extern "C" fn reml_iter_collect_list_propagating(iter_ptr: *mut c_void) -> *mut c_void {
    runtime_collect_list_propagating(
        iter_ptr,
        "std.collections.iter.collect_list",
        "collections.iter.invalid_input",
    )
}

pub(super) fn runtime_collect_list_propagating(
    iter_ptr: *mut c_void,
    _source: &str,
    _invalid_input: &str,
) -> *mut c_void {
    #[cfg(not(feature = "iter_ffi_exports"))]
    return Iter_u002Ecollect_list(iter_ptr);

    #[cfg(feature = "iter_ffi_exports")]
    {
        use std::ops::ControlFlow;

        let mut values = Vec::new();
        let traversed = unsafe {
            crate::prelude::iter::ffi::visit_iter_with_errors(iter_ptr, true, _source, |value| {
                values.push(value);
                super::inc_ref(value);
                ControlFlow::Continue(())
            })
        };
        let result = unsafe {
            match traversed {
                Ok(Some(ControlFlow::Continue(()))) => {
                    runtime_collect_outcome_result(runtime_build_ptr_list_payload(&values))
                }
                Ok(Some(ControlFlow::Break(result))) => result,
                Ok(None) => runtime_collect_list_error(_invalid_input),
                Err(failure) => super::collections_error_abi::runtime_iter_source_error(
                    *failure,
                    "List collection input iterator failed",
                ),
            }
        };
        for value in values {
            unsafe { dec_ref(value) };
        }
        result
    }
}

/// Builds the shared `CollectOutcome` for compatibility collectors.
unsafe fn runtime_collect_outcome_result(value: *mut c_void) -> *mut c_void {
    let audit = unsafe { runtime_empty_audit_envelope_record() };
    unsafe { runtime_collect_outcome_with_audit(value, audit) }
}

/// Transfers the local value and audit owners to the result.
pub(super) unsafe fn runtime_collect_outcome_with_audit(
    value: *mut c_void,
    audit: *mut c_void,
) -> *mut c_void {
    let mut fields = [value, audit];
    let outcome = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(value);
        dec_ref(audit);
    }
    ok_result(outcome)
}

#[export_name = "reml_std_collections_iter_collect_set"]
pub extern "C" fn reml_std_collections_iter_collect_set_export(
    iter_ptr: *mut c_void,
) -> *mut c_void {
    unsafe { runtime_collect_set(iter_ptr, std::ptr::null_mut()) }
}

unsafe fn runtime_collect_set(iter_ptr: *mut c_void, layout: *mut c_void) -> *mut c_void {
    let Some(values) = (unsafe { runtime_iter_values_from_input(iter_ptr) }) else {
        return unsafe { runtime_collect_list_error("collections.iter.collect_set.invalid_input") };
    };
    let mut set = Set_u002Eempty_set();
    unsafe { reml_collection_key_layout_attach(set, layout) };
    for value in values {
        if let Err(error) = insert_collected_set_value(&mut set, value) {
            unsafe { dec_ref(set) };
            return error;
        }
    }
    unsafe { runtime_collect_outcome_result(set) }
}

/// Updates the set held by the collector to the next persistent value.
fn insert_collected_set_value(
    set: &mut *mut c_void,
    value: *mut c_void,
) -> Result<(), *mut c_void> {
    let next = unsafe { reml_set_insert_collected(*set, value) };
    if next.is_null() {
        return Err(unsafe {
            runtime_collect_list_error("collections.iter.collect_set.push_failed")
        });
    }
    unsafe { dec_ref(std::mem::replace(set, next)) };
    Ok(())
}

/// Releases the partial set and returns to the caller after an upstream panic.
#[no_mangle]
pub extern "C" fn reml_iter_collect_set_propagating(iter_ptr: *mut c_void) -> *mut c_void {
    unsafe { runtime_collect_set_propagating(iter_ptr, std::ptr::null_mut()) }
}

unsafe fn runtime_collect_set_propagating(
    iter_ptr: *mut c_void,
    layout: *mut c_void,
) -> *mut c_void {
    #[cfg(not(feature = "iter_ffi_exports"))]
    return unsafe { runtime_collect_set(iter_ptr, layout) };

    #[cfg(feature = "iter_ffi_exports")]
    {
        use std::ops::ControlFlow;

        let mut set = Set_u002Eempty_set();
        unsafe { reml_collection_key_layout_attach(set, layout) };
        let traversed = unsafe {
            crate::prelude::iter::ffi::visit_iter(
                iter_ptr,
                true,
                Some(|value| match insert_collected_set_value(&mut set, value) {
                    Ok(()) => ControlFlow::Continue(()),
                    Err(error) => ControlFlow::Break(error),
                }),
            )
        };
        let result = match traversed {
            Some(ControlFlow::Continue(())) => {
                return unsafe { runtime_collect_outcome_result(set) }
            }
            Some(ControlFlow::Break(result)) => result,
            None => unsafe {
                runtime_collect_list_error("collections.iter.collect_set.invalid_input")
            },
        };
        unsafe { dec_ref(set) };
        result
    }
}

#[no_mangle]
pub unsafe extern "C" fn reml_iter_collect_set_typed(
    iter: *mut c_void,
    data: *const u8,
    length: i64,
) -> *mut c_void {
    let Some(layout) = (unsafe { KeyLayoutOwner::new(data, length) }) else {
        return unsafe { runtime_collect_list_error("collections.iter.invalid_key_layout") };
    };
    unsafe { runtime_collect_set_propagating(iter, layout.get()) }
}

pub(super) unsafe fn runtime_collect_duplicate_key_error(
    collection: *const c_void,
    key: *mut c_void,
    collector: PairCollectorKind,
    message: &str,
) -> *mut c_void {
    const DUPLICATE_KEY_TAG: i32 = 2;
    let kind = unsafe { reml_adt_new(DUPLICATE_KEY_TAG, std::ptr::null_mut()) };
    let message = unsafe { runtime_box_string(message) };
    let key = unsafe { runtime_collect_key_text(collection, key) };
    let text = super::capability_abi_decode::capability_abi_string_from_ptr(key);
    let audit =
        unsafe { runtime_audit_envelope_record(collector.duplicate_metadata(text.as_deref())) };
    let mut fields = [
        kind,
        message,
        std::ptr::null_mut(),
        audit,
        key,
        std::ptr::null_mut(),
    ];
    let error = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(kind);
        dec_ref(message);
        dec_ref(audit);
        dec_ref(key);
        reml_result_err_payload(error)
    }
}

unsafe fn runtime_collect_pairs(
    iter_ptr: *mut c_void,
    kind: PairCollectorKind,
    layout: *mut c_void,
) -> *mut c_void {
    let Some(values) = (unsafe { runtime_iter_values_from_input(iter_ptr) }) else {
        return unsafe {
            runtime_collect_list_error("collections.iter.collect_pairs.invalid_input")
        };
    };
    let mut collector = unsafe { PairCollector::new(kind, layout) };
    for pair in values {
        if let Err(failure) = unsafe { collector.push(pair, kind) } {
            return unsafe { collector.abort(failure, kind) };
        }
    }
    unsafe { collector.finish(kind) }
}

#[export_name = "reml_std_collections_iter_collect_map"]
pub extern "C" fn reml_std_collections_iter_collect_map_export(
    iter_ptr: *mut c_void,
) -> *mut c_void {
    unsafe { runtime_collect_pairs(iter_ptr, PairCollectorKind::Map, std::ptr::null_mut()) }
}

/// Borrows one input at a time and stops on a key collision or upstream panic.
#[no_mangle]
pub extern "C" fn reml_iter_collect_map_propagating(iter_ptr: *mut c_void) -> *mut c_void {
    unsafe {
        runtime_collect_pairs_propagating(iter_ptr, PairCollectorKind::Map, std::ptr::null_mut())
    }
}

unsafe fn runtime_collect_pairs_propagating(
    iter_ptr: *mut c_void,
    kind: PairCollectorKind,
    layout: *mut c_void,
) -> *mut c_void {
    #[cfg(not(feature = "iter_ffi_exports"))]
    return unsafe { runtime_collect_pairs(iter_ptr, kind, layout) };

    #[cfg(feature = "iter_ffi_exports")]
    {
        use std::ops::ControlFlow;

        let mut collector = unsafe { PairCollector::new(kind, layout) };
        let traversed = unsafe {
            crate::prelude::iter::ffi::visit_iter(
                iter_ptr,
                true,
                Some(|pair| match collector.push(pair, kind) {
                    Ok(()) => ControlFlow::Continue(()),
                    // Retain the key in the public error before releasing the candidate pair.
                    Err(failure) => ControlFlow::Break(failure.into_error(kind, collector.target)),
                }),
            )
        };
        let result = match traversed {
            Some(ControlFlow::Continue(())) => return unsafe { collector.finish(kind) },
            Some(ControlFlow::Break(result)) => result,
            None => unsafe {
                runtime_collect_list_error("collections.iter.collect_pairs.invalid_input")
            },
        };
        unsafe { collector.discard() };
        result
    }
}

unsafe fn runtime_collect_pairs_typed(
    iter: *mut c_void,
    kind: PairCollectorKind,
    data: *const u8,
    length: i64,
) -> *mut c_void {
    let Some(layout) = (unsafe { KeyLayoutOwner::new(data, length) }) else {
        return unsafe { runtime_collect_list_error("collections.iter.invalid_key_layout") };
    };
    unsafe { runtime_collect_pairs_propagating(iter, kind, layout.get()) }
}

#[no_mangle]
pub unsafe extern "C" fn reml_iter_collect_map_typed(
    iter: *mut c_void,
    data: *const u8,
    length: i64,
) -> *mut c_void {
    unsafe { runtime_collect_pairs_typed(iter, PairCollectorKind::Map, data, length) }
}

#[no_mangle]
pub unsafe extern "C" fn reml_iter_collect_table_typed_v2(
    iter: *mut c_void,
    data: *const u8,
    length: i64,
) -> *mut c_void {
    unsafe { runtime_collect_pairs_typed(iter, PairCollectorKind::Table, data, length) }
}

unsafe fn runtime_collect_key_text(collection: *const c_void, key: *mut c_void) -> *mut c_void {
    use super::{inc_ref, REML_TAG_STRING};

    if unsafe { reml_get_type_tag(key) } == REML_TAG_STRING
        && unsafe { reml_collection_key_layout_owner(collection) }.is_null()
    {
        unsafe { inc_ref(key) };
        return key;
    }
    unsafe { display_collection_key(collection, key) }
        .map(|text| unsafe { runtime_box_string(&text) })
        .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_std_collections_iter_collect_table_v2"]
pub extern "C" fn reml_std_collections_iter_collect_table_export(
    iter_ptr: *mut c_void,
) -> *mut c_void {
    unsafe { runtime_collect_pairs(iter_ptr, PairCollectorKind::Table, std::ptr::null_mut()) }
}

/// Preserves visit order and stops collection immediately on a key collision or upstream panic.
#[no_mangle]
pub extern "C" fn reml_iter_collect_table_propagating_v2(iter_ptr: *mut c_void) -> *mut c_void {
    unsafe {
        runtime_collect_pairs_propagating(iter_ptr, PairCollectorKind::Table, std::ptr::null_mut())
    }
}

enum PairCollectFailure {
    ExpectedTuple,
    DuplicateKey(*mut c_void),
    PushFailed,
}

impl PairCollectFailure {
    unsafe fn into_error(self, kind: PairCollectorKind, collection: *const c_void) -> *mut c_void {
        match self {
            Self::ExpectedTuple => unsafe {
                runtime_collect_list_error("collections.iter.collect_pairs.expected_tuple")
            },
            Self::DuplicateKey(key) => unsafe {
                runtime_collect_duplicate_key_error(
                    collection,
                    key,
                    kind,
                    "collector rejected duplicate key",
                )
            },
            Self::PushFailed => unsafe {
                runtime_collect_list_error("collections.iter.collect_pairs.push_failed")
            },
        }
    }
}

// Keep the explicit native release order for success and rejection paths.
struct PairCollector {
    seen: *mut c_void,
    target: *mut c_void,
}

impl PairCollector {
    unsafe fn new(kind: PairCollectorKind, layout: *mut c_void) -> Self {
        let (seen, target) = match kind {
            PairCollectorKind::Table => unsafe { (Map_u002Eempty_map(), reml_private_table_new()) },
            PairCollectorKind::Map => unsafe { (std::ptr::null_mut(), Map_u002Eempty_map()) },
        };
        unsafe {
            reml_collection_key_layout_attach(seen, layout);
            reml_collection_key_layout_attach(target, layout);
        }
        Self { seen, target }
    }

    unsafe fn push(
        &mut self,
        pair: *mut c_void,
        kind: PairCollectorKind,
    ) -> Result<(), PairCollectFailure> {
        if pair.is_null() || unsafe { reml_get_type_tag(pair) } != REML_TAG_TUPLE {
            return Err(PairCollectFailure::ExpectedTuple);
        }
        let key = unsafe { reml_tuple_get(pair, 0) };
        let value = unsafe { reml_tuple_get(pair, 1) };
        let keys = if self.seen.is_null() {
            self.target
        } else {
            self.seen
        };
        if unsafe { reml_std_collections_map_contains_key(keys, key) } {
            return Err(PairCollectFailure::DuplicateKey(key));
        }
        let next_target = match kind {
            PairCollectorKind::Table => unsafe {
                let next_seen = Map_u002Einsert(self.seen, key as usize, value as usize);
                dec_ref(std::mem::replace(&mut self.seen, next_seen));
                if self.seen.is_null() || !raw_insert_borrowed(self.target, key, value) {
                    return Err(PairCollectFailure::PushFailed);
                }
                return Ok(());
            },
            PairCollectorKind::Map => unsafe {
                Map_u002Einsert(self.target, key as usize, value as usize)
            },
        };
        unsafe { dec_ref(self.target) };
        self.target = next_target;
        if self.target.is_null() {
            Err(PairCollectFailure::PushFailed)
        } else {
            Ok(())
        }
    }

    unsafe fn abort(self, failure: PairCollectFailure, kind: PairCollectorKind) -> *mut c_void {
        unsafe {
            let error = failure.into_error(kind, self.target);
            self.discard();
            error
        }
    }

    unsafe fn discard(self) {
        unsafe {
            dec_ref(self.seen);
            dec_ref(self.target);
        }
    }

    unsafe fn finish(self, kind: PairCollectorKind) -> *mut c_void {
        unsafe {
            dec_ref(self.seen);
            let audit = runtime_audit_envelope_record(kind.success_metadata());
            let target = match kind {
                PairCollectorKind::Table => crate::buffer_abi::wrap_table_owned(self.target),
                PairCollectorKind::Map => self.target,
            };
            runtime_collect_outcome_with_audit(target, audit)
        }
    }
}

#[cfg(test)]
mod container_collector_boundary_tests {
    use super::*;
    use crate::{
        reml_adt_payload, reml_box_i64, reml_collection_key_equals, reml_collection_key_order,
        reml_field_access, reml_is_ctor_tag, reml_source_metadata_register_record,
        reml_std_collections_set_intersection_export, reml_std_collections_set_union_export,
        reml_unbox_i64, reml_unbox_string, runtime_string_from_abi, Set_u002Einsert,
        Set_u002Eto_list, REML_TAG_FOREIGN_OWNER, REML_TAG_LIST, REML_TAG_MAP, REML_TAG_SET,
        RESULT_TAG_ERR, RESULT_TAG_OK,
    };

    unsafe fn collect_i64_list(list: *mut c_void) -> Vec<i64> {
        let mut values = Vec::new();
        let mut node = list as *mut crate::parse::ffi::reml_list_node_t;
        while !node.is_null() {
            values.push(unsafe { crate::reml_unbox_i64((*node).head) });
            node = unsafe { (*node).tail };
        }
        values
    }

    #[test]
    fn p50_third_set_routes_preserve_order() {
        unsafe fn integer_set(values: &[i64]) -> *mut c_void {
            let mut set = Set_u002Eempty_set();
            for value in values {
                let boxed = unsafe { reml_box_i64(*value) };
                let next = Set_u002Einsert(set, boxed);
                unsafe {
                    dec_ref(set);
                    dec_ref(boxed);
                }
                set = next;
            }
            set
        }

        let left = unsafe { integer_set(&[1, 2]) };
        let right = unsafe { integer_set(&[2, 3]) };
        let intersection = reml_std_collections_set_intersection_export(left, right);
        let union = reml_std_collections_set_union_export(left, right);
        unsafe {
            dec_ref(left);
            dec_ref(right);
        }
        let intersection_list = Set_u002Eto_list(intersection);
        let union_list = Set_u002Eto_list(union);
        unsafe {
            dec_ref(intersection);
            dec_ref(union);
        }
        assert_eq!(unsafe { collect_i64_list(intersection_list) }, vec![2]);
        assert_eq!(unsafe { collect_i64_list(union_list) }, vec![1, 2, 3]);
        unsafe {
            dec_ref(intersection_list);
            dec_ref(union_list);
        }
    }

    #[test]
    fn record_keys_align_the_registered_names_across_native_layouts() {
        let make = |schema: Option<&str>, reversed: bool| unsafe {
            let mut fields = std::array::from_fn::<_, 9, _>(|index| reml_box_i64(index as i64));
            if reversed {
                fields.reverse();
            }
            let record = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
            for field in fields {
                dec_ref(field);
            }
            if let Some(schema) = schema {
                reml_source_metadata_register_record(record, schema.as_ptr(), schema.len() as i64);
            }
            record
        };
        let sorted = make(Some("a\x1fb\x1fc\x1fd\x1fe\x1ff\x1fg\x1fh\x1fi"), false);
        let reversed = make(Some("i\x1fh\x1fg\x1ff\x1fe\x1fd\x1fc\x1fb\x1fa"), true);
        let changed_label = make(Some("a\x1fb\x1fc\x1fd\x1fe\x1ff\x1fg\x1fh\x1fj"), false);
        let invalid = make(Some("a\x1fb\x1fc\x1fd\x1fe\x1ff\x1fg\x1fh\x1fh"), false);
        let absent = make(None, false);
        unsafe {
            assert!(reml_collection_key_equals(
                sorted as usize,
                reversed as usize
            ));
            assert_eq!(
                reml_collection_key_order(sorted as usize, reversed as usize),
                0
            );
            assert!(!reml_collection_key_equals(
                sorted as usize,
                changed_label as usize
            ));
            assert!(reml_collection_key_order(sorted as usize, changed_label as usize) < 0);
            assert_eq!(
                runtime_collect_key_display(reversed).as_deref(),
                Some("{a: 0, b: 1, c: 2, d: 3, e: 4, f: 5, g: 6, h: 7, i: 8}")
            );
            for opaque in [invalid, absent] {
                assert!(!reml_collection_key_equals(
                    sorted as usize,
                    opaque as usize
                ));
                assert_eq!(runtime_collect_key_display(opaque), None);
            }
            for record in [sorted, reversed, changed_label, invalid, absent] {
                dec_ref(record);
            }
        }
    }

    #[test]
    fn duplicate_audit_retains_json_and_key_after_input_release() {
        use crate::collections_map_abi::reml_std_collections_map_get_export;

        unsafe {
            for (collector, expected) in [
                (PairCollectorKind::Map, "MapCollector"),
                (PairCollectorKind::Table, "TableCollector"),
            ] {
                let key = runtime_box_string("鍵");
                let failure = runtime_collect_duplicate_key_error(
                    std::ptr::null(),
                    key,
                    collector,
                    "duplicate",
                );
                dec_ref(key);
                assert!(reml_is_ctor_tag(failure, RESULT_TAG_ERR));
                let error = reml_adt_payload(failure);
                let public_key = reml_field_access(error, c"4".as_ptr());
                assert_eq!(runtime_string_from_abi(reml_unbox_string(public_key)), "鍵");
                let audit = reml_field_access(error, c"3".as_ptr());
                let metadata = reml_field_access(audit, c"3".as_ptr());
                for (field, expected) in [
                    ("collections.collector", expected),
                    ("collections.error_kind", "duplicate_key"),
                    ("collections.conflict_key", "鍵"),
                ] {
                    let field = runtime_box_string(field);
                    let entry = reml_std_collections_map_get_export(metadata, field);
                    dec_ref(field);
                    assert_eq!(
                        crate::runtime_json_from_value(entry)
                            .unwrap()
                            .as_serde()
                            .as_str(),
                        Some(expected),
                    );
                    dec_ref(entry);
                }
                dec_ref(failure);
            }
        }
    }

    #[test]
    fn container_collectors_preserve_nil_empty_and_invalid_input_layouts() {
        type Constructor = extern "C" fn(*mut c_void) -> *mut c_void;
        let constructors: [(Constructor, u32, &str); 4] = [
            (
                Iter_u002Ecollect_list,
                REML_TAG_LIST,
                "collections.iter.invalid_input",
            ),
            (
                reml_std_collections_iter_collect_set_export,
                REML_TAG_SET,
                "collections.iter.collect_set.invalid_input",
            ),
            (
                reml_std_collections_iter_collect_map_export,
                REML_TAG_MAP,
                "collections.iter.collect_pairs.invalid_input",
            ),
            (
                reml_std_collections_iter_collect_table_export,
                REML_TAG_FOREIGN_OWNER,
                "collections.iter.collect_pairs.invalid_input",
            ),
        ];
        let invalid = unsafe { reml_box_i64(9) };
        for (constructor, tag, message) in constructors {
            let result = constructor(std::ptr::null_mut());
            assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
            let outcome = unsafe { reml_adt_payload(result) };
            let value = unsafe { reml_field_access(outcome, c"0".as_ptr()) };
            // A native empty list is null. The other containers use typed owners.
            if tag == REML_TAG_LIST {
                assert!(value.is_null());
            } else {
                assert_eq!(unsafe { reml_get_type_tag(value) }, tag);
            }
            let audit = unsafe { reml_field_access(outcome, c"1".as_ptr()) };
            assert!(!audit.is_null());
            unsafe { dec_ref(result) };
            let failure = constructor(invalid);
            assert!(unsafe { reml_is_ctor_tag(failure, RESULT_TAG_ERR) });
            let error = unsafe { reml_adt_payload(failure) };
            let message_field = unsafe { reml_field_access(error, c"1".as_ptr()) };
            assert_eq!(
                unsafe { runtime_string_from_abi(reml_unbox_string(message_field)) },
                message
            );
            unsafe { dec_ref(failure) };
        }
        unsafe { dec_ref(invalid) };
    }
}
