//! Portable checked arithmetic and numeric-conversion ABI for `std.math`.

use std::ffi::c_void;

use reml_analysis_model::fixed_integer_semantics::{
    div_ceil, evaluate_in_range, evaluate_with_count, modular_mul, modular_pow, ArithmeticError,
    FixedIntegerOperator, FixedIntegerType, IntegerCountOperation,
};

#[export_name = "reml_std_math_modular_mul_u64_v1"]
pub extern "C" fn modular_mul_u64(left: u64, right: u64, modulus: u64) -> u64 {
    checked_integer_or_panic(modular_mul(left, right, modulus))
}

#[export_name = "reml_std_math_modular_pow_u64_v1"]
pub extern "C" fn modular_pow_u64(base: u64, exponent: u64, modulus: u64) -> u64 {
    checked_integer_or_panic(modular_pow(base, exponent, modulus))
}

#[export_name = "reml_std_math_div_ceil_i64_v1"]
pub extern "C" fn div_ceil_i64(left: i64, right: i64) -> i64 {
    checked_integer_or_panic(div_ceil(left, right))
}

fn checked_integer_or_panic<T: Default>(result: Result<T, ArithmeticError>) -> T {
    match result {
        Ok(value) => value,
        Err(error) => {
            unsafe extern "C" {
                fn reml_panic_raise(message: *const u8, length: i64);
            }
            let message = error.diagnostic_message();
            unsafe { reml_panic_raise(message.as_ptr(), message.len() as i64) };
            T::default()
        }
    }
}

use super::{
    reml_adt_new, reml_box_float, reml_box_i64, reml_box_u64, reml_is_ctor_tag,
    reml_result_err_payload, reml_result_ok_payload,
};

const TARGET_INT: i32 = 0;
const TARGET_UINT: i32 = 1;
const TARGET_FLOAT: i32 = 2;
const TARGET_MEMORY_SIZE: i32 = 3;
const TARGET_MEMORY_OFFSET: i32 = 4;
const TARGET_MEMORY_ADDRESS: i32 = 5;
const TARGET_C_SIZE: i32 = 6;
const TARGET_C_PTRDIFF: i32 = 7;
const ERROR_NON_FINITE: i32 = 0;
const ERROR_OUT_OF_RANGE: i32 = 1;
const ERROR_INEXACT: i32 = 2;
const DOMAIN_NON_POSITIVE_VALUE: i32 = 0;
const DOMAIN_INVALID_BASE: i32 = 1;
const DOMAIN_NON_FINITE: i32 = 2;

unsafe fn ok_int(value: i64) -> *mut c_void {
    reml_result_ok_payload(reml_box_i64(value))
}

unsafe fn ok_float(value: f64) -> *mut c_void {
    reml_result_ok_payload(reml_box_float(value))
}

unsafe fn conversion_error(tag: i32) -> *mut c_void {
    reml_result_err_payload(reml_adt_new(tag, std::ptr::null_mut()))
}

unsafe fn fixed_width_conversion(value: i128, target: FixedIntegerType) -> *mut c_void {
    let (minimum, maximum) = target.bounds().expect("checked conversion ABI integer type");
    if !(minimum..=maximum).contains(&value) {
        conversion_error(ERROR_OUT_OF_RANGE)
    } else if target.signed {
        ok_int(value as i64)
    } else {
        reml_result_ok_payload(reml_box_u64(value as u64))
    }
}

unsafe fn checked_integer_result(
    result: Result<i128, ArithmeticError>,
    signed: bool,
) -> *mut c_void {
    match result {
        Ok(value) if signed => ok_int(value as i64),
        Ok(value) => reml_result_ok_payload(reml_box_u64(value as u64)),
        Err(error) => reml_result_err_payload(reml_adt_new(error as i32, std::ptr::null_mut())),
    }
}

