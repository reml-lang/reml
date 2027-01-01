//! Projects Rust time provider values into canonical Reml records.
//!
//! Field order follows the time authoring contract. Returned pointers are owned,
//! and the caller releases the final owner with `dec_ref`. The older boxed millisecond integer uses a separate representation.

use std::ffi::c_void;

use super::{
    ClockDomain, Duration, Instant, TimeError, TimeFormat, TimeResult, Timestamp, Timezone,
};
use crate::prelude::ensure::IntoDiagnostic;

extern "C" {
    fn reml_private_diagnostic_register(value: *mut c_void, json: *const u8, length: i64);
    fn reml_private_diagnostic_lookup(
        value: *mut c_void,
        json: *mut crate::parse::ffi::reml_string_t,
    ) -> bool;
}

/// Projects the six public fields and attaches the diagnostic snapshot to the same owner outside those fields.
pub fn error_into_record(value: TimeError) -> *mut c_void {
    unsafe {
        let timestamp = value.timestamp().map_or(std::ptr::null_mut(), |timestamp| {
            let domain = match timestamp.clock_domain() {
                ClockDomain::Wall => 0,
                ClockDomain::Monotonic => 1,
            };
            let mut fields = [
                crate::reml_box_i64(domain),
                crate::reml_box_i64(i64::from(timestamp.nanos())),
                crate::reml_box_i64(timestamp.seconds()),
            ];
            let record = crate::reml_record_from(3, fields.as_mut_ptr());
            for field in fields {
                crate::dec_ref(field);
            }
            record
        });
        let strings = value
            .public_optional_strings()
            .map(crate::runtime_box_option_string);
        let mut fields = [
            crate::reml_adt_new(value.kind() as i32, std::ptr::null_mut()),
            crate::runtime_box_string(value.message()),
            timestamp,
            strings[0],
            strings[1],
            strings[2],
        ];
        let record = crate::reml_record_from(6, fields.as_mut_ptr());
        for field in fields {
            crate::dec_ref(field);
        }
        attach_time_diagnostic(record, value);
        record
    }
}

pub(super) unsafe fn attach_time_diagnostic(record: *mut c_void, error: TimeError) {
    let diagnostic = error.into_diagnostic();
    let snapshot = serde_json::json!({
        "code": diagnostic.code,
        "domain": diagnostic.domain,
        "severity": diagnostic.severity,
        "message": diagnostic.message,
        "notes": diagnostic.notes.iter().map(|note| &note.message).collect::<Vec<_>>(),
        "extensions": diagnostic.extensions,
        "audit_metadata": diagnostic.audit_metadata,
    })
    .to_string();
    unsafe { reml_private_diagnostic_register(record, snapshot.as_ptr(), snapshot.len() as i64) };
}

/// Reads the diagnostic snapshot attached to the record owner as an independent JSON value.
///
/// # Safety
/// Keep the `record` owner alive throughout the call and avoid concurrent metadata replacement.
pub unsafe fn error_diagnostic_snapshot(record: *mut c_void) -> Option<serde_json::Value> {
    let mut raw = crate::parse::ffi::reml_string_t {
        data: std::ptr::null(),
        length: 0,
    };
    if !unsafe { reml_private_diagnostic_lookup(record, &mut raw) } {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(raw.data, raw.length as usize) };
    serde_json::from_slice(bytes).ok()
}

fn timezone_result(value: super::TimeResult<Timezone>) -> *mut c_void {
    unsafe {
        match value {
            Ok(zone) => crate::reml_result_ok_payload(timezone_into_record(&zone)),
            Err(error) => crate::reml_result_err_payload(error_into_record(error)),
        }
    }
}

/// Delegates name resolution and capability checks to the existing provider.
///
/// # Safety
/// `name` must point to a readable UTF-8 buffer for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn reml_std_time_timezone(
    name: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    if name.length < 0 || (name.data.is_null() && name.length != 0) {
        return timezone_result(Err(TimeError::invalid_timezone("invalid timezone string")));
    }
    let bytes = if name.length == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(name.data, name.length as usize) }
    };
    match std::str::from_utf8(bytes) {
        Ok(name) => timezone_result(super::timezone(name)),
        Err(_) => timezone_result(Err(TimeError::invalid_timezone("timezone is not UTF-8"))),
    }
}

/// Preserves the provider's local-zone environment snapshot and capability decision.
#[no_mangle]
pub extern "C" fn reml_std_time_local() -> *mut c_void {
    timezone_result(super::local())
}

