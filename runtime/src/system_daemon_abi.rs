//! Daemon input decoding, host integration, and native and bridge results.
use super::{
    reml_adt_new, reml_get_type_tag, reml_record_from, reml_result_err_payload,
    reml_result_ok_payload, runtime_box_string, RemlRecord, REML_TAG_RECORD,
};
use crate::capability_abi_decode::capability_abi_string_from_ptr;
use std::ffi::{c_char, c_void, CStr};

/// 互換の C ABI が返す、値を持たない結果。
#[repr(C)]
#[derive(Debug)]
struct BridgeAbiUnitResultHandle {
    ok: bool,
    error: Option<String>,
}

fn bridge_abi_ok_result() -> *mut c_void {
    Box::into_raw(Box::new(BridgeAbiUnitResultHandle {
        ok: true,
        error: None,
    }))
    .cast()
}

fn bridge_abi_error_result(error: impl Into<String>) -> *mut c_void {
    Box::into_raw(Box::new(BridgeAbiUnitResultHandle {
        ok: false,
        error: Some(error.into()),
    }))
    .cast()
}

unsafe fn bridge_abi_optional_c_string(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .ok()
        .map(str::to_owned)
}

fn daemon_error_kind_tag(kind: crate::system::daemon::DaemonErrorKind) -> i32 {
    match kind {
        crate::system::daemon::DaemonErrorKind::Unsupported => 0,
        crate::system::daemon::DaemonErrorKind::PermissionDenied => 1,
        crate::system::daemon::DaemonErrorKind::InvalidConfig => 2,
        crate::system::daemon::DaemonErrorKind::IoFailure => 3,
    }
}

unsafe fn runtime_box_daemon_error(error: &crate::system::daemon::DaemonError) -> *mut c_void {
    let kind = unsafe { reml_adt_new(daemon_error_kind_tag(error.kind), std::ptr::null_mut()) };
    let message = unsafe { runtime_box_string(&error.message) };
    let mut fields = [kind, message];
    unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) }
}

#[export_name = "reml_std_platform_system_daemon_daemonize"]
/// Reads compatibility C ABI daemon settings from strings and returns the result of daemonizing.
///
/// # Safety
///
/// Each non-null argument must point to a valid NUL-terminated C string that stays readable for the duration of the call.
pub unsafe extern "C" fn reml_runtime_daemon_daemonize(
    name: *const c_char,
    pid_file: *const c_char,
    working_dir: *const c_char,
    _reserved: *const c_char,
) -> *mut c_void {
    let name = match unsafe { decode_daemon_c_name(name) } {
        Ok(name) => name,
        Err(error) => return error,
    };
    let pid_file = match unsafe { decode_daemon_optional_c_path(pid_file) } {
        Ok(path) => path,
        Err(error) => return error,
    };
    let config = crate::system::daemon::DaemonOptions {
        name,
        pid_file,
        working_dir: match unsafe { decode_daemon_optional_c_path(working_dir) } {
            Ok(path) => path,
            Err(error) => return error,
        },
    };
    match crate::system::daemon::daemonize(config) {
        Ok(()) => bridge_abi_ok_result(),
        Err(error) => bridge_abi_error_result(error.to_string()),
    }
}

#[export_name = "reml_std_platform_system_daemon_daemonize_v2"]
/// Accepts a Reml `DaemonOptions` record and returns a native `Result`.
///
/// # Safety
///
/// `options` must be a valid Reml record with `name`, `pid_file`, and `working_dir` in that order.
/// The current fail-closed path performs no side effects based on the optional paths.
pub unsafe extern "C" fn reml_source_daemon_daemonize(options: *mut c_void) -> *mut c_void {
    let name = match unsafe { decode_daemon_source_name(options) } {
        Ok(name) => name,
        Err(error) => return error,
    };
    let config = crate::system::daemon::DaemonOptions {
        name,
        pid_file: None,
        working_dir: None,
    };
    match crate::system::daemon::daemonize(config) {
        Ok(()) => unsafe { reml_result_ok_payload(std::ptr::null_mut()) },
        Err(error) => unsafe { reml_result_err_payload(runtime_box_daemon_error(&error)) },
    }
}

