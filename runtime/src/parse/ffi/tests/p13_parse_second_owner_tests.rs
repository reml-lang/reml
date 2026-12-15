use std::ffi::c_void;

use super::{
    box_string_from_str, dec_ref, field_ptr, i64_from_value, input_position_from_value, make_span,
    reml_box_bool, reml_box_i64, reml_closure_new, reml_parse_location_map,
    reml_parse_location_merge, reml_record_from, reml_source_metadata_register_record,
    string_from_value,
};

unsafe extern "C" fn increment(
    _environment: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    assert_eq!(argc, 1);
    let input = unsafe { *argv };
    unsafe { reml_box_i64(i64_from_value(input).expect("integer callback input") + 1) }
}

fn make_located(value: *mut c_void) -> *mut c_void {
    let span = make_span(2, 1, 3, 4, 1, 5);
    let synthetic = unsafe { reml_box_bool(0) };
    let mut fields = [span, synthetic, value];
    let item = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    const SCHEMA: &[u8] = b"span\x1fsynthetic\x1fvalue";
    unsafe {
        reml_source_metadata_register_record(item, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        dec_ref(span);
        dec_ref(synthetic);
    }
    item
}

#[test]
fn input_position_decoder_rejects_negative_coordinates() {
    let byte = unsafe { reml_box_i64(-1) };
    let column = unsafe { reml_box_i64(1) };
    let line = unsafe { reml_box_i64(1) };
    let mut fields = [byte, column, line];
    let position = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(byte);
        dec_ref(column);
        dec_ref(line);
    }

    assert!(input_position_from_value(position).is_none());
    unsafe { dec_ref(position) };
}

#[test]
fn location_map_validates_carrier_and_callback_and_owns_nested_value() {
    let value = unsafe { reml_box_i64(41) };
    let item = make_located(value);
    unsafe { dec_ref(value) };
    let callback = unsafe { reml_closure_new(std::ptr::null_mut(), increment as *mut c_void) };

    let mapped = reml_parse_location_map(item, callback);
    assert!(!mapped.is_null());
    assert_eq!(i64_from_value(field_ptr(mapped, 2)), Some(42));
    unsafe {
        dec_ref(item);
        dec_ref(callback);
    }
    assert_eq!(i64_from_value(field_ptr(mapped, 2)), Some(42));
    unsafe { dec_ref(mapped) };

    let not_callback = unsafe { reml_box_i64(1) };
    let value = unsafe { reml_box_i64(2) };
    let item = make_located(value);
    unsafe { dec_ref(value) };
    assert!(reml_parse_location_map(item, not_callback).is_null());
    unsafe {
        dec_ref(item);
        dec_ref(not_callback);
    }

    let mut malformed_fields = [std::ptr::null_mut()];
    let malformed = unsafe { reml_record_from(1, malformed_fields.as_mut_ptr()) };
    let callback = unsafe { reml_closure_new(std::ptr::null_mut(), increment as *mut c_void) };
    assert!(reml_parse_location_map(malformed, callback).is_null());
    unsafe {
        dec_ref(malformed);
        dec_ref(callback);
    }
}

#[test]
fn located_merge_borrows_inputs_and_independently_owns_nested_values() {
    let original_span = make_span(2, 1, 3, 4, 1, 5);
    let synthetic = unsafe { reml_box_bool(0) };
    let value = box_string_from_str("owned-value").ptr();
    let mut fields = [original_span, synthetic, value];
    let item = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    const SCHEMA: &[u8] = b"span\x1fsynthetic\x1fvalue";
    unsafe {
        reml_source_metadata_register_record(item, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        dec_ref(original_span);
        dec_ref(synthetic);
        dec_ref(value);
    }
    let other_span = make_span(1, 1, 2, 6, 1, 7);
    let merged = reml_parse_location_merge(item, other_span);
    assert!(!merged.is_null());

    unsafe {
        dec_ref(item);
        dec_ref(other_span);
    }
    assert_eq!(
        string_from_value(field_ptr(merged, 2)),
        Some("owned-value".into())
    );
    let merged_span = field_ptr(merged, 0);
    let start = field_ptr(merged_span, 1);
    let end = field_ptr(merged_span, 0);
    assert_eq!(i64_from_value(field_ptr(start, 0)), Some(1));
    assert_eq!(i64_from_value(field_ptr(end, 0)), Some(6));
    unsafe { dec_ref(merged) };
}

#[test]
fn location_merge_rejects_null_inputs() {
    assert!(reml_parse_location_merge(std::ptr::null_mut(), std::ptr::null_mut()).is_null());

    let mut malformed_fields = [std::ptr::null_mut()];
    let malformed = unsafe { reml_record_from(1, malformed_fields.as_mut_ptr()) };
    let span = make_span(0, 1, 1, 0, 1, 1);
    assert!(reml_parse_location_merge(malformed, span).is_null());
    unsafe {
        dec_ref(malformed);
        dec_ref(span);
    }
}