/// Converts a normalized duration to an owned `[seconds, nanos]` record.
///
/// Copies the Rust value. Raw fields can enter only through a checked constructor.
pub fn duration_into_record(value: Duration) -> *mut c_void {
    unsafe {
        let mut fields = [
            crate::reml_box_i64(value.seconds()),
            crate::reml_box_i64(i64::from(value.nanos())),
        ];
        let record = crate::reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        for field in fields {
            crate::dec_ref(field);
        }
        record
    }
}

unsafe fn record_fields(value: *mut c_void, expected: usize) -> TimeResult<Vec<*mut c_void>> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_RECORD {
        return Err(TimeError::invalid_format(
            "time value is not a record owner",
        ));
    }
    let record = unsafe { &*value.cast::<crate::RemlRecord>() };
    if record.field_count != expected as i64 || record.values.is_null() {
        return Err(TimeError::invalid_format(
            "time record has an invalid layout",
        ));
    }
    Ok(unsafe { std::slice::from_raw_parts(record.values, expected).to_vec() })
}

unsafe fn int_field(value: *mut c_void) -> TimeResult<i64> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_INT {
        return Err(TimeError::invalid_format("time record field is not Int"));
    }
    Ok(unsafe { crate::reml_unbox_i64(value) })
}

/// Validates the normalized duration record and reads it as a Rust value without consuming it.
///
/// # Safety
/// `value` and its two fields must remain live throughout the call.
pub unsafe fn duration_from_record(value: *mut c_void) -> TimeResult<Duration> {
    let fields = unsafe { record_fields(value, 2) }?;
    let seconds = unsafe { int_field(fields[0]) }?;
    let nanos = unsafe { int_field(fields[1]) }?;
    let nanos = i32::try_from(nanos)
        .map_err(|_| TimeError::time_overflow("Duration nanos field is out of range"))?;
    Duration::try_from_parts(seconds, nanos)
}

/// Validates the `TimeFormat` tag (0, 1, or 2) and reads the borrowed value as a Rust value.
pub unsafe fn time_format_from_value(value: *mut c_void) -> TimeResult<TimeFormat> {
    if value.is_null() {
        return Err(TimeError::invalid_format("TimeFormat is null"));
    }
    if unsafe { crate::reml_is_ctor_tag(value, 0) } {
        return Ok(TimeFormat::Rfc3339);
    }
    if unsafe { crate::reml_is_ctor_tag(value, 1) } {
        return Ok(TimeFormat::Unix);
    }
    if unsafe { crate::reml_is_ctor_tag(value, 2) } {
        let payload = unsafe { crate::reml_adt_payload(value) };
        let pattern = unsafe { crate::net_string_from_value(payload) }
            .ok_or_else(|| TimeError::invalid_format("TimeFormat.Custom payload is not String"))?;
        return Ok(TimeFormat::Custom(pattern));
    }
    Err(TimeError::invalid_format(
        "unknown TimeFormat constructor tag",
    ))
}

/// Converts a timestamp to an owned private-layout `[seconds, nanos, domain]` record.
pub fn timestamp_into_record(value: Timestamp) -> *mut c_void {
    let domain = match value.clock_domain() {
        ClockDomain::Wall => 0,
        ClockDomain::Monotonic => 1,
    };
    unsafe {
        let mut fields = [
            crate::reml_box_i64(value.seconds()),
            crate::reml_box_i64(i64::from(value.nanos())),
            crate::reml_box_i64(domain),
        ];
        let record = crate::reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        for field in fields {
            crate::dec_ref(field);
        }
        record
    }
}

/// Validates the private-layout timestamp record and reads it without consuming it.
///
/// # Safety
/// `value` and its three fields must remain live throughout the call.
pub unsafe fn timestamp_from_record(value: *mut c_void) -> TimeResult<Timestamp> {
    let fields = unsafe { record_fields(value, 3) }?;
    let seconds = unsafe { int_field(fields[0]) }?;
    let nanos = i32::try_from(unsafe { int_field(fields[1]) }?)
        .map_err(|_| TimeError::time_overflow("Timestamp nanos field is out of range"))?;
    match unsafe { int_field(fields[2]) }? {
        0 => Timestamp::try_from_parts(seconds, nanos),
        _ => Err(TimeError::invalid_format(
            "Timestamp requires the wall clock domain",
        )),
    }
}

/// Converts a monotonic instant to an owned opaque `[seconds, nanos]` record.
pub fn instant_into_record(value: Instant) -> *mut c_void {
    unsafe {
        let mut fields = [
            crate::reml_box_i64(value.seconds()),
            crate::reml_box_i64(i64::from(value.nanos())),
        ];
        let record = crate::reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        for field in fields {
            crate::dec_ref(field);
        }
        record
    }
}

