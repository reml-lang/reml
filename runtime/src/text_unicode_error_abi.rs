//! Native result payload holding Unicode error kind, message, offset, and phase.
use crate::{
    dec_ref, reml_adt_new, reml_box_i64, reml_record_from, reml_result_err_payload,
    runtime_box_string,
};
use std::ffi::c_void;

pub(crate) unsafe fn p50_text_unicode_error_result(
    kind_tag: i32,
    message: &str,
    offset: Option<usize>,
    phase: &str,
) -> *mut c_void {
    let kind = unsafe { reml_adt_new(kind_tag, std::ptr::null_mut()) };
    let message = unsafe { runtime_box_string(message) };
    let offset = offset
        .map(|value| unsafe { reml_box_i64(value.min(i64::MAX as usize) as i64) })
        .unwrap_or(std::ptr::null_mut());
    let phase = unsafe { runtime_box_string(phase) };
    let mut fields = [kind, message, offset, phase];
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    for field in fields {
        if !field.is_null() {
            unsafe { dec_ref(field) };
        }
    }
    unsafe { reml_result_err_payload(record) }
}

pub(crate) unsafe fn runtime_text_unicode_error(error: &crate::text::UnicodeError) -> *mut c_void {
    unsafe {
        p50_text_unicode_error_result(
            i32::from(error.kind().tag()),
            error.message(),
            error.offset(),
            error.phase(),
        )
    }
}

// Preserve the error and public record order and legacy projection, then release values in the original scope order.
pub(crate) unsafe fn runtime_public_unicode_error(error: crate::text::UnicodeError) -> *mut c_void {
    let record = error.to_public_record();
    unsafe {
        p50_text_unicode_error_result(
            i32::from(record.kind.tag()),
            &record.message,
            record.offset,
            &record.phase,
        )
    }
}
