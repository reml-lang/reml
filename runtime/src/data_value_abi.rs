//! Foreign owners and typed decoding for JSON, manifest, data error, and timestamp values.
use super::{
    config_string_from_value, dec_ref, inc_ref, reml_foreign_owner_new, reml_foreign_owner_payload,
    reml_get_type_tag, REML_TAG_FOREIGN_OWNER,
};
use std::ffi::c_void;
use crate::data::json::SharedJson;

const RUNTIME_JSON_MAGIC: u64 = 0x52454D4C_4A534F4E; // "REMLJSON"
const RUNTIME_MANIFEST_MAGIC: u64 = 0x52454D4C_4D414E49; // "REMLMANI"
const RUNTIME_DATA_ERROR_MAGIC: u64 = 0x52454D4C_44415445; // "REMLDATE"
const RUNTIME_TIMESTAMP_MAGIC: u64 = 0x52454D4C_54494D45; // "REMLTIME"

#[repr(C)]
struct RuntimeJsonValue {
    magic: u64,
    value: SharedJson,
}

#[repr(C)]
struct RuntimeManifestValue {
    magic: u64,
    value: ManifestSnapshot,
}

enum ManifestSnapshot {
    Loaded(crate::config::Manifest),
    Validated(crate::config::ValidatedManifest),
}

#[repr(C)]
pub(super) struct RuntimeDataErrorValue {
    pub(super) magic: u64,
    pub(super) violation: *mut c_void,
}

#[repr(C)]
struct RuntimeTimestampValue {
    magic: u64,
    seconds: i64,
    nanos: u32,
}

extern "C" fn release_runtime_json_value(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeJsonValue) });
    }
}

extern "C" fn release_runtime_manifest_value(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeManifestValue) });
    }
}

extern "C" fn release_runtime_data_error_value(payload: *mut c_void) {
    if !payload.is_null() {
        let payload = unsafe { Box::from_raw(payload as *mut RuntimeDataErrorValue) };
        if !payload.violation.is_null() {
            unsafe { dec_ref(payload.violation) };
        }
    }
}

extern "C" fn release_runtime_timestamp_value(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeTimestampValue) });
    }
}

pub(super) fn runtime_json_value(value: impl Into<SharedJson>) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeJsonValue {
        magic: RUNTIME_JSON_MAGIC,
        value: value.into(),
    })) as *mut c_void;
    let owner =
        unsafe { reml_foreign_owner_new(payload, release_runtime_json_value as *mut c_void) };
    if owner.is_null() {
        release_runtime_json_value(payload);
    }
    owner
}

pub(super) unsafe fn runtime_json_from_value(
    value: *mut c_void,
) -> Option<&'static crate::data::json::Json> {
    unsafe { runtime_shared_json(value) }.map(|value| &**value)
}

pub(super) unsafe fn runtime_shared_json(value: *mut c_void) -> Option<&'static SharedJson> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_FOREIGN_OWNER {
        return None;
    }
    let payload = unsafe { reml_foreign_owner_payload(value) } as *const RuntimeJsonValue;
    if payload.is_null() || unsafe { (*payload).magic } != RUNTIME_JSON_MAGIC {
        return None;
    }
    Some(unsafe { &(*payload).value })
}

pub(super) fn runtime_manifest_value(value: crate::config::Manifest) -> *mut c_void {
    manifest_snapshot_value(ManifestSnapshot::Loaded(value))
}

pub(super) fn runtime_validated_manifest_value(
    value: crate::config::ValidatedManifest,
) -> *mut c_void {
    manifest_snapshot_value(ManifestSnapshot::Validated(value))
}

fn manifest_snapshot_value(value: ManifestSnapshot) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeManifestValue {
        magic: RUNTIME_MANIFEST_MAGIC,
        value,
    })) as *mut c_void;
    let owner =
        unsafe { reml_foreign_owner_new(payload, release_runtime_manifest_value as *mut c_void) };
    if owner.is_null() {
        release_runtime_manifest_value(payload);
    }
    owner
}

pub(super) fn runtime_data_error_value(violation: *mut c_void) -> *mut c_void {
    if !violation.is_null() {
        unsafe { inc_ref(violation) };
    }
    let payload = Box::into_raw(Box::new(RuntimeDataErrorValue {
        magic: RUNTIME_DATA_ERROR_MAGIC,
        violation,
    })) as *mut c_void;
    let owner =
        unsafe { reml_foreign_owner_new(payload, release_runtime_data_error_value as *mut c_void) };
    if owner.is_null() {
        release_runtime_data_error_value(payload);
    }
    owner
}

