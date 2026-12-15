//! ネイティブの `Complex` レコードを共有演算へ接続する。

use reml_contracts::float_math::complex::Complex;
use std::{ffi::c_void, ptr};

use crate::native_value_access::p50_record_field;
use crate::numeric_payload_abi::numeric_record_from_owned_fields;
use crate::parse::ffi::reml_string_t;
use crate::{
    reml_adt_new, reml_box_float, reml_get_type_tag, reml_result_err_payload,
    reml_result_ok_payload, reml_unbox_float, runtime_string_to_abi, REML_TAG_FLOAT,
};

// フィールド順は `std.math.complex.Complex` の layout_index に従う。
unsafe fn from_record(record: *mut c_void) -> Option<Complex> {
    let re = p50_record_field(record, 0, 2)?;
    let im = p50_record_field(record, 1, 2)?;
    if re.is_null()
        || im.is_null()
        || reml_get_type_tag(re) != REML_TAG_FLOAT
        || reml_get_type_tag(im) != REML_TAG_FLOAT
    {
        return None;
    }
    Some(Complex::new(reml_unbox_float(re), reml_unbox_float(im)))
}

fn into_record(value: Complex) -> *mut c_void {
    unsafe {
        numeric_record_from_owned_fields([reml_box_float(value.re), reml_box_float(value.im)])
    }
}

unsafe fn binary(
    left: *mut c_void,
    right: *mut c_void,
    op: fn(Complex, Complex) -> Complex,
) -> *mut c_void {
    match (from_record(left), from_record(right)) {
        (Some(left), Some(right)) => into_record(op(left, right)),
        _ => ptr::null_mut(),
    }
}

#[no_mangle]
pub(crate) extern "C" fn reml_std_math_complex_new_v1(re: f64, im: f64) -> *mut c_void {
    into_record(Complex::new(re, im))
}

#[no_mangle]
pub(crate) extern "C" fn reml_std_math_complex_from_polar_v1(radius: f64, angle: f64) -> *mut c_void {
    into_record(Complex::from_polar(radius, angle))
}

#[no_mangle]
pub(crate) unsafe extern "C" fn reml_std_math_complex_add_v1(
    left: *mut c_void,
    right: *mut c_void,
) -> *mut c_void {
    binary(left, right, Complex::plus)
}

#[no_mangle]
pub(crate) unsafe extern "C" fn reml_std_math_complex_sub_v1(
    left: *mut c_void,
    right: *mut c_void,
) -> *mut c_void {
    binary(left, right, Complex::minus)
}

#[no_mangle]
pub(crate) unsafe extern "C" fn reml_std_math_complex_mul_v1(
    left: *mut c_void,
    right: *mut c_void,
) -> *mut c_void {
    binary(left, right, Complex::times)
}

#[no_mangle]
pub(crate) unsafe extern "C" fn reml_std_math_complex_conj_v1(value: *mut c_void) -> *mut c_void {
    from_record(value).map_or(ptr::null_mut(), |value| into_record(value.conj()))
}

#[no_mangle]
pub(crate) unsafe extern "C" fn reml_std_math_complex_abs_v1(value: *mut c_void) -> f64 {
    from_record(value).map_or(f64::NAN, Complex::abs)
}

#[no_mangle]
pub(crate) unsafe extern "C" fn reml_std_math_complex_abs_squared_v1(value: *mut c_void) -> f64 {
    from_record(value).map_or(f64::NAN, Complex::abs_squared)
}

#[no_mangle]
pub(crate) unsafe extern "C" fn reml_std_math_complex_is_finite_v1(value: *mut c_void) -> bool {
    from_record(value).is_some_and(Complex::is_finite)
}

#[no_mangle]
pub(crate) unsafe extern "C" fn reml_std_math_complex_checked_div_v1(
    left: *mut c_void,
    right: *mut c_void,
) -> *mut c_void {
    let (Some(left), Some(right)) = (from_record(left), from_record(right)) else {
        return ptr::null_mut();
    };
    match left.checked_div(right) {
        Ok(value) => reml_result_ok_payload(into_record(value)),
        Err(error) => reml_result_err_payload(reml_adt_new(error as i32, ptr::null_mut())),
    }
}

#[no_mangle]
pub(crate) unsafe extern "C" fn reml_std_math_complex_to_string_v1(
    value: *mut c_void,
) -> reml_string_t {
    let text = from_record(value).map_or_else(String::new, |value| value.to_string());
    runtime_string_to_abi(&text)
}
