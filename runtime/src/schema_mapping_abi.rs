//! 検証済み対応表と変換コールバックを所有するネイティブ境界。

use std::ffi::c_void;

use crate::data::json::Json;
use crate::data::schema_mapping::{TransformFailure, ValidatedMapping};
use crate::data_value_abi::{runtime_json_from_value, runtime_json_value};
use crate::schema_abi::runtime_schema_arc_clone;
use crate::schema_inference_abi::{mapping_description, runtime_mapping_error};
use crate::{
    dec_ref, inc_ref, net_string_from_value, reml_adt_payload, reml_foreign_owner_new,
    reml_foreign_owner_payload_for, reml_get_type_tag, reml_is_ctor_tag, reml_result_err_payload,
    reml_result_ok_payload, runtime_box_option_string, runtime_box_string,
    runtime_collect_ptr_list, runtime_owned_record, RemlRecord, REML_TAG_CLOSURE, REML_TAG_LIST,
    REML_TAG_RECORD, RESULT_TAG_ERR, RESULT_TAG_OK,
};

struct OwnedValue(*mut c_void);

impl OwnedValue {
    unsafe fn retain(value: *mut c_void) -> Self {
        unsafe { inc_ref(value) };
        Self(value)
    }

    fn into_raw(mut self) -> *mut c_void {
        std::mem::replace(&mut self.0, std::ptr::null_mut())
    }
}

impl Drop for OwnedValue {
    fn drop(&mut self) {
        unsafe { dec_ref(self.0) };
    }
}

struct MappingOwner {
    mapping: ValidatedMapping,
    read: OwnedValue,
    write: OwnedValue,
    conversions: Vec<OwnedValue>,
}

struct Conversion {
    source: String,
    target: String,
    callback: OwnedValue,
}

extern "C" fn release_mapping(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload.cast::<MappingOwner>()) });
    }
}

unsafe fn read_converter(value: *mut c_void) -> Option<Conversion> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_RECORD {
        return None;
    }
    let record = unsafe { &*value.cast::<RemlRecord>() };
    if record.field_count != 3 || record.values.is_null() {
        return None;
    }
    // FieldConversion のフィールド順は convert、source、target。
    let [callback, source, target] = unsafe { *record.values.cast::<[*mut c_void; 3]>() };
    if !is_callback(callback) {
        return None;
    }
    Some(Conversion {
        source: unsafe { net_string_from_value(source) }?,
        target: unsafe { net_string_from_value(target) }?,
        callback: unsafe { OwnedValue::retain(callback) },
    })
}

fn is_callback(value: *mut c_void) -> bool {
    !value.is_null() && unsafe { reml_get_type_tag(value) } == REML_TAG_CLOSURE
}

fn mapping_error(code: &str) -> *mut c_void {
    unsafe { reml_result_err_payload(runtime_mapping_error(code)) }
}

#[export_name = "reml_std_encode_schema_prepare_mapping_v1"]
pub extern "C" fn prepare_mapping_v1(
    from: *mut c_void,
    to: *mut c_void,
    descriptor: *mut c_void,
    converters: *mut c_void,
    read: *mut c_void,
    write: *mut c_void,
) -> *mut c_void {
    let Some(from) = (unsafe { runtime_schema_arc_clone(from) }) else {
        return mapping_error("data.schema.mapping.invalid_from");
    };
    let Some(to) = (unsafe { runtime_schema_arc_clone(to) }) else {
        return mapping_error("data.schema.mapping.invalid_to");
    };
    let description = match unsafe { mapping_description(descriptor) } {
        Ok(value) => value,
        Err(code) => return mapping_error(code),
    };
    if !is_callback(read) || !is_callback(write) {
        return mapping_error("data.schema.mapping.invalid_codec");
    }
    if !converters.is_null() && unsafe { reml_get_type_tag(converters) } != REML_TAG_LIST {
        return mapping_error("data.schema.mapping.invalid_conversion");
    }
    let converters: Option<Vec<_>> = unsafe { runtime_collect_ptr_list(converters) }
        .into_iter()
        .map(|value| unsafe { read_converter(value) })
        .collect();
    let Some(converters) = converters else {
        return mapping_error("data.schema.mapping.invalid_conversion");
    };
    let pairs: Vec<_> = converters
        .iter()
        .map(|conversion| (conversion.source.as_str(), conversion.target.as_str()))
        .collect();
    let mapping = match ValidatedMapping::prepare(&from.value, &to.value, &description, &pairs) {
        Ok(value) => value,
        Err(code) => return mapping_error(code),
    };
    let payload = Box::into_raw(Box::new(MappingOwner {
        mapping,
        read: unsafe { OwnedValue::retain(read) },
        write: unsafe { OwnedValue::retain(write) },
        conversions: converters
            .into_iter()
            .map(|conversion| conversion.callback)
            .collect(),
    }));
    let owner = unsafe { reml_foreign_owner_new(payload.cast(), release_mapping as *mut c_void) };
    if owner.is_null() {
        release_mapping(payload.cast());
        return mapping_error("data.schema.mapping.owner_unavailable");
    }
    unsafe { reml_result_ok_payload(owner) }
}