#[export_name = "reml_std_platform_system_daemon_write_pid_file"]
/// Reads the PID file path from a C ABI string and writes the given PID.
///
/// # Safety
///
/// A non-null `path` must point to a valid NUL-terminated C string that stays readable for the duration of the call.
pub unsafe extern "C" fn reml_runtime_daemon_write_pid_file(
    path: *const c_char,
    pid: i64,
) -> *mut c_void {
    let Some(path) = (unsafe { bridge_abi_optional_c_string(path) }) else {
        return bridge_abi_error_result("pid file path が空です");
    };
    let path = match crate::path::PathBuf::try_from(path.as_str()) {
        Ok(path) => path,
        Err(err) => return bridge_abi_error_result(err.to_string()),
    };
    match crate::system::daemon::write_pid_file(path, pid) {
        Ok(()) => bridge_abi_ok_result(),
        Err(error) => bridge_abi_error_result(error.to_string()),
    }
}

#[export_name = "reml_std_platform_system_daemon_write_pid_file_v2"]
pub extern "C" fn reml_platform_daemon_write_pid_file_v2(
    path: *mut c_void,
    pid: *mut c_void,
) -> *mut c_void {
    let Some(path_text) = capability_abi_string_from_ptr(path) else {
        let error = crate::system::daemon::DaemonError::new(
            crate::system::daemon::DaemonErrorKind::InvalidConfig,
            "Path carrier が不正です",
        );
        return unsafe { reml_result_err_payload(runtime_box_daemon_error(&error)) };
    };
    let path = match decode_daemon_native_path(&path_text) {
        Ok(path) => path,
        Err(error) => return error,
    };
    let pid = unsafe { crate::native_value_access::process_id_from_value(pid) };
    match crate::system::daemon::write_pid_file(path, pid) {
        Ok(()) => unsafe { reml_result_ok_payload(std::ptr::null_mut()) },
        Err(error) => unsafe { reml_result_err_payload(runtime_box_daemon_error(&error)) },
    }
}

unsafe fn decode_daemon_c_name(name: *const c_char) -> Result<String, *mut c_void> {
    let Some(name) = (unsafe { bridge_abi_optional_c_string(name) }) else {
        return Err(bridge_abi_error_result("daemon name が空です"));
    };
    if name.trim().is_empty() {
        return Err(bridge_abi_error_result("daemon name が空です"));
    }
    Ok(name)
}

unsafe fn decode_daemon_optional_c_path(
    value: *const c_char,
) -> Result<Option<crate::path::PathBuf>, *mut c_void> {
    Ok(match unsafe { bridge_abi_optional_c_string(value) } {
        Some(path) => match crate::path::PathBuf::try_from(path.as_str()) {
            Ok(path) => Some(path),
            Err(err) => return Err(bridge_abi_error_result(err.to_string())),
        },
        None => None,
    })
}

unsafe fn decode_daemon_source_name(options: *mut c_void) -> Result<String, *mut c_void> {
    if options.is_null() || unsafe { reml_get_type_tag(options) } != REML_TAG_RECORD {
        return Err(invalid_daemon_options("DaemonOptions record が必要です"));
    }
    let record = unsafe { &*(options as *const RemlRecord) };
    if record.field_count != 3 || record.values.is_null() {
        return Err(invalid_daemon_options("DaemonOptions record が不正です"));
    }
    let fields = unsafe { std::slice::from_raw_parts(record.values, record.field_count as usize) };
    let Some(name) = capability_abi_string_from_ptr(fields[0]) else {
        return Err(invalid_daemon_options("DaemonOptions.name が不正です"));
    };
    Ok(name)
}

fn invalid_daemon_options(message: &str) -> *mut c_void {
    let error = crate::system::daemon::DaemonError::new(
        crate::system::daemon::DaemonErrorKind::InvalidConfig,
        message,
    );
    unsafe { reml_result_err_payload(runtime_box_daemon_error(&error)) }
}

