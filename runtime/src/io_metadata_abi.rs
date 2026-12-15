//! I/O copy provider integration, metadata diagnostics, and owned field projection.
use super::{
    config_string_from_value, dec_ref, inc_ref, reml_box_i64, reml_get_type_tag, reml_record_from,
    reml_result_err_payload, reml_result_ok_payload, reml_runtime_io_copy_resources,
    reml_source_metadata_register_record, runtime_build_guard_diagnostic_payload, RemlRecord,
    REML_TAG_RECORD,
};
use std::ffi::c_void;

pub extern "C" fn reml_runtime_io_copy(reader: *mut c_void, writer: *mut c_void) -> *mut c_void {
    // Share the weak C provider's ABI for both scoped reader and writer owners and
    // legacy path strings. Decoding the strong provider's inputs as paths directly
    // would reject scoped handles as invalid input.
    unsafe { reml_runtime_io_copy_resources(reader, writer) }
}

pub extern "C" fn reml_runtime_io_metadata(path: *mut c_void) -> *mut c_void {
    if !unsafe { crate::reml_path_has_native_style(path) } {
        return metadata_invalid_path_result("path style does not match the host");
    }
    let path = match unsafe { config_string_from_value(path) } {
        Ok(Some(path)) => path,
        Ok(None) | Err(_) => {
            return metadata_invalid_path_result("metadata bridge expects path");
        }
    };

    match crate::io::File::metadata_at(std::path::Path::new(&path)) {
        Ok(metadata) => unsafe { reml_result_ok_payload(box_io_metadata_record(&metadata)) },
        Err(error) => metadata_error_result(error),
    }
}

#[export_name = "reml_std_io_metadata_size"]
pub extern "C" fn reml_runtime_io_metadata_size(metadata: *mut c_void) -> *mut c_void {
    unsafe { io_record_field_owned(metadata, 0, 4) }.unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_std_io_metadata_permissions"]
pub extern "C" fn reml_runtime_io_metadata_permissions(metadata: *mut c_void) -> *mut c_void {
    unsafe { io_record_field_owned(metadata, 3, 4) }.unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_std_io_permissions_unix_mode"]
pub extern "C" fn reml_runtime_io_permissions_unix_mode(permissions: *mut c_void) -> *mut c_void {
    unsafe { io_record_field_owned(permissions, 0, 2) }.unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_std_io_permissions_windows_attributes"]
pub extern "C" fn reml_runtime_io_permissions_windows_attributes(
    permissions: *mut c_void,
) -> *mut c_void {
    unsafe { io_record_field_owned(permissions, 1, 2) }.unwrap_or(std::ptr::null_mut())
}

unsafe fn io_record_field_owned(
    value: *mut c_void,
    index: usize,
    expected_fields: i64,
) -> Option<*mut c_void> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_RECORD {
        return None;
    }
    let record = unsafe { &*(value as *const RemlRecord) };
    if record.field_count != expected_fields || record.values.is_null() {
        return None;
    }
    let field = unsafe { *record.values.add(index) };
    if !field.is_null() {
        unsafe { inc_ref(field) };
    }
    Some(field)
}

fn box_io_permissions_record(permissions: crate::io::FilePermissions) -> *mut c_void {
    const SCHEMA: &[u8] = b"unix_mode\x1fwindows_attributes";
    let unix_mode = permissions
        .unix_mode_value()
        .map(|value| unsafe { reml_box_i64(value as i64) })
        .unwrap_or(std::ptr::null_mut());
    let windows_attributes = permissions
        .windows_attributes_value()
        .map(|value| unsafe { reml_box_i64(value as i64) })
        .unwrap_or(std::ptr::null_mut());
    let mut fields = [unix_mode, windows_attributes];
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        dec_ref(unix_mode);
        dec_ref(windows_attributes);
    }
    record
}

fn box_io_metadata_record(metadata: &crate::io::FileMetadata) -> *mut c_void {
    const SCHEMA: &[u8] = b"size\x1fcreated\x1fmodified\x1fpermissions";
    let size = unsafe { reml_box_i64(metadata.size() as i64) };
    // P12b defines the public timestamp carrier. For the current shared provider contract, unavailable values are None.
    let created = std::ptr::null_mut();
    let modified = std::ptr::null_mut();
    let permissions = box_io_permissions_record(metadata.permissions());
    let mut fields = [size, created, modified, permissions];
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        dec_ref(size);
        dec_ref(permissions);
    }
    record
}

fn metadata_invalid_path_result(message: &str) -> *mut c_void {
    metadata_error_result(
        crate::io::IoError::new(crate::io::IoErrorKind::InvalidInput, message).with_context(
            crate::io::IoContext::new("file.metadata").with_capability("io.fs.permissions.read"),
        ),
    )
}

fn metadata_error_result(error: crate::io::IoError) -> *mut c_void {
    let diagnostic = crate::prelude::ensure::IntoDiagnostic::into_diagnostic(error);
    unsafe { reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic)) }
}

#[cfg(test)]
mod metadata_boundary_tests {
    use super::*;

    #[test]
    fn metadata_field_returns_an_independent_owner_and_rejects_invalid_layouts() {
        unsafe {
            let permissions =
                crate::runtime_owned_record(vec![reml_box_i64(7), std::ptr::null_mut()]);
            let metadata = crate::runtime_owned_record(vec![
                reml_box_i64(5),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                permissions,
            ]);
            let size = reml_runtime_io_metadata_size(metadata);
            let permissions = reml_runtime_io_metadata_permissions(metadata);
            dec_ref(metadata);
            assert_eq!(crate::reml_unbox_i64(size), 5);
            let mode = reml_runtime_io_permissions_unix_mode(permissions);
            assert!(reml_runtime_io_permissions_windows_attributes(permissions).is_null());
            dec_ref(permissions);
            assert_eq!(crate::reml_unbox_i64(mode), 7);
            dec_ref(size);
            dec_ref(mode);
            let wrong = reml_box_i64(1);
            let wrong_layout = crate::runtime_owned_record(vec![reml_box_i64(1)]);
            for function in [
                reml_runtime_io_metadata_size,
                reml_runtime_io_metadata_permissions,
                reml_runtime_io_permissions_unix_mode,
                reml_runtime_io_permissions_windows_attributes,
            ] {
                assert!(function(std::ptr::null_mut()).is_null());
                assert!(function(wrong).is_null());
                assert!(function(wrong_layout).is_null());
            }
            let rejected = reml_runtime_io_metadata(wrong);
            assert!(crate::reml_is_ctor_tag(rejected, crate::RESULT_TAG_ERR));
            let diagnostic = crate::reml_adt_payload(rejected);
            let fields = crate::p50_errors_record_fields(diagnostic, 23).unwrap();
            assert_eq!(
                crate::capability_abi_decode::capability_abi_string_from_ptr(fields[2]).as_deref(),
                Some("std.io file.metadata failed: metadata bridge expects path")
            );
            assert_eq!(crate::reml_unbox_i64(wrong), 1);
            dec_ref(rejected);
            dec_ref(wrong);
            dec_ref(wrong_layout);
        }
    }
}