fn checked_integer_count(
    operation: IntegerCountOperation,
    value: u64,
    count: i64,
    is_unsigned: i32,
    width: i32,
) -> *mut c_void {
    let ty = FixedIntegerType {
        signed: is_unsigned == 0,
        bits: width.try_into().unwrap_or(0),
    };
    let value = if ty.signed {
        i128::from(value as i64)
    } else {
        i128::from(value)
    };
    let result = evaluate_with_count(operation, ty, value, i128::from(count));
    unsafe { checked_integer_result(result, ty.signed) }
}

#[export_name = "reml_std_math_checked_pow_fixed_v1"]
pub extern "C" fn checked_pow_fixed(
    value: u64,
    count: i64,
    is_unsigned: i32,
    width: i32,
) -> *mut c_void {
    checked_integer_count(
        IntegerCountOperation::Power,
        value,
        count,
        is_unsigned,
        width,
    )
}

#[export_name = "reml_std_math_checked_shl_fixed_v1"]
pub extern "C" fn checked_shl_fixed(
    value: u64,
    count: i64,
    is_unsigned: i32,
    width: i32,
) -> *mut c_void {
    checked_integer_count(
        IntegerCountOperation::ShiftLeft,
        value,
        count,
        is_unsigned,
        width,
    )
}

#[export_name = "reml_std_math_checked_shr_fixed_v1"]
pub extern "C" fn checked_shr_fixed(
    value: u64,
    count: i64,
    is_unsigned: i32,
    width: i32,
) -> *mut c_void {
    checked_integer_count(
        IntegerCountOperation::ShiftRight,
        value,
        count,
        is_unsigned,
        width,
    )
}

fn fits_unsigned_width(value: u64, bits: u32) -> bool {
    bits >= 64 || value < (1_u64 << bits)
}

fn fits_signed_width(value: i64, bits: u32) -> bool {
    bits >= 64 || {
        let upper = (1_i64 << (bits - 1)) - 1;
        let lower = -(1_i64 << (bits - 1));
        (lower..=upper).contains(&value)
    }
}

fn fits_unsigned_pointer_width(value: u64) -> bool {
    fits_unsigned_width(value, usize::BITS)
}

fn fits_signed_pointer_width(value: i64) -> bool {
    fits_signed_width(value, usize::BITS)
}

unsafe fn domain_error(tag: i32) -> *mut c_void {
    reml_result_err_payload(reml_adt_new(tag, std::ptr::null_mut()))
}

#[export_name = "reml_std_math_abs_i64_v1"]
pub extern "C" fn abs_i64(value: i64) -> i64 {
    checked_integer_or_panic(value.checked_abs().ok_or(ArithmeticError::Overflow))
}

#[export_name = "reml_std_math_abs_f64_v1"]
pub extern "C" fn abs_f64(value: f64) -> f64 {
    value.abs()
}

#[export_name = "reml_std_math_is_finite_f64_v1"]
pub extern "C" fn is_finite_f64(value: f64) -> bool {
    value.is_finite()
}

fn checked_integers(
    operator: FixedIntegerOperator,
    signed: bool,
    bits: u16,
    left: i128,
    right: i128,
) -> *mut c_void {
    let result = evaluate_in_range(operator, FixedIntegerType { signed, bits }, left, right);
    unsafe { checked_integer_result(result, signed) }
}

