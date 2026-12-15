//! Native error field order and boxing for system and platform processes.
use super::{dec_ref, reml_adt_new, reml_record_from, runtime_box_string};
use std::ffi::c_void;
fn process_error_kind_tag(kind: crate::system::process::ProcessErrorKind) -> i32 {
    match kind {
        crate::system::process::ProcessErrorKind::SpawnFailed => 0,
        crate::system::process::ProcessErrorKind::PermissionDenied => 1,
        crate::system::process::ProcessErrorKind::TimedOut => 2,
        crate::system::process::ProcessErrorKind::TerminatedBySignal => 3,
        crate::system::process::ProcessErrorKind::Unsupported => 4,
    }
}

pub(super) unsafe fn runtime_box_process_error(
    error: &crate::system::process::ProcessError,
) -> *mut c_void {
    let [kind, message, context] = unsafe { process_error_fields(error) };
    // 既存のABIはソース側のフィールド順を使用する。
    unsafe { process_error_record([context, kind, message]) }
}

pub(super) unsafe fn runtime_box_declared_process_error(
    error: &crate::system::process::ProcessError,
) -> *mut c_void {
    // 共有カタログから生成するABIでは宣言順を使用する。
    unsafe { process_error_record(process_error_fields(error)) }
}

unsafe fn process_error_fields(error: &crate::system::process::ProcessError) -> [*mut c_void; 3] {
    let context = error
        .context
        .as_deref()
        .map(|value| unsafe { runtime_box_string(value) })
        .unwrap_or(std::ptr::null_mut());
    let kind = unsafe { reml_adt_new(process_error_kind_tag(error.kind), std::ptr::null_mut()) };
    let message = unsafe { runtime_box_string(&error.message) };
    [kind, message, context]
}

unsafe fn process_error_record(mut fields: [*mut c_void; 3]) -> *mut c_void {
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    for field in fields {
        unsafe { dec_ref(field) };
    }
    record
}
