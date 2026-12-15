//! Shared native construction of bounds errors, collector errors, and audit envelopes.
use super::{
    dec_ref, reml_adt_new, reml_box_i64, reml_record_from, reml_result_err_payload,
    runtime_box_string, Map_u002Eempty_map,
};
use std::ffi::c_void;

pub(super) fn runtime_read_iterator_collector_audit(
    record: *mut c_void,
) -> Option<reml_contracts::stdlib::IteratorCollectorAudit> {
    use super::capability_abi_decode::capability_abi_string_from_ptr;
    use super::{
        audit_context_abi::audit_context_metadata, p50_errors_record_fields,
        reml_record_pattern_field, runtime_json_from_value,
    };

    unsafe {
        p50_errors_record_fields(record, 4)?;
        let field = |name: &std::ffi::CStr, slot: &std::ffi::CStr| {
            reml_record_pattern_field(record, name.as_ptr(), slot.as_ptr())
        };
        let change = field(c"change_set", c"1");
        Some(reml_contracts::stdlib::IteratorCollectorAudit {
            audit_id: capability_abi_string_from_ptr(field(c"audit_id", c"0")),
            change_set: if change.is_null() {
                None
            } else {
                Some(runtime_json_from_value(change)?.as_serde().clone())
            },
            capability: capability_abi_string_from_ptr(field(c"capability", c"2")),
            metadata: audit_context_metadata(field(c"metadata", c"3"))?,
        })
    }
}

pub(super) unsafe fn runtime_box_iterator_collector_audit(
    audit: reml_contracts::stdlib::IteratorCollectorAudit,
) -> *mut c_void {
    use super::collections_map_abi::runtime_map_insert_owned_local;
    use super::{runtime_json_value, runtime_owned_record};
    use crate::data::json::Json;

    unsafe {
        let mut metadata = Map_u002Eempty_map();
        for (key, value) in audit.metadata {
            metadata = runtime_map_insert_owned_local(
                metadata,
                runtime_box_string(&key),
                runtime_json_value(Json::from_serde(value)),
            );
        }
        let boxed = |text: Option<String>| {
            text.map_or(std::ptr::null_mut(), |text| runtime_box_string(&text))
        };
        runtime_owned_record(vec![
            boxed(audit.audit_id),
            audit.change_set.map_or(std::ptr::null_mut(), |value| {
                runtime_json_value(Json::from_serde(value))
            }),
            boxed(audit.capability),
            metadata,
        ])
    }
}

#[cfg(feature = "iter_ffi_exports")]
pub(super) fn runtime_iter_source_error(
    failure: crate::prelude::iter::ffi::IterVisitError,
    message: &str,
) -> *mut c_void {
    runtime_iter_source_error_with_audit(failure, message, Default::default())
}

#[cfg(feature = "iter_ffi_exports")]
pub(super) fn runtime_iter_source_error_with_audit(
    failure: crate::prelude::iter::ffi::IterVisitError,
    message: &str,
    mut audit: reml_contracts::stdlib::IteratorCollectorAudit,
) -> *mut c_void {
    let stage = failure.stage;
    let metadata = [
        ("collections.error_kind", "iterator_failure"),
        ("iterator.kind", stage.kind.as_str()),
        ("iterator.stage.required", stage.required.stage),
        ("iterator.stage.mode", stage.required.mode),
        ("iterator.stage.actual", stage.actual),
        ("iterator.stage.source", stage.source.as_str()),
    ];
    if let Some(capability) = stage.capability {
        audit.capability.get_or_insert_with(|| capability.into());
    }
    audit.metadata.extend(
        metadata
            .into_iter()
            .map(|(key, value)| (key.into(), value.into())),
    );
    unsafe {
        let audit = runtime_box_iterator_collector_audit(audit);
        let error = runtime_collect_error_with_detail(
            4,
            message,
            Some(&format!("{:?}", failure.error)),
            audit,
        );
        dec_ref(audit);
        error
    }
}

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

/// Builds the public collector contract's minimal audit envelope in native layout.
pub(super) unsafe fn runtime_empty_audit_envelope_record() -> *mut c_void {
    unsafe { runtime_audit_envelope_record(std::iter::empty()) }
}

pub(super) unsafe fn runtime_audit_envelope_record<'a>(
    entries: impl IntoIterator<Item = (&'static str, &'a str)>,
) -> *mut c_void {
    unsafe { runtime_audit_envelope_record_with_capability(entries, None) }
}