macro_rules! checked_integer_operation {
    ($signed:ident, $unsigned:ident, $fixed:ident, $symbol:literal, $operator:ident) => {
        #[export_name = concat!("reml_std_math_checked_", $symbol, "_i64_v1")]
        pub extern "C" fn $signed(left: i64, right: i64) -> *mut c_void {
            checked_integers(
                FixedIntegerOperator::$operator,
                true,
                64,
                left.into(),
                right.into(),
            )
        }

        #[export_name = concat!("reml_std_math_checked_", $symbol, "_u64_v1")]
        pub extern "C" fn $unsigned(left: u64, right: u64) -> *mut c_void {
            checked_integers(
                FixedIntegerOperator::$operator,
                false,
                64,
                left.into(),
                right.into(),
            )
        }
        /// The caller widens the operands according to their declared signedness.
        #[export_name = concat!("reml_std_math_checked_", $symbol, "_fixed_v1")]
        pub extern "C" fn $fixed(left: u64, right: u64, unsigned: i32, width: i32) -> *mut c_void {
            let Ok(bits) = u16::try_from(width) else {
                return unsafe { checked_integer_result(Err(ArithmeticError::Overflow), false) };
            };
            let signed = unsigned == 0;
            let widen = |value: u64| {
                if signed {
                    i128::from(value as i64)
                } else {
                    i128::from(value)
                }
            };
            checked_integers(
                FixedIntegerOperator::$operator,
                signed,
                bits,
                widen(left),
                widen(right),
            )
        }
    };
}

checked_integer_operation!(
    checked_add_i64,
    checked_add_u64,
    checked_add_fixed,
    "add",
    Add
);
checked_integer_operation!(
    checked_sub_i64,
    checked_sub_u64,
    checked_sub_fixed,
    "sub",
    Subtract
);
checked_integer_operation!(
    checked_mul_i64,
    checked_mul_u64,
    checked_mul_fixed,
    "mul",
    Multiply
);
checked_integer_operation!(
    checked_div_i64,
    checked_div_u64,
    checked_div_fixed,
    "div",
    Divide
);

#[export_name = "reml_std_math_checked_clamp_v1"]
pub extern "C" fn checked_clamp(value: f64, lower: f64, upper: f64) -> *mut c_void {
    unsafe {
        match reml_contracts::float_math::checked_clamp(value, lower, upper) {
            Ok(value) => ok_float(value),
            Err(error) => reml_result_err_payload(reml_adt_new(error as i32, std::ptr::null_mut())),
        }
    }
}

#[export_name = "reml_std_math_try_from_i64_v1"]
pub extern "C" fn try_from_i64(value: i64, target: i32) -> *mut c_void {
    unsafe {
        if let Some(target) = FixedIntegerType::from_conversion_abi_tag(target) {
            return fixed_width_conversion(value.into(), target);
        }
        match target {
            TARGET_INT => ok_int(value),
            TARGET_UINT if value >= 0 => ok_int(value),
            TARGET_UINT => conversion_error(ERROR_OUT_OF_RANGE),
            TARGET_FLOAT if (value as f64) as i128 == value as i128 => ok_float(value as f64),
            TARGET_FLOAT => conversion_error(ERROR_INEXACT),
            TARGET_MEMORY_SIZE | TARGET_MEMORY_ADDRESS | TARGET_C_SIZE
                if value >= 0 && fits_unsigned_pointer_width(value as u64) =>
            {
                ok_int(value)
            }
            TARGET_MEMORY_OFFSET | TARGET_C_PTRDIFF if fits_signed_pointer_width(value) => {
                ok_int(value)
            }
            TARGET_MEMORY_SIZE
            | TARGET_MEMORY_OFFSET
            | TARGET_MEMORY_ADDRESS
            | TARGET_C_SIZE
            | TARGET_C_PTRDIFF => conversion_error(ERROR_OUT_OF_RANGE),
            _ => conversion_error(ERROR_OUT_OF_RANGE),
        }
    }
}

