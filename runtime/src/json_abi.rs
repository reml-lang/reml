//! Type-specific JSON constructor decoding and cloning of borrowed inputs.
use super::data_value_abi::{runtime_json_from_value, runtime_json_value};
use super::{
    config_string_from_value, reml_boxed_int_is_unsigned, reml_get_type_tag, reml_unbox_bool,
    reml_unbox_float, reml_unbox_i64, runtime_collect_ptr_list, REML_TAG_ARRAY, REML_TAG_BOOL,
    REML_TAG_FLOAT, REML_TAG_INT, REML_TAG_LIST,
};
use std::ffi::c_void;

use super::collections_map_abi::runtime_map_entries;

#[export_name = "reml_std_encode_json_null_v1"]
pub extern "C" fn reml_std_encode_json_null_v1() -> *mut c_void {
    runtime_json_value(crate::data::json::Json::null())
}

#[export_name = "reml_std_encode_json_string_v1"]
pub extern "C" fn reml_std_encode_json_string_v1(value: *mut c_void) -> *mut c_void {
    match unsafe { config_string_from_value(value) } {
        Ok(Some(value)) => runtime_json_value(crate::data::json::Json::string(value)),
        _ => std::ptr::null_mut(),
    }
}

#[export_name = "reml_std_encode_json_bool_v1"]
pub extern "C" fn reml_std_encode_json_bool_v1(value: *mut c_void) -> *mut c_void {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_BOOL {
        return std::ptr::null_mut();
    }
    runtime_json_value(crate::data::json::Json::bool(unsafe {
        reml_unbox_bool(value)
    }))
}

unsafe fn json_number_value(value: *mut c_void) -> Option<crate::data::json::Json> {
    if value.is_null() {
        return None;
    }
    match unsafe { reml_get_type_tag(value) } {
        REML_TAG_INT if unsafe { reml_boxed_int_is_unsigned(value) } => Some(
            crate::data::json::Json::unsigned(unsafe { reml_unbox_i64(value) } as u64),
        ),
        REML_TAG_INT => Some(crate::data::json::Json::integer(unsafe {
            reml_unbox_i64(value)
        })),
        REML_TAG_FLOAT => crate::data::json::Json::float(unsafe { reml_unbox_float(value) }).ok(),
        _ => None,
    }
}

unsafe fn json_array_values(values: *mut c_void) -> Option<Vec<crate::data::json::Json>> {
    if !values.is_null()
        && !matches!(
            unsafe { reml_get_type_tag(values) },
            REML_TAG_LIST | REML_TAG_ARRAY
        )
    {
        return None;
    }
    let mut decoded = Vec::new();
    for value in unsafe { runtime_collect_ptr_list(values) } {
        let value = (unsafe { runtime_json_from_value(value) })?;
        decoded.push(value.clone());
    }
    Some(decoded)
}

unsafe fn json_object_values(
    values: *mut c_void,
) -> Option<std::collections::BTreeMap<String, crate::data::json::Json>> {
    let entries = (unsafe { runtime_map_entries(values) })?;
    let mut decoded = std::collections::BTreeMap::new();
    for (key, value) in entries {
        let key = (unsafe { config_string_from_value(key) }).ok().flatten()?;
        let value = (unsafe { runtime_json_from_value(value) })?;
        decoded.insert(key, value.clone());
    }
    Some(decoded)
}

#[export_name = "reml_std_encode_json_number_v1"]
pub extern "C" fn reml_std_encode_json_number_v1(value: *mut c_void) -> *mut c_void {
    let Some(value) = (unsafe { json_number_value(value) }) else {
        return std::ptr::null_mut();
    };
    runtime_json_value(value)
}

#[export_name = "reml_std_encode_json_array_v1"]
pub extern "C" fn reml_std_encode_json_array_v1(values: *mut c_void) -> *mut c_void {
    let Some(decoded) = (unsafe { json_array_values(values) }) else {
        return std::ptr::null_mut();
    };
    runtime_json_value(crate::data::json::Json::array(decoded))
}

#[export_name = "reml_std_encode_json_object_v1"]
pub extern "C" fn reml_std_encode_json_object_v1(values: *mut c_void) -> *mut c_void {
    let Some(decoded) = (unsafe { json_object_values(values) }) else {
        return std::ptr::null_mut();
    };
    runtime_json_value(crate::data::json::Json::object(decoded))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        dec_ref, reml_box_bool, reml_box_float, reml_box_i64, reml_box_u64, runtime_box_string,
        runtime_map_insert_owned_local, runtime_owned_list, Map_u002Eempty_map,
    };

    fn value(pointer: *mut c_void) -> serde_json::Value {
        unsafe { runtime_json_from_value(pointer) }
            .unwrap()
            .as_serde()
            .clone()
    }

    #[test]
    fn json_constructors_reject_invalid_scalars_and_nonfinite_numbers() {
        for (input, expected) in [
            (
                unsafe { reml_box_i64(i64::MAX) },
                Some(serde_json::json!(i64::MAX)),
            ),
            (
                unsafe { reml_box_u64(u64::MAX) },
                Some(serde_json::json!(u64::MAX)),
            ),
            (
                unsafe { reml_box_float(1.25) },
                Some(serde_json::json!(1.25)),
            ),
            (unsafe { reml_box_float(f64::INFINITY) }, None),
            (unsafe { reml_box_float(f64::NEG_INFINITY) }, None),
            (unsafe { reml_box_float(f64::NAN) }, None),
            (unsafe { reml_box_bool(1) }, None),
        ] {
            let output = reml_std_encode_json_number_v1(input);
            assert_eq!(
                if output.is_null() {
                    None
                } else {
                    Some(value(output))
                },
                expected
            );
            unsafe {
                dec_ref(output);
                dec_ref(input);
            }
        }
        assert!(reml_std_encode_json_string_v1(std::ptr::null_mut()).is_null());
        assert!(reml_std_encode_json_number_v1(std::ptr::null_mut()).is_null());
        assert!(reml_std_encode_json_bool_v1(std::ptr::null_mut()).is_null());
        let input = unsafe { reml_box_bool(1) };
        let output = reml_std_encode_json_bool_v1(input);
        unsafe { dec_ref(input) };
        assert_eq!(value(output), serde_json::json!(true));
        unsafe { dec_ref(output) };
    }

    #[test]
    fn json_arrays_and_objects_clone_values_and_preserve_input_borrows_on_failure() {
        let input = unsafe { runtime_box_string("x") };
        let string = reml_std_encode_json_string_v1(input);
        unsafe { dec_ref(input) };
        let null = reml_std_encode_json_null_v1();
        let children = unsafe { runtime_owned_list(vec![string, null]) };
        let array = reml_std_encode_json_array_v1(children);
        unsafe { dec_ref(children) };
        assert_eq!(value(array), serde_json::json!(["x", null]));
        let input = unsafe {
            runtime_map_insert_owned_local(Map_u002Eempty_map(), runtime_box_string("z"), array)
        };
        let null = reml_std_encode_json_null_v1();
        let input = unsafe { runtime_map_insert_owned_local(input, runtime_box_string("a"), null) };
        let output = reml_std_encode_json_object_v1(input);
        unsafe { dec_ref(input) };
        assert_eq!(value(output).to_string(), r#"{"a":null,"z":["x",null]}"#);
        unsafe { dec_ref(output) };
        let input = unsafe { runtime_owned_list(vec![reml_box_i64(7)]) };
        assert!(reml_std_encode_json_array_v1(input).is_null());
        assert_eq!(unsafe { runtime_collect_ptr_list(input) }.len(), 1);
        unsafe { dec_ref(input) };
    }
}
