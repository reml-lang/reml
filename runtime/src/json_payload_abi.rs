//! Native boxed payload construction for serde JSON values.
use super::{
    reml_array_from, reml_box_bool, reml_box_float, reml_box_i64, runtime_box_string,
    Map_u002Eempty_map,
};
use serde_json::Value;
use std::ffi::c_void;

pub(super) unsafe fn runtime_box_json_value(value: &Value) -> *mut c_void {
    match value {
        Value::Null => std::ptr::null_mut(),
        Value::Bool(flag) => unsafe { reml_box_bool(if *flag { 1 } else { 0 }) },
        Value::Number(number) => unsafe { json_number_payload(number) },
        Value::String(text) => unsafe { runtime_box_string(text) },
        Value::Array(items) => {
            let mut values = items
                .iter()
                .map(|item| unsafe { runtime_box_json_value(item) })
                .collect::<Vec<_>>();
            unsafe { reml_array_from(values.len() as i64, values.as_mut_ptr()) }
        }
        Value::Object(map) => unsafe { runtime_box_json_map(map) },
    }
}

pub(super) unsafe fn runtime_box_json_map(map: &serde_json::Map<String, Value>) -> *mut c_void {
    let mut runtime_map = unsafe { Map_u002Eempty_map() };
    for (key, value) in map {
        let key = unsafe { runtime_box_string(key) };
        let value = unsafe { runtime_box_json_value(value) };
        runtime_map = unsafe { runtime_map_insert_owned_local(runtime_map, key, value) };
    }
    runtime_map
}
use super::collections_map_abi::runtime_map_insert_owned_local;

unsafe fn json_number_payload(number: &serde_json::Number) -> *mut c_void {
    if let Some(value) = number.as_i64() {
        unsafe { reml_box_i64(value) }
    } else if let Some(value) = number.as_u64() {
        if value <= i64::MAX as u64 {
            unsafe { reml_box_i64(value as i64) }
        } else {
            unsafe { runtime_box_string(&value.to_string()) }
        }
    } else if let Some(value) = number.as_f64() {
        unsafe { reml_box_float(value) }
    } else {
        unsafe { runtime_box_string(&number.to_string()) }
    }
}

#[cfg(test)]
mod json_payload_boundary_tests {
    use super::*;
    use crate::{
        config_bool_from_value, config_i64_from_value, config_string_from_value, dec_ref,
        runtime_collect_ptr_list, runtime_map_entries,
    };

    #[test]
    fn json_payload_preserves_integer_limits_and_owns_nested_values() {
        for number in [i64::MIN, i64::MAX] {
            let value = unsafe { runtime_box_json_value(&Value::from(number)) };
            assert_eq!(unsafe { config_i64_from_value(value) }.unwrap(), number);
            unsafe { dec_ref(value) };
        }
        let value = unsafe { runtime_box_json_value(&Value::from(u64::MAX)) };
        assert_eq!(
            unsafe { config_string_from_value(value) }
                .unwrap()
                .as_deref(),
            Some("18446744073709551615")
        );
        unsafe { dec_ref(value) };
        let input = serde_json::json!({"a":[true,null,"葉"],"z":1.5});
        let value = unsafe { runtime_box_json_value(&input) };
        drop(input);
        let entries = unsafe { runtime_map_entries(value) }.unwrap();
        assert_eq!(entries.len(), 2);
        for (key, child) in entries {
            match unsafe { config_string_from_value(key) }
                .unwrap()
                .as_deref()
                .unwrap()
            {
                "a" => {
                    let children = unsafe { runtime_collect_ptr_list(child) };
                    assert_eq!(children.len(), 3);
                    assert!(unsafe { config_bool_from_value(children[0]) }.unwrap());
                    assert!(children[1].is_null());
                    assert_eq!(
                        unsafe { config_string_from_value(children[2]) }
                            .unwrap()
                            .as_deref(),
                        Some("葉")
                    );
                }
                "z" => assert_eq!(unsafe { crate::reml_unbox_float(child) }, 1.5),
                other => panic!("想定外のkey: {other}"),
            }
        }
        unsafe { dec_ref(value) };
        assert!(unsafe { runtime_box_json_value(&Value::Null) }.is_null());
    }
}
