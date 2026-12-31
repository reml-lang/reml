//! Foreign owners and typed decoding for JSON and timestamp values.
#[cfg(test)]
use super::{dec_ref, inc_ref};
use super::{
    reml_foreign_owner_new, reml_foreign_owner_payload,
    reml_get_type_tag, REML_TAG_FOREIGN_OWNER,
};
use std::ffi::c_void;
use crate::data::json::SharedJson;

const RUNTIME_JSON_MAGIC: u64 = 0x52454D4C_4A534F4E; // "REMLJSON"
const RUNTIME_TIMESTAMP_MAGIC: u64 = 0x52454D4C_54494D45; // "REMLTIME"

#[repr(C)]
struct RuntimeJsonValue {
    magic: u64,
    value: SharedJson,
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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn typed_json_decode_rejects_null_bad_tags_and_magic() {
        assert!(unsafe { runtime_json_from_value(std::ptr::null_mut()) }.is_none());
        let wrong = unsafe { crate::reml_box_i64(1) };
        assert!(unsafe { runtime_json_from_value(wrong) }.is_none());
        unsafe { dec_ref(wrong) };
        let value = crate::data::json::Json::from_serde(serde_json::json!({"items":[1,null,"x"]}));
        let json = runtime_json_value(value);
        assert_eq!(
            unsafe { runtime_json_from_value(json) }.unwrap().as_serde(),
            &serde_json::json!({"items":[1,null,"x"]})
        );
        let payload = unsafe { reml_foreign_owner_payload(json) }.cast::<RuntimeJsonValue>();
        unsafe { (*payload).magic = 0 };
        assert!(unsafe { runtime_json_from_value(json) }.is_none());
        unsafe { (*payload).magic = RUNTIME_JSON_MAGIC };
        unsafe { dec_ref(json) };
    }
}
