//! ABI facade and contract for the math pilot.
//!
//! Existing crate-root functions provide the implementation, while
//! this module defines the exported symbols. The ABI move preserves
//! the computation, ownership, and failure envelope semantics.

use std::ffi::c_void;

use crate::abi::{
    AbiF64Result, AbiLinearModelResult, AbiOptionalF64Result, AbiOwnedHandle, AbiOwnedHandleResult,
};

#[export_name = "std_u002Emath_u002Eround_to"]
pub extern "C" fn round_to(value: f64, places: i64) -> f64 {
    crate::std_u002Emath_u002Eround_to(value, places)
}

#[export_name = "std_u002Emath_u002Etruncate_to"]
pub extern "C" fn truncate_to(value: f64, places: i64) -> f64 {
    crate::std_u002Emath_u002Etruncate_to(value, places)
}

#[export_name = "std_u002Emath_u002Eclamp"]
pub extern "C" fn clamp(value: f64, min: f64, max: f64) -> f64 {
    crate::std_u002Emath_u002Eclamp(value, min, max)
}

#[export_name = "std_u002Emath_u002Ez_score"]
pub extern "C" fn z_score(value: f64, mean: f64, stddev: f64) -> *mut c_void {
    crate::std_u002Emath_u002Ez_score(value, mean, stddev)
}

#[export_name = "std_u002Emath_u002Emean"]
pub extern "C" fn mean(values: *mut c_void) -> *mut c_void {
    crate::std_u002Emath_u002Emean(values)
}

#[export_name = "std_u002Emath_u002Evariance"]
pub extern "C" fn variance(values: *mut c_void) -> *mut c_void {
    crate::std_u002Emath_u002Evariance(values)
}

#[export_name = "std_u002Emath_u002Epercentile"]
pub extern "C" fn percentile(values: *mut c_void, percentile: f64) -> *mut c_void {
    crate::std_u002Emath_u002Epercentile(values, percentile)
}

#[export_name = "std_u002Emath_u002Erolling_average"]
pub extern "C" fn rolling_average(window: i64, values: *mut c_void) -> *mut c_void {
    crate::std_u002Emath_u002Erolling_average(window, values)
}

#[export_name = "std_u002Emath_u002Ecorrelation"]
pub extern "C" fn correlation(x: *mut c_void, y: *mut c_void) -> *mut c_void {
    crate::std_u002Emath_u002Ecorrelation(x, y)
}

#[export_name = "std_u002Emath_u002Elinear_regression"]
pub extern "C" fn linear_regression(points: *mut c_void) -> *mut c_void {
    crate::std_u002Emath_u002Elinear_regression(points)
}

#[export_name = "std_u002Emath_u002Ehistogram"]
pub extern "C" fn histogram(values: *mut c_void, buckets: *mut c_void) -> *mut c_void {
    crate::std_u002Emath_u002Ehistogram(values, buckets)
}

#[export_name = "std_u002Emath_u002Equantiles"]
pub extern "C" fn quantiles(values: *mut c_void, points: *mut c_void) -> *mut c_void {
    crate::std_u002Emath_u002Equantiles(values, points)
}

#[export_name = "reml_runtime_std_math_round_to_checked_v1"]
pub extern "C" fn round_to_checked(value: f64, places: i64) -> AbiF64Result {
    crate::reml_runtime_std_math_round_to_checked_v1(value, places)
}

#[export_name = "reml_runtime_std_math_truncate_to_checked_v1"]
pub extern "C" fn truncate_to_checked(value: f64, places: i64) -> AbiF64Result {
    crate::reml_runtime_std_math_truncate_to_checked_v1(value, places)
}

#[export_name = "reml_runtime_std_math_clamp_checked_v1"]
pub extern "C" fn clamp_checked(value: f64, min: f64, max: f64) -> AbiF64Result {
    crate::reml_runtime_std_math_clamp_checked_v1(value, min, max)
}

#[export_name = "reml_runtime_std_math_z_score_checked_v1"]
pub extern "C" fn z_score_checked(value: f64, mean: f64, stddev: f64) -> AbiOptionalF64Result {
    crate::reml_runtime_std_math_z_score_checked_v1(value, mean, stddev)
}

#[export_name = "reml_runtime_std_math_mean_checked_v1"]
pub extern "C" fn mean_checked(values: AbiOwnedHandle) -> AbiOptionalF64Result {
    crate::reml_runtime_std_math_mean_checked_v1(values)
}

#[export_name = "reml_runtime_std_math_variance_checked_v1"]
pub extern "C" fn variance_checked(values: AbiOwnedHandle) -> AbiOptionalF64Result {
    crate::reml_runtime_std_math_variance_checked_v1(values)
}

#[export_name = "reml_runtime_std_math_percentile_checked_v1"]
pub extern "C" fn percentile_checked(
    values: AbiOwnedHandle,
    percentile: f64,
) -> AbiOptionalF64Result {
    crate::reml_runtime_std_math_percentile_checked_v1(values, percentile)
}

#[export_name = "reml_runtime_std_math_rolling_average_checked_v1"]
pub extern "C" fn rolling_average_checked(
    window: i64,
    values: AbiOwnedHandle,
) -> AbiOwnedHandleResult {
    crate::reml_runtime_std_math_rolling_average_checked_v1(window, values)
}

#[export_name = "reml_runtime_std_math_correlation_checked_v1"]
pub extern "C" fn correlation_checked(x: AbiOwnedHandle, y: AbiOwnedHandle) -> AbiF64Result {
    crate::reml_runtime_std_math_correlation_checked_v1(x, y)
}

#[export_name = "reml_runtime_std_math_linear_regression_checked_v1"]
pub extern "C" fn linear_regression_checked(points: AbiOwnedHandle) -> AbiLinearModelResult {
    crate::reml_runtime_std_math_linear_regression_checked_v1(points)
}

#[export_name = "reml_runtime_std_math_histogram_checked_v1"]
pub extern "C" fn histogram_checked(
    values: AbiOwnedHandle,
    buckets: AbiOwnedHandle,
) -> AbiOwnedHandleResult {
    crate::reml_runtime_std_math_histogram_checked_v1(values, buckets)
}

#[export_name = "reml_runtime_std_math_quantiles_checked_v1"]
pub extern "C" fn quantiles_checked(
    values: AbiOwnedHandle,
    points: AbiOwnedHandle,
) -> AbiOwnedHandleResult {
    crate::reml_runtime_std_math_quantiles_checked_v1(values, points)
}

#[cfg(test)]
use super::super::GeneratedExpectedExport;

#[cfg(test)]
pub(crate) fn owns(export: &GeneratedExpectedExport) -> bool {
    export.canonical_path.starts_with("std.math.")
}

#[cfg(test)]
mod tests {
    use super::super::super::generated_expected_exports;

    #[test]
    fn math_exports_distinguish_simple_checked_operations_and_explicit_overloads() {
        let exports = generated_expected_exports();
        let math = exports
            .iter()
            .filter(|entry| entry.canonical_path.starts_with("std.math."));
        for entry in math {
            match entry.abi_kind {
                "simple" => assert!(entry.checked_symbol.is_some(), "{}", entry.canonical_path),
                "explicit" => assert!(entry.checked_symbol.is_none(), "{}", entry.canonical_path),
                other => panic!("unknown math ABI kind: {other}"),
            }
        }
    }
}