#[export_name = "reml_std_math_try_from_u64_v1"]
pub extern "C" fn try_from_u64(value: u64, target: i32) -> *mut c_void {
    unsafe {
        if let Some(target) = FixedIntegerType::from_conversion_abi_tag(target) {
            return fixed_width_conversion(value.into(), target);
        }
        match target {
            TARGET_UINT => ok_int(value as i64),
            TARGET_INT if value <= i64::MAX as u64 => ok_int(value as i64),
            TARGET_INT => conversion_error(ERROR_OUT_OF_RANGE),
            TARGET_FLOAT if (value as f64) as u128 == value as u128 => ok_float(value as f64),
            TARGET_FLOAT => conversion_error(ERROR_INEXACT),
            TARGET_MEMORY_SIZE | TARGET_MEMORY_ADDRESS | TARGET_C_SIZE
                if fits_unsigned_pointer_width(value) =>
            {
                ok_int(value as i64)
            }
            TARGET_MEMORY_OFFSET | TARGET_C_PTRDIFF if value <= isize::MAX as u64 => {
                ok_int(value as i64)
            }
            TARGET_MEMORY_SIZE
            | TARGET_MEMORY_OFFSET
            | TARGET_MEMORY_ADDRESS
            | TARGET_C_SIZE
            | TARGET_C_PTRDIFF => conversion_error(ERROR_OUT_OF_RANGE),
            _ => conversion_error(ERROR_OUT_OF_RANGE),
        }
    }
}

#[export_name = "reml_std_math_try_from_f64_v1"]
pub extern "C" fn try_from_f64(value: f64, target: i32) -> *mut c_void {
    unsafe {
        if let Some(target) = FixedIntegerType::from_conversion_abi_tag(target) {
            if !value.is_finite() {
                return conversion_error(ERROR_NON_FINITE);
            }
            if value.fract() != 0.0 {
                return conversion_error(ERROR_INEXACT);
            }
            return fixed_width_conversion(value as i128, target);
        }
        match target {
            TARGET_FLOAT => ok_float(value),
            _ if !value.is_finite() => conversion_error(ERROR_NON_FINITE),
            TARGET_INT if value.fract() != 0.0 => conversion_error(ERROR_INEXACT),
            TARGET_INT if value >= i64::MIN as f64 && value < 9_223_372_036_854_775_808.0 => {
                ok_int(value as i64)
            }
            TARGET_INT => conversion_error(ERROR_OUT_OF_RANGE),
            TARGET_UINT if value.fract() != 0.0 => conversion_error(ERROR_INEXACT),
            TARGET_UINT if (0.0..18_446_744_073_709_551_616.0).contains(&value) => {
                ok_int((value as u64) as i64)
            }
            TARGET_UINT => conversion_error(ERROR_OUT_OF_RANGE),
            _ => conversion_error(ERROR_OUT_OF_RANGE),
        }
    }
}

fn nearest_even(value: f64) -> f64 {
    let floor = value.floor();
    let fraction = value - floor;
    if fraction < 0.5 {
        floor
    } else if fraction > 0.5 {
        floor + 1.0
    } else if floor % 2.0 == 0.0 {
        floor
    } else {
        floor + 1.0
    }
}

#[export_name = "reml_std_math_round_into_f64_v1"]
pub extern "C" fn round_into_f64(value: f64, mode: *mut c_void, target: i32) -> *mut c_void {
    if !value.is_finite() {
        return unsafe { conversion_error(ERROR_NON_FINITE) };
    }
    let rounded = unsafe {
        if reml_is_ctor_tag(mode, 0) {
            nearest_even(value)
        } else if reml_is_ctor_tag(mode, 1) {
            value.round()
        } else if reml_is_ctor_tag(mode, 2) {
            value.trunc()
        } else if reml_is_ctor_tag(mode, 3) {
            value.floor()
        } else if reml_is_ctor_tag(mode, 4) {
            value.ceil()
        } else {
            return conversion_error(ERROR_OUT_OF_RANGE);
        }
    };
    try_from_f64(rounded, target)
}

#[export_name = "reml_std_math_cos_f64_v1"]
pub extern "C" fn cos_f64(value: f64) -> f64 {
    reml_contracts::float_math::cos(value)
}

#[export_name = "reml_std_math_exp_f64_v1"]
pub extern "C" fn exp_f64(value: f64) -> f64 {
    value.exp()
}

