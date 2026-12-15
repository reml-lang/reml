//! Tests JSON results, rejection behavior, and ownership.
use super::*;

pub(super) fn encode_json_scalar_direct_abi_is_typed_and_fail_closed() {
    let null = super::super::reml_std_encode_json_null_v1();
    assert_eq!(stringify_runtime_json(null), "null");

    let string_input = boxed_string_value("line\n\"q\"");
    let string = super::super::reml_std_encode_json_string_v1(string_input);
    assert_eq!(stringify_runtime_json(string), r#""line\n\"q\"""#);

    let bool_input = unsafe { reml_box_bool(1) };
    let boolean = super::super::reml_std_encode_json_bool_v1(bool_input);
    assert_eq!(stringify_runtime_json(boolean), "true");

    let int_input = unsafe { reml_box_i64(-42) };
    let integer = super::super::reml_std_encode_json_number_v1(int_input);
    assert_eq!(stringify_runtime_json(integer), "-42");

    let float_input = unsafe { reml_box_float(1.25) };
    let float = super::super::reml_std_encode_json_number_v1(float_input);
    assert_eq!(stringify_runtime_json(float), "1.25");

    let non_finite_input = unsafe { reml_box_float(f64::INFINITY) };
    assert!(super::super::reml_std_encode_json_number_v1(non_finite_input).is_null());
    assert!(super::super::reml_std_encode_json_bool_v1(string_input).is_null());
    assert!(super::super::reml_std_encode_json_string_v1(int_input).is_null());

    unsafe {
        crate::dec_ref(non_finite_input);
        crate::dec_ref(float);
        crate::dec_ref(float_input);
        crate::dec_ref(integer);
        crate::dec_ref(int_input);
        crate::dec_ref(boolean);
        crate::dec_ref(bool_input);
        crate::dec_ref(string);
        crate::dec_ref(string_input);
        crate::dec_ref(null);
    }
}

pub(super) fn encode_json_collections_clone_children_and_stabilize_object_order() {
    let first_input = boxed_string_value("first");
    let first = super::super::reml_std_encode_json_string_v1(first_input);
    let second_input = unsafe { reml_box_i64(2) };
    let second = super::super::reml_std_encode_json_number_v1(second_input);
    let mut array_fields = [first, second];
    let array_input =
        unsafe { reml_array_from(array_fields.len() as i64, array_fields.as_mut_ptr()) };
    unsafe {
        crate::dec_ref(second);
        crate::dec_ref(first);
        crate::dec_ref(second_input);
        crate::dec_ref(first_input);
    }
    let array = super::super::reml_std_encode_json_array_v1(array_input);
    unsafe { crate::dec_ref(array_input) };
    assert_eq!(stringify_runtime_json(array), r#"["first",2]"#);

    let mut object_input = unsafe { Map_u002Eempty_map() };
    let z_key = boxed_string_value("z");
    let z_input = unsafe { reml_box_i64(2) };
    let z_value = super::super::reml_std_encode_json_number_v1(z_input);
    object_input =
        unsafe { super::super::runtime_map_insert_owned_local(object_input, z_key, z_value) };
    unsafe { crate::dec_ref(z_input) };
    let a_key = boxed_string_value("a");
    let a_input = boxed_string_value("one");
    let a_value = super::super::reml_std_encode_json_string_v1(a_input);
    object_input =
        unsafe { super::super::runtime_map_insert_owned_local(object_input, a_key, a_value) };
    unsafe { crate::dec_ref(a_input) };
    let object = super::super::reml_std_encode_json_object_v1(object_input);
    unsafe { crate::dec_ref(object_input) };
    assert_eq!(stringify_runtime_json(object), r#"{"a":"one","z":2}"#);

    unsafe {
        crate::dec_ref(object);
        crate::dec_ref(array);
    }
}

pub(super) fn encode_json_collection_rejects_invalid_child_without_consuming_input() {
    let invalid_child = boxed_string_value("not-json");
    let mut fields = [invalid_child];
    let array_input = unsafe { reml_array_from(1, fields.as_mut_ptr()) };
    unsafe { crate::dec_ref(invalid_child) };

    assert!(super::super::reml_std_encode_json_array_v1(array_input).is_null());
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(array_input) },
        super::super::REML_TAG_ARRAY,
        "fail-closed conversion must leave the borrowed collection valid"
    );
    unsafe { crate::dec_ref(array_input) };
}