fn decode_daemon_native_path(path_text: &str) -> Result<crate::path::PathBuf, *mut c_void> {
    match crate::path::PathBuf::try_from(path_text) {
        Ok(path) => Ok(path),
        Err(error) => {
            let error = crate::system::daemon::DaemonError::new(
                crate::system::daemon::DaemonErrorKind::InvalidConfig,
                error.to_string(),
            );
            Err(unsafe { reml_result_err_payload(runtime_box_daemon_error(&error)) })
        }
    }
}

#[cfg(all(test, not(feature = "metrics")))]
mod daemon_runtime_tests {
    use super::*;
    use crate::runtime_abi_tests::{decode_err_payload, decode_ok_payload};
    use crate::{reml_is_ctor_tag, RESULT_TAG_ERR};
    #[cfg(unix)]
    #[test]
    fn bridge_abi_daemon_shims_write_pid_and_fail_closed_for_daemonize() {
        use std::ffi::CString;
        use tempfile::tempdir;

        let dir = tempdir().expect("tempdir should be created");
        let pid_path = dir.path().join("bridge_abi-daemon.pid");
        let pid_path = CString::new(pid_path.to_string_lossy().as_bytes())
            .expect("pid path should not contain nul");
        let name = CString::new("bridge_abi-daemon").expect("daemon name should not contain nul");

        let written = unsafe { reml_runtime_daemon_write_pid_file(pid_path.as_ptr(), 4242) };
        assert!(!written.is_null());
        let written = unsafe { Box::from_raw(written as *mut BridgeAbiUnitResultHandle) };
        assert!(written.ok);
        assert!(written.error.is_none());

        let daemonized = unsafe {
            reml_runtime_daemon_daemonize(
                name.as_ptr(),
                pid_path.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
            )
        };
        assert!(!daemonized.is_null());
        let daemonized = unsafe { Box::from_raw(daemonized as *mut BridgeAbiUnitResultHandle) };
        assert!(!daemonized.ok);
        assert!(daemonized.error.is_some());
    }

    #[test]
    fn source_daemon_shim_returns_native_err_for_valid_options_record() {
        let mut fields = vec![
            unsafe { runtime_box_string("source-daemon") },
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        ];
        let options = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
        let result = unsafe { reml_source_daemon_daemonize(options) };

        assert!(!result.is_null());
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
    }

    #[cfg(unix)]
    #[test]
    fn platform_daemon_write_pid_file_v2_validates_path_and_pid_before_writing() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory.path().join("daemon.pid");
        let path_text = path.to_string_lossy();
        let path_value = unsafe { super::runtime_box_string(&path_text) };
        let pid = unsafe { crate::reml_box_i64(4242) };
        let written = super::reml_platform_daemon_write_pid_file_v2(path_value, pid);
        assert!(decode_ok_payload(written).is_null());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "4242\n");
        unsafe {
            crate::dec_ref(path_value);
            crate::dec_ref(pid);
        }

        let invalid = super::reml_platform_daemon_write_pid_file_v2(
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        assert!(!decode_err_payload(invalid).is_null());
    }
}