pub(super) fn runtime_timestamp_value() -> *mut c_void {
    let (seconds, nanos) = timestamp_parts(std::time::SystemTime::now());
    box_timestamp_parts(seconds, nanos)
}

fn timestamp_parts(now: std::time::SystemTime) -> (i64, u32) {
    match now.duration_since(std::time::UNIX_EPOCH) {
        Ok(value) => timestamp_duration_parts(value),
        Err(_) => (0, 0),
    }
}

fn timestamp_duration_parts(value: std::time::Duration) -> (i64, u32) {
    (
        i64::try_from(value.as_secs()).unwrap_or(i64::MAX),
        value.subsec_nanos(),
    )
}

fn box_timestamp_parts(seconds: i64, nanos: u32) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeTimestampValue {
        magic: RUNTIME_TIMESTAMP_MAGIC,
        seconds,
        nanos,
    })) as *mut c_void;
    let owner =
        unsafe { reml_foreign_owner_new(payload, release_runtime_timestamp_value as *mut c_void) };
    if owner.is_null() {
        release_runtime_timestamp_value(payload);
    }
    owner
}

unsafe fn typed_manifest_payload(value: *mut c_void) -> Option<*const RuntimeManifestValue> {
    if !value.is_null() && unsafe { reml_get_type_tag(value) } == REML_TAG_FOREIGN_OWNER {
        let payload = unsafe { reml_foreign_owner_payload(value) } as *const RuntimeManifestValue;
        if !payload.is_null() && unsafe { (*payload).magic } == RUNTIME_MANIFEST_MAGIC {
            return Some(payload);
        }
    }
    None
}

fn manifest_decode_error(message: String) -> Box<crate::prelude::ensure::GuardDiagnostic> {
    Box::new(crate::prelude::ensure::GuardDiagnostic {
        code: "manifest.decode.invalid",
        domain: "runtime",
        severity: crate::prelude::ensure::DiagnosticSeverity::Error,
        message,
        notes: Vec::new(),
        extensions: serde_json::Map::new(),
        audit_metadata: serde_json::Map::new(),
    })
}

pub(super) unsafe fn runtime_typed_manifest_from_value(
    value: *mut c_void,
) -> Result<crate::config::Manifest, Box<crate::prelude::ensure::GuardDiagnostic>> {
    if let Some(payload) = unsafe { typed_manifest_payload(value) } {
        if let ManifestSnapshot::Loaded(manifest) = unsafe { &(*payload).value } {
            return Ok(manifest.clone());
        }
    }
    Err(manifest_decode_error(
        "manifest value is not a typed Manifest owner".into(),
    ))
}

pub(super) unsafe fn runtime_manifest_from_validated_value(
    value: *mut c_void,
) -> Option<crate::config::Manifest> {
    let payload = unsafe { typed_manifest_payload(value) }?;
    match unsafe { &(*payload).value } {
        ManifestSnapshot::Validated(manifest) => Some(manifest.as_manifest().clone()),
        ManifestSnapshot::Loaded(_) => None,
    }
}

