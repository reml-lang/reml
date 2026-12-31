//! Shared native construction of bounds errors and collector errors.
use super::{
    dec_ref, reml_adt_new, reml_box_i64, reml_record_from, reml_result_err_payload,
    runtime_box_string,
};
use std::ffi::c_void;

pub(super) unsafe fn runtime_bounds_error_with_kind(
    index: i64,
    length: usize,
    tag: i32,
    operation: &str,
) -> *mut c_void {
    let kind = unsafe { reml_adt_new(tag, std::ptr::null_mut()) };
    let boxed_index = unsafe { reml_box_i64(index) };
    let boxed_length = unsafe { reml_box_i64(i64::try_from(length).unwrap_or(i64::MAX)) };
    let message = unsafe { runtime_box_string(&bounds_error_message(index, length, operation)) };
    let mut fields = [kind, boxed_index, boxed_length, message];
    let error = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(kind);
        dec_ref(boxed_index);
        dec_ref(boxed_length);
        dec_ref(message);
        reml_result_err_payload(error)
    }
}

pub(super) unsafe fn runtime_bounds_error(
    index: i64,
    length: usize,
    operation: &str,
) -> *mut c_void {
    const NEGATIVE_INDEX_TAG: i32 = 0;
    const INDEX_OUT_OF_BOUNDS_TAG: i32 = 1;
    let tag = if index < 0 {
        NEGATIVE_INDEX_TAG
    } else {
        INDEX_OUT_OF_BOUNDS_TAG
    };
    unsafe { runtime_bounds_error_with_kind(index, length, tag, operation) }
}

/// Returns a canonical `CollectError` record in place of the legacy string payload.
pub(super) unsafe fn runtime_collect_list_error(message: &str) -> *mut c_void {
    const ITERATOR_FAILURE_TAG: i32 = 4;
    unsafe { runtime_collect_error(ITERATOR_FAILURE_TAG, message) }
}

/// Builds a canonical `CollectError` result from the public kind tag and message.
pub(super) unsafe fn runtime_collect_error(kind_tag: i32, message: &str) -> *mut c_void {
    unsafe { runtime_collect_error_with_detail(kind_tag, message, None, None) }
}

#[cfg(feature = "iter_ffi_exports")]
pub(super) fn runtime_iter_source_error(
    failure: crate::prelude::iter::ffi::IterVisitError,
    message: &str,
) -> *mut c_void {
    unsafe {
        runtime_collect_error_with_detail(
            4,
            message,
            Some(&format!("{:?}", failure.error)),
            failure.stage.capability.as_deref(),
        )
    }
}

unsafe fn runtime_collect_error_with_detail(
    kind_tag: i32,
    message: &str,
    detail: Option<&str>,
    capability: Option<&str>,
) -> *mut c_void {
    let boxed = |text: Option<&str>| {
        text.map_or(std::ptr::null_mut(), |text| unsafe {
            runtime_box_string(text)
        })
    };
    let kind = unsafe { reml_adt_new(kind_tag, std::ptr::null_mut()) };
    unsafe {
        reml_result_err_payload(super::runtime_owned_record(vec![
            kind,
            runtime_box_string(message),
            boxed(detail),
            std::ptr::null_mut(),
            boxed(capability),
        ]))
    }
}

fn bounds_error_message(index: i64, length: usize, operation: &str) -> String {
    format!("{operation} index {index} is outside the valid length {length}")
}

#[cfg(test)]
mod error_payload_boundary_tests {
    use super::*;

    #[test]
    fn bounds_and_collect_errors_preserve_distinct_layouts_and_clamping() {
        unsafe {
            for (index, length, tag) in [(-1, 3, 0), (3, 2, 1), (i64::MAX, usize::MAX, 1)] {
                let error = runtime_bounds_error(index, length, "List.insert");
                let fields =
                    crate::p50_errors_record_fields(crate::reml_adt_payload(error), 4).unwrap();
                assert!(crate::reml_is_ctor_tag(fields[0], tag));
                assert_eq!(crate::reml_unbox_i64(fields[1]), index);
                assert_eq!(
                    crate::reml_unbox_i64(fields[2]),
                    i64::try_from(length).unwrap_or(i64::MAX)
                );
                assert_eq!(
                    crate::capability_abi_decode::capability_abi_string_from_ptr(fields[3])
                        .unwrap(),
                    format!("List.insert index {index} is outside the valid length {length}")
                );
                dec_ref(error);
            }
            let list_error = runtime_collect_list_error("bad iterator");
            let fields =
                crate::p50_errors_record_fields(crate::reml_adt_payload(list_error), 5).unwrap();
            assert!(crate::reml_is_ctor_tag(fields[0], 4));
            assert_eq!(
                crate::capability_abi_decode::capability_abi_string_from_ptr(fields[1]).as_deref(),
                Some("bad iterator")
            );
            assert!(fields[2..].iter().all(|field| field.is_null()));
            dec_ref(list_error);
        }
    }
}