/// Validates the opaque instant record and reads the borrowed value as a monotonic instant.
///
/// # Safety
/// `value` and its two fields must remain live throughout the call.
pub unsafe fn instant_from_record(value: *mut c_void) -> TimeResult<Instant> {
    let fields = unsafe { record_fields(value, 2) }?;
    let seconds = unsafe { int_field(fields[0]) }?;
    let nanos = i32::try_from(unsafe { int_field(fields[1]) }?)
        .map_err(|_| TimeError::time_overflow("Instant nanos field is out of range"))?;
    Instant::try_from_parts(seconds, nanos)
}

/// Converts a provider-resolved time zone to an owned `[name, offset]` record.
///
/// The record independently owns the name buffer and offset record, so the input can be dropped afterward.
pub fn timezone_into_record(value: &Timezone) -> *mut c_void {
    unsafe {
        let mut fields = [
            crate::runtime_box_string(value.name()),
            duration_into_record(value.offset()),
        ];
        let record = crate::reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        for field in fields {
            crate::dec_ref(field);
        }
        record
    }
}

/// Validates a public time zone record and converts it to a provider-resolved Rust value.
pub unsafe fn timezone_from_record(value: *mut c_void) -> TimeResult<Timezone> {
    let fields = unsafe { record_fields(value, 2) }?;
    let name = unsafe { crate::net_string_from_value(fields[0]) }
        .ok_or_else(|| TimeError::invalid_timezone("Timezone name is not String"))?;
    let offset = unsafe { duration_from_record(fields[1]) }?;
    let zone = super::timezone(&name)?;
    if zone.offset() != offset {
        return Err(TimeError::invalid_timezone(
            "Timezone offset does not match the provider result",
        ));
    }
    Ok(zone)
}

/// Converts a `TimeError` to the public `Diagnostic` record.
pub fn error_into_diagnostic_record(value: TimeError) -> *mut c_void {
    let diagnostic = value.into_diagnostic();
    unsafe { crate::runtime_build_guard_diagnostic_payload(&diagnostic) }
}

#[cfg(test)]
mod tests {
    use super::*;

    extern "C" {
        fn reml_std_time_duration_from_millis(value: i64) -> *mut c_void;
        fn reml_std_time_duration_from_micros(value: i64) -> *mut c_void;
        fn reml_std_time_duration_from_nanos(value: i64) -> *mut c_void;
        fn reml_std_time_duration_from_seconds(value: i64) -> *mut c_void;
        fn reml_ctor_payload_Ok(value: *mut c_void) -> *mut c_void;
        fn reml_ctor_payload_Err(value: *mut c_void) -> *mut c_void;
        fn reml_time_attach_diagnostic(
            record: *mut c_void,
            kind_tag: i32,
            message: *const std::ffi::c_char,
        );
    }

    #[test]
    fn native_clock_diagnostics_match_the_rust_projection() {
        for (kind, message) in [
            (
                super::super::TimeErrorKind::SystemClockUnavailable,
                "system clock unavailable",
            ),
            (
                super::super::TimeErrorKind::TimeOverflow,
                "duration parts are out of range",
            ),
            (
                super::super::TimeErrorKind::InvalidFormat,
                "quote \" / slash \\ / newline\n",
            ),
        ] {
            let record = error_into_record(TimeError::new(kind, message));
            let c_message = std::ffi::CString::new(message).unwrap();
            unsafe {
                let rust = error_diagnostic_snapshot(record).unwrap();
                reml_time_attach_diagnostic(record, kind as i32, c_message.as_ptr());
                assert_eq!(error_diagnostic_snapshot(record), Some(rust));
                crate::dec_ref(record);
            }
        }
    }

    #[test]
    fn error_retains_public_options_and_private_diagnostics_until_final_release() {
        let error = TimeError::invalid_timezone("bad zone")
            .with_timezone("UTC+99:00")
            .with_format_pattern("[year]")
            .with_locale("ja-JP")
            .with_timestamp(super::super::Timestamp::from_parts(123, 456))
            .with_capability_context("time.zone.lookup", None, None);
        let record = error_into_record(error);
        unsafe {
            crate::inc_ref(record);
            crate::dec_ref(record);
            let snapshot = error_diagnostic_snapshot(record).expect("private diagnostic");
            assert_eq!(
                snapshot["extensions"]["time"]["capability"],
                "time.zone.lookup"
            );
            assert_eq!(
                snapshot["audit_metadata"]["time.capability"],
                "time.zone.lookup"
            );
            for (index, expected) in [(3, "UTC+99:00"), (4, "[year]"), (5, "ja-JP")] {
                assert_eq!(
                    crate::net_string_from_value(crate::net_field_ptr(record, index)).as_deref(),
                    Some(expected)
                );
            }
            let timestamp = crate::net_field_ptr(record, 2);
            assert_eq!(
                crate::reml_unbox_i64(crate::net_field_ptr(timestamp, 2)),
                123
            );
            let message = crate::net_field_ptr(record, 1);
            crate::inc_ref(message);
            crate::dec_ref(record);
            let mut raw = crate::parse::ffi::reml_string_t {
                data: std::ptr::null(),
                length: 0,
            };
            // The lookup compares keys without dereferencing released records.
            assert!(!reml_private_diagnostic_lookup(record, &mut raw));
            assert_eq!(
                crate::net_string_from_value(message).as_deref(),
                Some("bad zone")
            );
            crate::dec_ref(message);
            assert_eq!(snapshot["extensions"]["time"]["locale"], "ja-JP");
        }
    }

