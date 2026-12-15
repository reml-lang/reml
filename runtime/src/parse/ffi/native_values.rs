//! Borrows and decodes native scalars and records, preserving tag-zero compatibility and rejection order.
use super::{
    reml_field_access, reml_get_type_tag, reml_record_t, reml_unbox_bool, reml_unbox_i64,
    REML_TAG_BOOL, REML_TAG_RECORD,
};
use std::ffi::{c_void, CString};
/// Extracts a `bool` from an FFI value.
pub(super) fn bool_from_value(value: *mut c_void) -> Option<bool> {
    if value.is_null() {
        return None;
    }
    if unsafe { reml_get_type_tag(value) } != REML_TAG_BOOL {
        return None;
    }
    Some(unsafe { reml_unbox_bool(value) })
}

/// Extracts an `i64` from an FFI value.
pub(super) fn i64_from_value(value: *mut c_void) -> Option<i64> {
    if value.is_null() {
        return None;
    }
    Some(unsafe { reml_unbox_i64(value) })
}

/// Extracts a nonnegative value representable as `usize`.
pub(super) fn usize_from_value(value: *mut c_void) -> Option<usize> {
    let raw = i64_from_value(value)?;
    if raw < 0 {
        return None;
    }
    Some(raw as usize)
}

/// Returns the field pointer at the given index in the record.
pub(super) fn field_ptr(record: *mut c_void, index: usize) -> *mut c_void {
    let idx = index.to_string();
    let cstr = CString::new(idx).unwrap_or_else(|_| CString::new("0").unwrap());
    unsafe { reml_field_access(record, cstr.as_ptr()) }
}

fn record_payload_count(record: *const reml_record_t) -> i64 {
    if record.is_null() {
        return 0;
    }
    let field_count = unsafe { (*record).field_count };
    if field_count <= 0 {
        return 0;
    }
    let values = unsafe { (*record).values };
    if values.is_null() {
        return 0;
    }
    field_count
}
/// Gets the field count of the record.
pub(super) fn record_field_count(record: *mut c_void) -> i64 {
    if record.is_null() {
        return 0;
    }
    let tag = unsafe { reml_get_type_tag(record) };
    if tag != 0 && tag != REML_TAG_RECORD {
        return 0;
    }
    let record = record as *const reml_record_t;
    record_payload_count(record)
}

#[cfg(test)]
#[path = "native_values_tests.rs"]
mod tests;
