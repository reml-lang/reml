//! Foreign owners and typed decoding for JSON values.
#[cfg(test)]
use super::dec_ref;
use super::{
    reml_foreign_owner_new, reml_foreign_owner_payload,
    reml_get_type_tag, REML_TAG_FOREIGN_OWNER,
};
use std::ffi::c_void;
use crate::data::json::SharedJson;

const RUNTIME_JSON_MAGIC: u64 = 0x52454D4C_4A534F4E; // "REMLJSON"

#[repr(C)]
struct RuntimeJsonValue {
    magic: u64,
    value: SharedJson,
}

extern "C" fn release_runtime_json_value(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeJsonValue) });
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

#[cfg(test)]
mod tests {
    use super::*;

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