pub(super) fn transform_error(code: &str, field: Option<&str>, reason: &str) -> *mut c_void {
    unsafe {
        runtime_owned_record(vec![
            runtime_box_string(code),
            runtime_box_option_string(field),
            runtime_box_string(reason),
        ])
    }
}

fn failed(error: TransformFailure) -> *mut c_void {
    unsafe {
        reml_result_err_payload(transform_error(
            error.code,
            error.field.as_deref(),
            &error.reason,
        ))
    }
}

impl OwnedValue {
    fn call(&self, input: *mut c_void) -> Result<OwnedValue, String> {
        let mut args = [input];
        let result = OwnedValue(unsafe { crate::callback::call(self.0, &mut args) });
        if unsafe { reml_is_ctor_tag(result.0, RESULT_TAG_OK) } {
            return Ok(result);
        }
        if unsafe { reml_is_ctor_tag(result.0, RESULT_TAG_ERR) } {
            if let Some(reason) = unsafe { net_string_from_value(reml_adt_payload(result.0)) } {
                return Err(reason);
            }
        }
        Err("コールバックの返り値が Result の契約と一致しません".into())
    }

    fn json_payload(&self) -> Result<&Json, String> {
        unsafe { runtime_json_from_value(reml_adt_payload(self.0)) }
            .ok_or_else(|| "コールバックがJSON値を返しませんでした".into())
    }
}

#[export_name = "reml_std_encode_schema_apply_mapping_v1"]
pub extern "C" fn apply_mapping_v1(mapping: *mut c_void, input: *mut c_void) -> *mut c_void {
    crate::callback::propagating(|| {
        let payload =
            unsafe { reml_foreign_owner_payload_for(mapping, release_mapping as *mut c_void) };
        let Some(owner) = (unsafe { payload.cast::<MappingOwner>().as_ref() }) else {
            return failed(TransformFailure {
                code: "data.schema.transform.invalid_mapping",
                field: None,
                reason: "検証済みの対応表が必要です".into(),
            });
        };
        match apply(owner, input) {
            Ok(value) => value.into_raw(),
            Err(error) => failed(error),
        }
    })
}

fn apply(owner: &MappingOwner, input: *mut c_void) -> Result<OwnedValue, TransformFailure> {
    let read = |reason| TransformFailure {
        code: "data.schema.transform.read_failed",
        field: None,
        reason,
    };
    let read_result = owner.read.call(input).map_err(read)?;
    let input = read_result.json_payload().map_err(read)?;
    let output = owner.mapping.apply(input.as_serde(), |index, value| {
        let argument = OwnedValue(runtime_json_value(Json::from_serde(value.clone())));
        let converted = owner.conversions[index].call(argument.0)?;
        Ok(converted.json_payload()?.as_serde().clone())
    })?;
    let argument = OwnedValue(runtime_json_value(Json::from_serde(output)));
    owner
        .write
        .call(argument.0)
        .map_err(|reason| TransformFailure {
            code: "data.schema.transform.write_failed",
            field: None,
            reason,
        })
}