#[cfg(test)]
mod daemon_boundary_tests {
    use super::*;
    use crate::{
        config_string_from_value, dec_ref, p50_errors_record_fields, reml_adt_payload,
        reml_box_i64, reml_is_ctor_tag, RESULT_TAG_ERR,
    };
    fn bridge_error(value: *mut c_void) -> String {
        assert!(!value.is_null());
        let result = unsafe { Box::from_raw(value as *mut BridgeAbiUnitResultHandle) };
        assert!(!result.ok);
        result.error.unwrap()
    }
    fn native_error(value: *mut c_void) -> String {
        assert!(unsafe { reml_is_ctor_tag(value, RESULT_TAG_ERR) });
        let fields = unsafe { p50_errors_record_fields(reml_adt_payload(value), 2) }.unwrap();
        let text = unsafe { config_string_from_value(fields[1]) }
            .unwrap()
            .unwrap();
        unsafe { dec_ref(value) };
        text
    }
    #[test]
    fn daemon_c_api_checks_name_first_and_accepts_optional_paths() {
        let blank = std::ffi::CString::new("   ").unwrap();
        assert_eq!(
            bridge_error(unsafe {
                reml_runtime_daemon_daemonize(
                    blank.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                )
            }),
            "daemon name が空です"
        );
        assert_eq!(
            bridge_error(unsafe {
                reml_runtime_daemon_daemonize(
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                )
            }),
            "daemon name が空です"
        );
        let name = std::ffi::CString::new("cmr-daemon").unwrap();
        let non_utf8 = std::ffi::CString::new(vec![0xff]).unwrap();
        let invalid_optional = bridge_error(unsafe {
            reml_runtime_daemon_daemonize(
                name.as_ptr(),
                non_utf8.as_ptr(),
                non_utf8.as_ptr(),
                std::ptr::null(),
            )
        });
        let absent_optional = bridge_error(unsafe {
            reml_runtime_daemon_daemonize(
                name.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
            )
        });
        assert_eq!(invalid_optional, absent_optional);
        assert_eq!(
            bridge_error(unsafe { reml_runtime_daemon_write_pid_file(std::ptr::null(), 0) }),
            "pid file path が空です"
        );
    }
    #[test]
    fn source_daemon_checks_record_shape_before_name_and_ignores_optional_fields() {
        assert_eq!(
            native_error(unsafe { reml_source_daemon_daemonize(std::ptr::null_mut()) }),
            "DaemonOptions record が必要です"
        );
        let mut short = [unsafe { runtime_box_string("name") }, std::ptr::null_mut()];
        let value = unsafe { reml_record_from(2, short.as_mut_ptr()) };
        assert_eq!(
            native_error(unsafe { reml_source_daemon_daemonize(value) }),
            "DaemonOptions record が不正です"
        );
        unsafe {
            dec_ref(value);
            dec_ref(short[0])
        };
        let name = unsafe { reml_box_i64(1) };
        let ignored = unsafe { reml_box_i64(2) };
        let mut fields = [name, ignored, ignored];
        let invalid = unsafe { reml_record_from(3, fields.as_mut_ptr()) };
        assert_eq!(
            native_error(unsafe { reml_source_daemon_daemonize(invalid) }),
            "DaemonOptions.name が不正です"
        );
        unsafe {
            dec_ref(invalid);
            dec_ref(name)
        };
        let name = unsafe { runtime_box_string("name") };
        let mut fields = [name, ignored, ignored];
        let options = unsafe { reml_record_from(3, fields.as_mut_ptr()) };
        let result = unsafe { reml_source_daemon_daemonize(options) };
        assert!(native_error(result).contains("daemonize"));
        unsafe {
            dec_ref(options);
            dec_ref(name);
            dec_ref(ignored)
        };
    }
    #[test]
    fn pid_file_v2_validates_carrier_path_and_pid_before_creating_a_file() {
        let error =
            reml_platform_daemon_write_pid_file_v2(std::ptr::null_mut(), std::ptr::null_mut());
        let fields = unsafe { p50_errors_record_fields(reml_adt_payload(error), 2) }.unwrap();
        assert!(unsafe { reml_is_ctor_tag(fields[0], 2) });
        assert_eq!(
            unsafe { config_string_from_value(fields[1]) }
                .unwrap()
                .as_deref(),
            Some("Path carrier が不正です")
        );
        unsafe { dec_ref(error) };
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("absent/sub/pid");
        let value = unsafe { runtime_box_string(path.to_str().unwrap()) };
        let rejected = reml_platform_daemon_write_pid_file_v2(value, std::ptr::null_mut());
        assert!(unsafe { reml_is_ctor_tag(rejected, RESULT_TAG_ERR) });
        assert!(!path.exists());
        assert!(!path.parent().unwrap().exists());
        unsafe {
            dec_ref(value);
            dec_ref(rejected)
        };
    }
}