#[export_name = "reml_std_math_log_f64_v1"]
pub extern "C" fn log_f64(value: f64, base: f64) -> *mut c_void {
    unsafe {
        if value.is_nan() || !base.is_finite() {
            domain_error(DOMAIN_NON_FINITE)
        } else if value <= 0.0 {
            domain_error(DOMAIN_NON_POSITIVE_VALUE)
        } else if base <= 0.0 || base == 1.0 {
            domain_error(DOMAIN_INVALID_BASE)
        } else {
            ok_float(value.log(base))
        }
    }
}

macro_rules! ordered_integer_operation {
    ($signed:ident, $unsigned:ident, $method:ident) => {
        #[export_name = concat!("reml_std_math_", stringify!($method), "_i64_v1")]
        pub extern "C" fn $signed(left: i64, right: i64) -> i64 {
            left.$method(right)
        }

        #[export_name = concat!("reml_std_math_", stringify!($method), "_u64_v1")]
        pub extern "C" fn $unsigned(left: u64, right: u64) -> u64 {
            left.$method(right)
        }
    };
}

ordered_integer_operation!(max_i64, max_u64, max);
ordered_integer_operation!(min_i64, min_u64, min);

#[export_name = "reml_std_math_max_f64_v1"]
pub extern "C" fn max_f64(left: f64, right: f64) -> f64 {
    if left.total_cmp(&right).is_lt() {
        right
    } else {
        left
    }
}

#[export_name = "reml_std_math_min_f64_v1"]
pub extern "C" fn min_f64(left: f64, right: f64) -> f64 {
    if left.total_cmp(&right).is_gt() {
        right
    } else {
        left
    }
}

#[export_name = "reml_std_math_pow_i64_v1"]
pub extern "C" fn pow_i64(base: i64, exponent: i64) -> i64 {
    let exponent =
        u32::try_from(exponent).expect("std.math.pow: integer exponent must be in 0..=u32::MAX");
    base.checked_pow(exponent)
        .expect("std.math.pow: signed integer overflow")
}

#[export_name = "reml_std_math_pow_u64_v1"]
pub extern "C" fn pow_u64(base: u64, exponent: u64) -> u64 {
    let exponent = u32::try_from(exponent).expect("std.math.pow: integer exponent must fit u32");
    base.checked_pow(exponent)
        .expect("std.math.pow: unsigned integer overflow")
}

#[export_name = "reml_std_math_pow_f64_v1"]
pub extern "C" fn pow_f64(base: f64, exponent: f64) -> f64 {
    base.powf(exponent)
}

macro_rules! saturating_integer_operation {
    ($signed:ident, $unsigned:ident, $method:ident) => {
        #[export_name = concat!("reml_std_math_", stringify!($method), "_i64_v1")]
        pub extern "C" fn $signed(left: i64, right: i64) -> i64 {
            left.$method(right)
        }

        #[export_name = concat!("reml_std_math_", stringify!($method), "_u64_v1")]
        pub extern "C" fn $unsigned(left: u64, right: u64) -> u64 {
            left.$method(right)
        }
    };
}

saturating_integer_operation!(saturating_add_i64, saturating_add_u64, saturating_add);
saturating_integer_operation!(saturating_sub_i64, saturating_sub_u64, saturating_sub);

unsafe fn ordering(tag: i32) -> *mut c_void {
    reml_adt_new(tag, std::ptr::null_mut())
}

#[export_name = "reml_std_math_sign_i64_v1"]
pub extern "C" fn sign_i64(value: i64) -> *mut c_void {
    unsafe {
        ordering(if value < 0 {
            0
        } else if value == 0 {
            1
        } else {
            2
        })
    }
}

#[export_name = "reml_std_math_sign_f64_v1"]
pub extern "C" fn sign_f64(value: f64) -> *mut c_void {
    unsafe {
        ordering(match value.total_cmp(&0.0) {
            std::cmp::Ordering::Less => 0,
            std::cmp::Ordering::Equal => 1,
            std::cmp::Ordering::Greater => 2,
        })
    }
}