    #[test]
    fn public_timezone_bridge_borrows_input_and_returns_owned_results() {
        crate::capability::registry::reset_for_tests();
        for (name, succeeds) in [("UTC+09:00", true), ("UTC+99:00", false)] {
            let mut input = name.to_owned();
            let result = unsafe {
                reml_std_time_timezone(crate::parse::ffi::reml_string_t {
                    data: input.as_ptr(),
                    length: input.len() as i64,
                })
            };
            assert_eq!(input, name);
            input.clear();
            unsafe {
                let payload = if succeeds {
                    reml_ctor_payload_Ok(result)
                } else {
                    reml_ctor_payload_Err(result)
                };
                crate::inc_ref(payload);
                crate::dec_ref(result);
                if succeeds {
                    assert_eq!(
                        crate::net_string_from_value(crate::net_field_ptr(payload, 0)).as_deref(),
                        Some(name)
                    );
                } else {
                    assert!(error_diagnostic_snapshot(payload).is_some());
                }
                crate::dec_ref(payload);
            }
        }
    }

    #[test]
    fn native_duration_construction_matches_rust_normalization() {
        for value in [i64::MIN, -1001, -1, 0, 1, 1001, i64::MAX] {
            unsafe {
                for (native, rust) in [
                    (
                        reml_std_time_duration_from_millis(value),
                        duration_into_record(Duration::from_millis(value)),
                    ),
                    (
                        reml_std_time_duration_from_seconds(value),
                        duration_into_record(Duration::from_seconds(value)),
                    ),
                    (
                        reml_std_time_duration_from_micros(value),
                        duration_into_record(
                            Duration::from_total_nanoseconds(i128::from(value) * 1_000).unwrap(),
                        ),
                    ),
                    (
                        reml_std_time_duration_from_nanos(value),
                        duration_into_record(
                            Duration::from_total_nanoseconds(i128::from(value)).unwrap(),
                        ),
                    ),
                ] {
                    for index in 0..2 {
                        assert_eq!(
                            crate::reml_unbox_i64(crate::net_field_ptr(native, index)),
                            crate::reml_unbox_i64(crate::net_field_ptr(rust, index))
                        );
                    }
                    crate::dec_ref(native);
                    crate::dec_ref(rust);
                }
            }
        }
    }

    #[test]
    fn duration_preserves_normalized_negative_and_boundary_values() {
        for millis in [i64::MIN, -1001, -1, 0, 1, 1001, i64::MAX] {
            let value = Duration::from_millis(millis);
            let record = duration_into_record(value);
            unsafe {
                assert_eq!(
                    crate::reml_unbox_i64(crate::net_field_ptr(record, 0)),
                    value.seconds()
                );
                assert_eq!(
                    crate::reml_unbox_i64(crate::net_field_ptr(record, 1)),
                    i64::from(value.nanos())
                );
                crate::dec_ref(record);
            }
        }
    }

    #[test]
    fn retained_timezone_children_outlive_input_and_parent_record() {
        crate::capability::registry::reset_for_tests();
        let mut input = String::from("UTC+09:00");
        let zone = super::super::timezone(&input).expect("zone provider");
        let record = timezone_into_record(&zone);
        input.clear();
        drop(zone);
        let name = crate::net_field_ptr(record, 0);
        let offset = crate::net_field_ptr(record, 1);
        unsafe {
            crate::inc_ref(record);
            crate::dec_ref(record);
            crate::inc_ref(name);
            crate::inc_ref(offset);
            crate::dec_ref(record);
            assert_eq!(
                crate::net_string_from_value(name).as_deref(),
                Some("UTC+09:00")
            );
            assert_eq!(
                crate::reml_unbox_i64(crate::net_field_ptr(offset, 0)),
                32400
            );
            assert_eq!(crate::reml_unbox_i64(crate::net_field_ptr(offset, 1)), 0);
            crate::dec_ref(name);
            crate::dec_ref(offset);
        }
    }
}
