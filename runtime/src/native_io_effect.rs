//! 標準Io効果の起動時権限と監査をネイティブ提供元に接続する。

use crate::launch_capability_abi::native_launch_grant;
use crate::native_value_access::p50_errors_record_fields;
use crate::native_value_codec::{config_string_from_value, net_bytes_from_value};
use reml_mir::CapabilityStage;
use reml_runtime_core::audit::standard_io::{Event, LogMetadata, Severity, LIMIT_BYTES, PATH_ENV};
use std::ffi::{c_char, c_void, CStr, CString};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::ptr;
use std::sync::{Mutex, OnceLock};

unsafe extern "C" {
    fn reml_std_system_audit_emit_effect_with_metadata(
        event: *const c_char,
        metadata: *const c_char,
    );
}

struct AuditOutput {
    file: File,
    written: usize,
    truncated: bool,
}

impl AuditOutput {
    fn write(&mut self, event: &Event) -> std::io::Result<()> {
        if self.truncated {
            return Ok(());
        }
        let mut record = serde_json::to_vec(event)?;
        record.push(b'\n');
        let mut marker = serde_json::to_vec(&Event::Truncated {
            limit_bytes: LIMIT_BYTES,
        })?;
        marker.push(b'\n');
        if self.written + record.len() + marker.len() > LIMIT_BYTES {
            self.file.write_all(&marker)?;
            self.truncated = true;
        } else {
            self.file.write_all(&record)?;
            self.written += record.len();
        }
        Ok(())
    }
}

fn emit(event: Event) {
    static OUTPUT: OnceLock<Option<Mutex<AuditOutput>>> = OnceLock::new();
    let output = OUTPUT.get_or_init(|| {
        let path = std::env::var_os(PATH_ENV)?;
        let file = OpenOptions::new().append(true).open(path).ok()?;
        Some(Mutex::new(AuditOutput {
            file,
            written: 0,
            truncated: false,
        }))
    });
    if let Some(Ok(mut output)) = output.as_ref().map(Mutex::lock) {
        if output.write(&event).is_ok() {
            return;
        }
    }
    let Ok(serde_json::Value::Object(mut record)) = serde_json::to_value(event) else {
        return;
    };
    let Some(serde_json::Value::String(name)) = record.remove("event") else {
        return;
    };
    if let (Ok(name), Ok(metadata)) = (
        CString::new(name),
        CString::new(serde_json::Value::Object(record).to_string()),
    ) {
        unsafe {
            reml_std_system_audit_emit_effect_with_metadata(name.as_ptr(), metadata.as_ptr());
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn reml_standard_io_granted_v1(
    launch: u64,
    id: *const c_char,
    stage: *const c_char,
) -> bool {
    let id = unsafe { CStr::from_ptr(id) }.to_str();
    let stage = unsafe { CStr::from_ptr(stage) }
        .to_str()
        .ok()
        .and_then(CapabilityStage::parse);
    match (id, stage) {
        (Ok(id), Some(stage)) => native_launch_grant(launch, id)
            .flatten()
            .is_some_and(|actual| actual >= stage),
        _ => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn reml_standard_io_audit_file_v1(
    operation: *const c_char,
    path: *const c_char,
    capability: *const c_char,
    allowed: bool,
    _blocking: bool,
) {
    emit(Event::file(
        &unsafe { CStr::from_ptr(operation) }.to_string_lossy(),
        &unsafe { CStr::from_ptr(path) }.to_string_lossy(),
        &unsafe { CStr::from_ptr(capability) }.to_string_lossy(),
        allowed,
    ));
}

#[no_mangle]
pub unsafe extern "C" fn reml_standard_io_log_v1(launch: u64, event: *mut c_void) -> *const c_char {
    match native_launch_grant(launch, "audit.emit").flatten() {
        Some(stage) if stage >= CapabilityStage::Beta => {}
        Some(_) => return c"execution.capability.stage_insufficient".as_ptr(),
        None => return c"execution.capability.denied".as_ptr(),
    }
    let Some(fields) = (unsafe { p50_errors_record_fields(event, 6) }) else {
        return c"io.invalid_input".as_ptr();
    };
    // IoLogEvent is a Reml record and arrives in structural field order.
    let [bytes, capability, message, operation, path, severity] = fields.as_slice() else {
        return c"io.invalid_input".as_ptr();
    };
    let Some(severity) = Severity::ALL
        .into_iter()
        .enumerate()
        .find_map(|(tag, level)| unsafe {
            crate::reml_is_ctor_tag(*severity, tag as i32).then_some(level)
        })
    else {
        return c"io.invalid_input".as_ptr();
    };
    let decode = |value| unsafe { config_string_from_value(value) };
    let (Ok(Some(operation)), Ok(path), Ok(capability), Ok(message)) = (
        decode(*operation),
        decode(*path),
        decode(*capability),
        decode(*message),
    ) else {
        return c"io.invalid_input".as_ptr();
    };
    let bytes = if bytes.is_null() {
        None
    } else if unsafe { crate::reml_get_type_tag(*bytes) } == crate::REML_TAG_INT {
        Some(unsafe { crate::reml_unbox_i64(*bytes) } as u64)
    } else {
        return c"io.invalid_input".as_ptr();
    };
    emit(Event::log(LogMetadata {
        operation,
        path,
        bytes,
        capability,
        severity,
        message,
    }));
    ptr::null()
}

#[no_mangle]
pub unsafe extern "C" fn reml_standard_io_unpack_bytes_v1(
    value: *mut c_void,
    data: *mut *mut u8,
    length: *mut usize,
) -> bool {
    if value.is_null() || data.is_null() || length.is_null() {
        return false;
    }
    let Ok(bytes) = (unsafe { net_bytes_from_value(value) }) else {
        return false;
    };
    unsafe {
        *length = bytes.len();
        *data = Box::into_raw(bytes.into_boxed_slice()).cast::<u8>();
    }
    true
}

#[no_mangle]
pub unsafe extern "C" fn reml_standard_io_release_bytes_v1(data: *mut u8, length: usize) {
    unsafe { drop(Box::from_raw(ptr::slice_from_raw_parts_mut(data, length))) };
}

#[no_mangle]
pub unsafe extern "C" fn reml_standard_io_box_bytes_v1(
    data: *const u8,
    length: usize,
) -> *mut c_void {
    let bytes = unsafe { std::slice::from_raw_parts(data, length) };
    unsafe { crate::bytes_array_abi::runtime_box_bytes_array(bytes) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Seek};

    #[test]
    fn standard_io_audit_writes_one_marker_and_keeps_complete_records() {
        let mut output = AuditOutput {
            file: tempfile::tempfile().unwrap(),
            written: 0,
            truncated: false,
        };
        let log = Event::log(LogMetadata {
            operation: "limit".into(),
            path: None,
            bytes: None,
            capability: None,
            severity: Severity::Info,
            message: Some("x".repeat(LIMIT_BYTES / 2)),
        });
        for _ in 0..3 {
            output.write(&log).unwrap();
        }
        assert!(output.file.metadata().unwrap().len() <= LIMIT_BYTES as u64);
        output.file.rewind().unwrap();
        let records = BufReader::new(output.file)
            .lines()
            .map(|line| serde_json::from_str::<Event>(&line.unwrap()).unwrap())
            .collect::<Vec<_>>();
        assert!(matches!(
            records.as_slice(),
            [
                Event::Log { .. },
                Event::Truncated {
                    limit_bytes: LIMIT_BYTES
                }
            ]
        ));
    }
}
