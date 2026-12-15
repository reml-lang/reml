#![cfg(feature = "numeric")]

use std::ffi::c_void;

#[repr(C)]
struct RemlListNode {
    head: *mut c_void,
    tail: *mut RemlListNode,
}

unsafe extern "C" {
    fn Iter_u002Ecollect_list(iter_ptr: *mut c_void) -> *mut c_void;
    fn List_u002Eempty() -> *mut c_void;
    fn List_u002Eiter(list_ptr: *mut c_void) -> *mut c_void;
    fn List_u002Epush_back(list_ptr: *mut c_void, value_ptr: *mut c_void) -> *mut c_void;
    fn Option_u002Eis_some(value: *mut c_void) -> bool;
    fn Option_u002Eis_none(value: *mut c_void) -> bool;
    fn Result_u002Eis_ok(result_value: *mut c_void) -> bool;
    fn reml_adt_payload(value: *mut c_void) -> *mut c_void;
    fn reml_box_float(value: f64) -> *mut c_void;
    fn reml_unbox_float(value: *mut c_void) -> f64;
}

fn float_list(values: &[f64]) -> *mut c_void {
    let mut list = unsafe { List_u002Eempty() };
    for value in values {
        list = unsafe { List_u002Epush_back(list, reml_box_float(*value)) };
    }
    list
}

fn collect_float_values(iter_ptr: *mut c_void) -> Vec<f64> {
    let collected = unsafe { Iter_u002Ecollect_list(iter_ptr) };
    assert!(
        unsafe { Result_u002Eis_ok(collected) },
        "rolling_average collected result should be Ok"
    );
    let mut node = unsafe { reml_adt_payload(collected) } as *mut RemlListNode;
    let mut values = Vec::new();
    while !node.is_null() {
        values.push(unsafe { reml_unbox_float((*node).head) });
        node = unsafe { (*node).tail };
    }
    values
}

#[test]
fn std_math_z_score_facade_returns_some_for_valid_input() {
    let result = reml_runtime::std_u002Emath_u002Ez_score(50.0, 40.0, 5.0);
    assert!(
        !result.is_null(),
        "z_score valid path should return Some(Float)"
    );
    let score = unsafe { reml_unbox_float(result) };
    assert!(
        (score - 2.0).abs() < f64::EPSILON,
        "z_score valid path should preserve the current scalar result"
    );
}

#[test]
fn std_math_z_score_facade_returns_none_for_invalid_stddev() {
    let zero_stddev = reml_runtime::std_u002Emath_u002Ez_score(1.0, 0.0, 0.0);
    let negative_stddev = reml_runtime::std_u002Emath_u002Ez_score(1.0, 0.0, -10.0);
    assert!(
        zero_stddev.is_null(),
        "z_score zero stddev path should return the current None representation"
    );
    assert!(
        negative_stddev.is_null(),
        "z_score negative stddev path should return the current None representation"
    );
}

#[test]
fn std_math_z_score_facade_returns_none_for_non_finite_input() {
    let infinite_value = reml_runtime::std_u002Emath_u002Ez_score(f64::INFINITY, 0.0, 1.0);
    let nan_mean = reml_runtime::std_u002Emath_u002Ez_score(1.0, f64::NAN, 1.0);

    assert!(
        infinite_value.is_null(),
        "z_score infinite value path should return the current None representation"
    );
    assert!(
        nan_mean.is_null(),
        "z_score NaN mean path should return the current None representation"
    );
}

#[test]
fn std_math_z_score_option_helpers_follow_runtime_option_representation() {
    let ok = reml_runtime::std_u002Emath_u002Ez_score(50.0, 40.0, 5.0);
    let invalid_stddev = reml_runtime::std_u002Emath_u002Ez_score(1.0, 0.0, -10.0);
    let invalid_non_finite = reml_runtime::std_u002Emath_u002Ez_score(f64::INFINITY, 0.0, 1.0);

    assert!(unsafe { Option_u002Eis_some(ok) });
    assert!(!unsafe { Option_u002Eis_none(ok) });
    assert!(!unsafe { Option_u002Eis_some(invalid_stddev) });
    assert!(unsafe { Option_u002Eis_none(invalid_stddev) });
    assert!(!unsafe { Option_u002Eis_some(invalid_non_finite) });
    assert!(unsafe { Option_u002Eis_none(invalid_non_finite) });
}

#[test]
fn std_math_rolling_average_facade_collects_expected_values() {
    let samples = float_list(&[1.0, 2.0, 3.0, 4.0]);
    let iter = unsafe { List_u002Eiter(samples) };
    let averaged = reml_runtime::std_u002Emath_u002Erolling_average(3, iter);
    let values = collect_float_values(averaged);
    assert_eq!(values.len(), 2, "window=3 should produce two values");
    assert!((values[0] - 2.0).abs() < f64::EPSILON);
    assert!((values[1] - 3.0).abs() < f64::EPSILON);
}

#[test]
fn std_math_rolling_average_facade_returns_empty_iter_for_zero_window() {
    let samples = float_list(&[1.0, 2.0, 3.0, 4.0]);
    let iter = unsafe { List_u002Eiter(samples) };
    let averaged = reml_runtime::std_u002Emath_u002Erolling_average(0, iter);
    let values = collect_float_values(averaged);
    assert!(
        values.is_empty(),
        "window=0 should return the current empty iter"
    );
}