pub(super) unsafe fn runtime_manifest_from_value(
    value: *mut c_void,
) -> Result<crate::config::Manifest, Box<crate::prelude::ensure::GuardDiagnostic>> {
    if unsafe { typed_manifest_payload(value) }.is_some() {
        return unsafe { runtime_typed_manifest_from_value(value) };
    }
    let path = unsafe { config_string_from_value(value) }.map_err(|message| {
        manifest_decode_error(format!("manifest handle decode failed: {message}"))
    })?;
    let path = path
        .ok_or_else(|| manifest_decode_error("manifest handle decode failed: null value".into()))?;
    crate::config::load_manifest(std::path::Path::new(&path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static VIOLATION_RELEASES: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" fn release_violation(payload: *mut c_void) {
        drop(unsafe { Box::from_raw(payload.cast::<u8>()) });
        VIOLATION_RELEASES.fetch_add(1, Ordering::SeqCst);
    }

    #[test]
    fn data_timestamp_preserves_pre_epoch_fallback_saturated_seconds_and_nanos() {
        use std::time::{Duration, UNIX_EPOCH};
        assert_eq!(timestamp_parts(UNIX_EPOCH), (0, 0));
        assert_eq!(
            timestamp_parts(UNIX_EPOCH - Duration::from_nanos(1)),
            (0, 0)
        );
        assert_eq!(
            // Windows の SystemTime は 100ns 単位。
            timestamp_parts(UNIX_EPOCH + Duration::new(7, 500)),
            (7, 500)
        );
        assert_eq!(
            timestamp_duration_parts(Duration::new(u64::MAX, 999_999_999)),
            (i64::MAX, 999_999_999)
        );
        let owner = box_timestamp_parts(i64::MAX, 999_999_999);
        unsafe {
            inc_ref(owner);
            dec_ref(owner);
        }
        let payload =
            unsafe { &*(reml_foreign_owner_payload(owner) as *const RuntimeTimestampValue) };
        assert_eq!(payload.magic, RUNTIME_TIMESTAMP_MAGIC);
        assert_eq!((payload.seconds, payload.nanos), (i64::MAX, 999_999_999));
        unsafe { dec_ref(owner) };
    }

    #[test]
    fn typed_data_decode_rejects_null_bad_tags_and_magic_and_clones_manifests() {
        assert!(unsafe { runtime_json_from_value(std::ptr::null_mut()) }.is_none());
        assert!(unsafe { runtime_typed_manifest_from_value(std::ptr::null_mut()) }.is_err());
        let wrong = unsafe { crate::reml_box_i64(1) };
        assert!(unsafe { runtime_json_from_value(wrong) }.is_none());
        assert!(unsafe { runtime_typed_manifest_from_value(wrong) }.is_err());
        unsafe { dec_ref(wrong) };
        let value = crate::data::json::Json::from_serde(serde_json::json!({"items":[1,null,"x"]}));
        let json = runtime_json_value(value);
        let manifest = runtime_manifest_value(crate::config::Manifest::default());
        assert!(unsafe { runtime_json_from_value(manifest) }.is_none());
        assert!(unsafe { runtime_typed_manifest_from_value(json) }.is_err());
        assert_eq!(
            unsafe { runtime_json_from_value(json) }.unwrap().as_serde(),
            &serde_json::json!({"items":[1,null,"x"]})
        );
        let payload = unsafe { reml_foreign_owner_payload(json) }.cast::<RuntimeJsonValue>();
        unsafe { (*payload).magic = 0 };
        assert!(unsafe { runtime_json_from_value(json) }.is_none());
        unsafe { (*payload).magic = RUNTIME_JSON_MAGIC };
        let typed = unsafe { runtime_typed_manifest_from_value(manifest) }.unwrap();
        let legacy = unsafe { runtime_manifest_from_value(manifest) }.unwrap();
        unsafe {
            dec_ref(manifest);
            dec_ref(json);
        }
        assert_eq!(
            serde_json::to_value(typed).unwrap(),
            serde_json::to_value(legacy).unwrap()
        );
        assert_eq!(
            unsafe { runtime_typed_manifest_from_value(std::ptr::null_mut()) }
                .unwrap_err()
                .message,
            "manifest value is not a typed Manifest owner"
        );
        assert_eq!(
            unsafe { runtime_manifest_from_value(std::ptr::null_mut()) }
                .unwrap_err()
                .message,
            "manifest handle decode failed: null value"
        );
    }

    #[test]
    fn data_error_retains_violations_until_the_independent_owner_is_released() {
        VIOLATION_RELEASES.store(0, Ordering::SeqCst);
        let violation = unsafe {
            reml_foreign_owner_new(
                Box::into_raw(Box::new(1_u8)).cast(),
                release_violation as *mut c_void,
            )
        };
        let owner = runtime_data_error_value(violation);
        unsafe {
            dec_ref(violation);
            inc_ref(owner);
            dec_ref(owner);
        }
        assert_eq!(VIOLATION_RELEASES.load(Ordering::SeqCst), 0);
        let payload =
            unsafe { &*(reml_foreign_owner_payload(owner) as *const RuntimeDataErrorValue) };
        assert_eq!(payload.magic, RUNTIME_DATA_ERROR_MAGIC);
        assert!(!payload.violation.is_null());
        unsafe { dec_ref(owner) };
        assert_eq!(VIOLATION_RELEASES.load(Ordering::SeqCst), 1);
        let empty = runtime_data_error_value(std::ptr::null_mut());
        unsafe { dec_ref(empty) };
        assert_eq!(VIOLATION_RELEASES.load(Ordering::SeqCst), 1);
    }
}
