//! I/O copy provider integration, metadata diagnostics, and owned field projection.
use super::{
    config_string_from_value, dec_ref, reml_box_i64, reml_record_from, reml_result_err_payload,
    reml_result_ok_payload, reml_runtime_io_copy_resources, reml_source_metadata_register_record,
};
use crate::io::IoErrorKind;
use crate::runtime::io_handler::io_error_record;
use std::ffi::c_void;

pub extern "C" fn reml_runtime_io_copy(reader: *mut c_void, writer: *mut c_void) -> *mut c_void {
    // Share the weak C provider's ABI for both scoped reader and writer owners and
    // legacy path strings. Decoding the strong provider's inputs as paths directly
    // would reject scoped handles as invalid input.
    unsafe { reml_runtime_io_copy_resources(reader, writer) }
}

pub extern "C" fn reml_runtime_io_metadata(path: *mut c_void) -> *mut c_void {
    if !unsafe { crate::reml_path_has_native_style(path) } {
        return metadata_error_result(
            IoErrorKind::InvalidInput,
            "path style does not match the host",
            Some(path),
        );
    }
    let text = match unsafe { config_string_from_value(path) } {
        Ok(Some(text)) => text,
        Ok(None) | Err(_) => {
            return metadata_error_result(
                IoErrorKind::InvalidInput,
                "metadata expects a path",
                None,
            );
        }
    };

    match crate::io::File::metadata_at(std::path::Path::new(&text)) {
        Ok(metadata) => unsafe { reml_result_ok_payload(box_io_metadata_record(&metadata)) },
        Err(error) => metadata_error_result(error.kind(), error.message(), Some(path)),
    }
}

unsafe extern "C" {
    #[link_name = "reml_std_io_metadata_size"]
    fn c_reml_std_io_metadata_size(metadata: *mut c_void) -> *mut c_void;
    #[link_name = "reml_std_io_metadata_permissions"]
    fn c_reml_std_io_metadata_permissions(metadata: *mut c_void) -> *mut c_void;
    #[link_name = "reml_std_io_permissions_unix_mode"]
    fn c_reml_std_io_permissions_unix_mode(permissions: *mut c_void) -> *mut c_void;
    #[link_name = "reml_std_io_permissions_windows_attributes"]
    fn c_reml_std_io_permissions_windows_attributes(permissions: *mut c_void) -> *mut c_void;
}

pub extern "C" fn reml_runtime_io_metadata_size(metadata: *mut c_void) -> *mut c_void {
    unsafe { c_reml_std_io_metadata_size(metadata) }
}

pub extern "C" fn reml_runtime_io_metadata_permissions(metadata: *mut c_void) -> *mut c_void {
    unsafe { c_reml_std_io_metadata_permissions(metadata) }
}

pub extern "C" fn reml_runtime_io_permissions_unix_mode(permissions: *mut c_void) -> *mut c_void {
    unsafe { c_reml_std_io_permissions_unix_mode(permissions) }
}

pub extern "C" fn reml_runtime_io_permissions_windows_attributes(
    permissions: *mut c_void,
) -> *mut c_void {
    unsafe { c_reml_std_io_permissions_windows_attributes(permissions) }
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
    let created = box_optional_timestamp(metadata.created_at());
    let modified = box_optional_timestamp(metadata.modified_at());
    let permissions = box_io_permissions_record(metadata.permissions());
    let mut fields = [size, created, modified, permissions];
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        for field in fields {
            dec_ref(field);
        }
    }
    record
}

#[cfg(any(feature = "time", feature = "metrics"))]
type FileTime = crate::time::Timestamp;
#[cfg(not(any(feature = "time", feature = "metrics")))]
type FileTime = std::time::SystemTime;

/// A time that the file system does not provide stays `None`.
fn box_optional_timestamp(value: Option<FileTime>) -> *mut c_void {
    #[cfg(not(any(feature = "time", feature = "metrics")))]
    let value = value.and_then(|time| crate::time::Timestamp::from_system_time(time).ok());
    value.map_or(
        std::ptr::null_mut(),
        crate::time::carrier::timestamp_into_record,
    )
}

/// Returns the `IoError` record that the public signature declares.
fn metadata_error_result(
    kind: IoErrorKind,
    message: &str,
    path: Option<*mut c_void>,
) -> *mut c_void {
    unsafe { reml_result_err_payload(io_error_record(kind, message, path, Some("metadata"))) }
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
            let fields =
                crate::p50_errors_record_fields(crate::reml_adt_payload(rejected), 5).unwrap();
            assert!(crate::reml_is_ctor_tag(fields[0], 3));
            assert_eq!(
                crate::capability_abi_decode::capability_abi_string_from_ptr(fields[1]).as_deref(),
                Some("metadata expects a path")
            );
            assert!(fields[2].is_null());
            assert_eq!(crate::reml_unbox_i64(wrong), 1);
            dec_ref(rejected);
            dec_ref(wrong);
            dec_ref(wrong_layout);
        }
    }
}