#[export_name = "reml_std_math_sin_f64_v1"]
pub extern "C" fn sin_f64(value: f64) -> f64 {
    reml_contracts::float_math::sin(value)
}

#[export_name = "reml_std_math_sqrt_f64_v1"]
pub extern "C" fn sqrt_f64(value: f64) -> *mut c_void {
    use reml_contracts::float_math::{checked_sqrt, SqrtError};
    unsafe {
        match checked_sqrt(value) {
            Ok(root) => ok_float(root),
            Err(SqrtError::NonPositiveValue) => domain_error(DOMAIN_NON_POSITIVE_VALUE),
            Err(SqrtError::NonFinite) => domain_error(DOMAIN_NON_FINITE),
        }
    }
}

#[export_name = "reml_std_math_tan_f64_v1"]
pub extern "C" fn tan_f64(value: f64) -> f64 {
    value.tan()
}

#[export_name = "reml_std_math_wrapping_add_i64_v1"]
pub extern "C" fn wrapping_add_i64(left: i64, right: i64) -> i64 {
    left.wrapping_add(right)
}

#[export_name = "reml_std_math_wrapping_add_u64_v1"]
pub extern "C" fn wrapping_add_u64(left: u64, right: u64) -> u64 {
    left.wrapping_add(right)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{dec_ref, reml_adt_payload, reml_unbox_float, reml_unbox_i64};

    unsafe fn ok_i64(result: *mut c_void) -> i64 {
        assert!(reml_is_ctor_tag(result, 0));
        let value = reml_unbox_i64(reml_adt_payload(result));
        dec_ref(result);
        value
    }

    #[test]
    fn checked_integer_operations_enforce_boundaries() {
        unsafe {
            assert_eq!(ok_i64(checked_add_i64(20, 22)), 42);
            assert_eq!(ok_i64(checked_sub_i64(45, 3)), 42);
            assert_eq!(ok_i64(checked_mul_i64(6, 7)), 42);
            assert_eq!(ok_i64(checked_div_i64(-85, 2)), -42);
            assert_eq!(ok_i64(checked_add_fixed((-2_i64) as u64, 44, 0, 8)), 42);
            for (result, error) in [
                (checked_add_i64(i64::MAX, 1), ArithmeticError::Overflow),
                (checked_mul_i64(i64::MAX, 2), ArithmeticError::Overflow),
                (checked_sub_u64(0, 1), ArithmeticError::Overflow),
                (checked_div_i64(i64::MIN, -1), ArithmeticError::Overflow),
                (checked_add_fixed(127, 1, 0, 8), ArithmeticError::Overflow),
                (checked_add_fixed(255, 1, 1, 8), ArithmeticError::Overflow),
                (checked_div_i64(1, 0), ArithmeticError::DivisionByZero),
                (checked_div_u64(1, 0), ArithmeticError::DivisionByZero),
            ] {
                assert!(reml_is_ctor_tag(result, 1));
                assert!(reml_is_ctor_tag(reml_adt_payload(result), error as i32));
                dec_ref(result);
            }
            let full_width = checked_add_u64(u64::MAX, 0);
            assert!(crate::reml_boxed_int_is_unsigned(reml_adt_payload(
                full_width
            )));
            assert_eq!(ok_i64(full_width) as u64, u64::MAX);
        }
    }

    #[test]
    fn checked_conversions_handle_float_special_values() {
        unsafe {
            assert_eq!(ok_i64(try_from_f64(42.0, TARGET_INT)), 42);
            let inexact = try_from_f64(1.5, TARGET_INT);
            assert!(reml_is_ctor_tag(reml_adt_payload(inexact), ERROR_INEXACT));
            dec_ref(inexact);
            let non_finite = try_from_f64(f64::NAN, TARGET_UINT);
            assert!(reml_is_ctor_tag(
                reml_adt_payload(non_finite),
                ERROR_NON_FINITE
            ));
            dec_ref(non_finite);
            let identity = try_from_f64(-0.0, TARGET_FLOAT);
            assert!(reml_unbox_float(reml_adt_payload(identity)).is_sign_negative());
            dec_ref(identity);
            assert_eq!(abs_f64(-0.0).to_bits(), 0.0f64.to_bits());
            assert_eq!(cos_f64(-0.0), 1.0);
            assert!(cos_f64(f64::INFINITY).is_nan());
        }
    }

    #[test]
    fn platform_role_conversion_avoids_truncation_and_wrap_on_32_and_64_bit() {
        assert!(fits_unsigned_width(u32::MAX as u64, 32));
        assert!(!fits_unsigned_width(u32::MAX as u64 + 1, 32));
        assert!(fits_unsigned_width(u64::MAX, 64));
        assert!(fits_signed_width(i32::MIN as i64, 32));
        assert!(fits_signed_width(i32::MAX as i64, 32));
        assert!(!fits_signed_width(i32::MAX as i64 + 1, 32));
        assert!(!fits_signed_width(i32::MIN as i64 - 1, 32));
        assert!(fits_signed_width(i64::MIN, 64));

        unsafe {
            assert_eq!(ok_i64(try_from_i64(42, TARGET_MEMORY_SIZE)), 42);
            assert_eq!(ok_i64(try_from_i64(-42, TARGET_MEMORY_OFFSET)), -42);
            assert_eq!(ok_i64(try_from_i64(42, TARGET_MEMORY_ADDRESS)), 42);
            assert_eq!(ok_i64(try_from_i64(42, TARGET_C_SIZE)), 42);
            assert_eq!(ok_i64(try_from_i64(-42, TARGET_C_PTRDIFF)), -42);

            let negative_size = try_from_i64(-1, TARGET_MEMORY_SIZE);
            assert!(reml_is_ctor_tag(negative_size, 1));
            assert!(reml_is_ctor_tag(
                reml_adt_payload(negative_size),
                ERROR_OUT_OF_RANGE
            ));
            dec_ref(negative_size);
        }
    }

    #[test]
    fn checked_conversions_enforce_ranges_and_rounding_modes() {
        unsafe {
            let negative_unsigned = try_from_i64(-1, TARGET_UINT);
            assert!(reml_is_ctor_tag(
                reml_adt_payload(negative_unsigned),
                ERROR_OUT_OF_RANGE
            ));
            dec_ref(negative_unsigned);

            let imprecise_float = try_from_i64(9_007_199_254_740_993, TARGET_FLOAT);
            assert!(reml_is_ctor_tag(
                reml_adt_payload(imprecise_float),
                ERROR_INEXACT
            ));
            dec_ref(imprecise_float);

            let cases = [
                (0, 2.5, 2),
                (1, 2.5, 3),
                (2, -2.9, -2),
                (3, -2.1, -3),
                (4, -2.9, -2),
            ];
            for (mode_tag, value, expected) in cases {
                let mode = reml_adt_new(mode_tag, std::ptr::null_mut());
                assert_eq!(ok_i64(round_into_f64(value, mode, TARGET_INT)), expected);
                dec_ref(mode);
            }

            let non_finite_mode = reml_adt_new(0, std::ptr::null_mut());
            let non_finite = round_into_f64(f64::INFINITY, non_finite_mode, TARGET_INT);
            assert!(reml_is_ctor_tag(
                reml_adt_payload(non_finite),
                ERROR_NON_FINITE
            ));
            dec_ref(non_finite);
            dec_ref(non_finite_mode);
        }
    }

    #[test]
    fn exp_log_and_pow_enforce_domains_and_special_values() {
        unsafe {
            assert_eq!(exp_f64(f64::NEG_INFINITY), 0.0);
            assert_eq!(exp_f64(f64::INFINITY), f64::INFINITY);
            assert!(exp_f64(f64::NAN).is_nan());
            let log = log_f64(8.0, 2.0);
            assert_eq!(reml_unbox_float(reml_adt_payload(log)), 3.0);
            dec_ref(log);
            for (value, base, tag) in [
                (0.0, 2.0, DOMAIN_NON_POSITIVE_VALUE),
                (2.0, 1.0, DOMAIN_INVALID_BASE),
                (f64::NAN, 2.0, DOMAIN_NON_FINITE),
                (2.0, f64::INFINITY, DOMAIN_NON_FINITE),
            ] {
                let result = log_f64(value, base);
                assert!(reml_is_ctor_tag(result, 1));
                assert!(reml_is_ctor_tag(reml_adt_payload(result), tag));
                dec_ref(result);
            }
            assert_eq!(pow_i64(-2, 3), -8);
            assert_eq!(pow_u64(2, 10), 1024);
            assert_eq!(pow_f64(9.0, 0.5), 3.0);
        }
    }

    #[test]
    fn total_order_preserves_sign_and_integer_operations_saturate_at_bounds() {
        unsafe {
            assert_eq!(max_i64(-2, 3), 3);
            assert_eq!(min_u64(2, 3), 2);
            assert_eq!(min_f64(-0.0, 0.0).to_bits(), (-0.0f64).to_bits());
            assert_eq!(max_f64(-0.0, 0.0).to_bits(), 0.0f64.to_bits());
            assert_eq!(saturating_add_i64(i64::MAX, 1), i64::MAX);
            assert_eq!(saturating_sub_i64(i64::MIN, 1), i64::MIN);
            assert_eq!(saturating_sub_u64(0, 1), 0);
            for (value, tag) in [(-1.0, 0), (-0.0, 0), (0.0, 1), (1.0, 2)] {
                let result = sign_f64(value);
                assert!(reml_is_ctor_tag(result, tag));
                dec_ref(result);
            }
            let negative_nan = sign_f64(f64::from_bits(0xfff8_0000_0000_0001));
            assert!(reml_is_ctor_tag(negative_nan, 0));
            dec_ref(negative_nan);
            let positive_nan = sign_f64(f64::NAN);
            assert!(reml_is_ctor_tag(positive_nan, 2));
            dec_ref(positive_nan);
        }
    }

    #[test]
    fn trig_sqrt_and_wrapping_operations_preserve_boundaries() {
        unsafe {
            assert_eq!(sin_f64(-0.0).to_bits(), (-0.0f64).to_bits());
            assert_eq!(tan_f64(-0.0).to_bits(), (-0.0f64).to_bits());
            assert!(sin_f64(f64::INFINITY).is_nan());
            assert!(tan_f64(f64::NEG_INFINITY).is_nan());

            let negative_zero = sqrt_f64(-0.0);
            assert!(reml_unbox_float(reml_adt_payload(negative_zero)).is_sign_negative());
            dec_ref(negative_zero);
            let infinity = sqrt_f64(f64::INFINITY);
            assert_eq!(reml_unbox_float(reml_adt_payload(infinity)), f64::INFINITY);
            dec_ref(infinity);
            for (value, tag) in [
                (-1.0, DOMAIN_NON_POSITIVE_VALUE),
                (f64::NEG_INFINITY, DOMAIN_NON_POSITIVE_VALUE),
                (f64::NAN, DOMAIN_NON_FINITE),
            ] {
                let result = sqrt_f64(value);
                assert!(reml_is_ctor_tag(result, 1));
                assert!(reml_is_ctor_tag(reml_adt_payload(result), tag));
                dec_ref(result);
            }

            assert_eq!(wrapping_add_i64(i64::MAX, 1), i64::MIN);
            assert_eq!(wrapping_add_i64(i64::MIN, -1), i64::MAX);
            assert_eq!(wrapping_add_u64(u64::MAX, 1), 0);
        }
    }
}