pub(super) unsafe fn runtime_audit_envelope_record_with_capability<'a>(
    entries: impl IntoIterator<Item = (&'static str, &'a str)>,
    capability: Option<&str>,
) -> *mut c_void {
    use super::collections_map_abi::runtime_map_insert_owned_local;

    let mut metadata = unsafe { Map_u002Eempty_map() };
    for (key, value) in entries {
        let key = unsafe { runtime_box_string(key) };
        let value = super::runtime_json_value(crate::data::json::Json::string(value));
        metadata = unsafe { runtime_map_insert_owned_local(metadata, key, value) };
    }
    let capability = capability.map_or(std::ptr::null_mut(), |name| unsafe {
        runtime_box_string(name)
    });
    let mut fields = [
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        capability,
        metadata,
    ];
    let audit = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(capability);
        dec_ref(metadata);
    }
    audit
}

/// Returns a canonical `CollectError` record in place of the legacy string payload.
pub(super) unsafe fn runtime_collect_list_error(message: &str) -> *mut c_void {
    const ITERATOR_FAILURE_TAG: i32 = 4;
    unsafe { runtime_collect_error(ITERATOR_FAILURE_TAG, message) }
}

/// Builds a canonical `CollectError` result from the public kind tag and message.
pub(super) unsafe fn runtime_collect_error(kind_tag: i32, message: &str) -> *mut c_void {
    let audit = unsafe { runtime_empty_audit_envelope_record() };
    let result = unsafe { runtime_collect_error_with_audit(kind_tag, message, audit) };
    unsafe { dec_ref(audit) };
    result
}

/// Builds a canonical `CollectError` result that retains the caller's borrowed audit envelope.
pub(super) unsafe fn runtime_collect_error_with_audit(
    kind_tag: i32,
    message: &str,
    audit: *mut c_void,
) -> *mut c_void {
    unsafe { runtime_collect_error_with_detail(kind_tag, message, None, audit) }
}

pub(super) unsafe fn runtime_collect_error_with_detail(
    kind_tag: i32,
    message: &str,
    detail: Option<&str>,
    audit: *mut c_void,
) -> *mut c_void {
    let kind = unsafe { reml_adt_new(kind_tag, std::ptr::null_mut()) };
    let message = unsafe { runtime_box_string(message) };
    let detail = detail.map_or(std::ptr::null_mut(), |text| unsafe {
        runtime_box_string(text)
    });
    let mut fields = [
        kind,
        message,
        detail,
        audit,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    ];
    let error = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(kind);
        dec_ref(message);
        dec_ref(detail);
        reml_result_err_payload(error)
    }
}

fn bounds_error_message(index: i64, length: usize, operation: &str) -> String {
    format!("{operation} index {index} is outside the valid length {length}")
}

#[cfg(test)]
mod error_payload_boundary_tests {
    use super::*;

    #[test]
    fn bounds_and_collect_errors_preserve_distinct_layouts_clamping_and_borrowed_audit() {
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
            let audit = runtime_empty_audit_envelope_record();
            let original = crate::p50_errors_record_fields(audit, 4).unwrap();
            assert!(original[..3].iter().all(|ptr| ptr.is_null()));
            assert_eq!(crate::reml_get_type_tag(original[3]), crate::REML_TAG_MAP);
            let error = runtime_collect_error_with_audit(7, "guard", audit);
            let fields =
                crate::p50_errors_record_fields(crate::reml_adt_payload(error), 6).unwrap();
            assert_eq!(fields[3], audit);
            assert!(crate::reml_is_ctor_tag(fields[0], 7));
            assert!(fields[2].is_null() && fields[4].is_null() && fields[5].is_null());
            dec_ref(audit);
            assert!(crate::p50_errors_record_fields(fields[3], 4).is_some());
            dec_ref(error);
            let list_error = runtime_collect_list_error("bad iterator");
            let fields =
                crate::p50_errors_record_fields(crate::reml_adt_payload(list_error), 6).unwrap();
            assert!(crate::reml_is_ctor_tag(fields[0], 4));
            assert_eq!(
                crate::capability_abi_decode::capability_abi_string_from_ptr(fields[1]).as_deref(),
                Some("bad iterator")
            );
            assert!(crate::p50_errors_record_fields(fields[3], 4).is_some());
            dec_ref(list_error);
        }
    }
}
