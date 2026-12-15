//! Checked math panic and input validation boundaries and owned scalar, record, and variable-length results.
use super::abi;
#[cfg(feature = "numeric")]
use super::collections_iter_owner::runtime_box_checked_iter_values_owned;
#[cfg(feature = "numeric")]
use super::numeric_iter_abi::{
    checked_float_moments, checked_float_pair_values, checked_float_values,
    checked_histogram_buckets,
};
#[cfg(feature = "numeric")]
use super::numeric_payload_abi::{
    runtime_build_histogram_state_payload, runtime_build_quantile_pair_payload,
};
#[cfg(feature = "numeric")]
use super::reml_box_float;

/// Checked ABI v1 pilot for scalar numeric feature policy.
#[cfg(feature = "numeric")]
pub extern "C" fn reml_runtime_std_math_round_to_checked_v1(
    value: f64,
    places: i64,
) -> abi::AbiF64Result {
    match abi::catch_abi_unwind(|| reml_contracts::float_math::round_to(value, places.into())) {
        Ok(value) => abi::AbiF64Result::ok(value),
        Err(error) => abi::AbiF64Result::error(error),
    }
}

/// Reports a missing numeric feature in a structured error envelope.
#[cfg(not(feature = "numeric"))]
pub extern "C" fn reml_runtime_std_math_round_to_checked_v1(
    _value: f64,
    _places: i64,
) -> abi::AbiF64Result {
    abi::AbiF64Result::error(abi::AbiError::from_code(
        abi::AbiErrorCode::FeatureUnavailable,
    ))
}

/// Checked scalar ABI v1 for `std.math.truncate_to`.
#[cfg(feature = "numeric")]
pub extern "C" fn reml_runtime_std_math_truncate_to_checked_v1(
    value: f64,
    places: i64,
) -> abi::AbiF64Result {
    match abi::catch_abi_unwind(|| reml_contracts::float_math::truncate_to(value, places.into())) {
        Ok(value) => abi::AbiF64Result::ok(value),
        Err(error) => abi::AbiF64Result::error(error),
    }
}

#[cfg(not(feature = "numeric"))]
pub extern "C" fn reml_runtime_std_math_truncate_to_checked_v1(
    _value: f64,
    _places: i64,
) -> abi::AbiF64Result {
    abi::AbiF64Result::error(abi::AbiError::from_code(
        abi::AbiErrorCode::FeatureUnavailable,
    ))
}

/// Checked scalar ABI v1 for `std.math.clamp`.
#[cfg(feature = "numeric")]
pub extern "C" fn reml_runtime_std_math_clamp_checked_v1(
    value: f64,
    min: f64,
    max: f64,
) -> abi::AbiF64Result {
    match reml_contracts::float_math::checked_clamp(value, min, max) {
        Ok(value) => abi::AbiF64Result::ok(value),
        Err(_) => abi::AbiF64Result::error(abi::AbiError::from_code(
            abi::AbiErrorCode::NumericInvalidInput,
        )),
    }
}

#[cfg(not(feature = "numeric"))]
pub extern "C" fn reml_runtime_std_math_clamp_checked_v1(
    _value: f64,
    _min: f64,
    _max: f64,
) -> abi::AbiF64Result {
    abi::AbiF64Result::error(abi::AbiError::from_code(
        abi::AbiErrorCode::FeatureUnavailable,
    ))
}

/// Checked optional scalar ABI v1 for `std.math.z_score`.
#[cfg(feature = "numeric")]
pub extern "C" fn reml_runtime_std_math_z_score_checked_v1(
    value: f64,
    mean: f64,
    stddev: f64,
) -> abi::AbiOptionalF64Result {
    match abi::catch_abi_unwind(|| reml_contracts::float_math::z_score(value, mean, stddev)) {
        Ok(value) => abi::AbiOptionalF64Result::ok(value),
        Err(error) => abi::AbiOptionalF64Result::error(error),
    }
}

#[cfg(not(feature = "numeric"))]
pub extern "C" fn reml_runtime_std_math_z_score_checked_v1(
    _value: f64,
    _mean: f64,
    _stddev: f64,
) -> abi::AbiOptionalF64Result {
    abi::AbiOptionalF64Result::error(abi::AbiError::from_code(
        abi::AbiErrorCode::FeatureUnavailable,
    ))
}

/// Returns a generation-checked C ABI v1 mean.
#[cfg(feature = "numeric")]
pub extern "C" fn reml_runtime_std_math_mean_checked_v1(
    values: abi::AbiOwnedHandle,
) -> abi::AbiOptionalF64Result {
    match abi::catch_abi_unwind(|| checked_float_moments(values)) {
        Ok(Ok(moments)) => checked_moment_result(moments.mean()),
        Ok(Err(error)) | Err(error) => abi::AbiOptionalF64Result::error(error),
    }
}

#[cfg(not(feature = "numeric"))]
pub extern "C" fn reml_runtime_std_math_mean_checked_v1(
    _values: abi::AbiOwnedHandle,
) -> abi::AbiOptionalF64Result {
    abi::AbiOptionalF64Result::error(abi::AbiError::from_code(
        abi::AbiErrorCode::FeatureUnavailable,
    ))
}

/// Returns a generation-checked C ABI v1 population variance.
#[cfg(feature = "numeric")]
pub extern "C" fn reml_runtime_std_math_variance_checked_v1(
    values: abi::AbiOwnedHandle,
) -> abi::AbiOptionalF64Result {
    match abi::catch_abi_unwind(|| checked_float_moments(values)) {
        Ok(Ok(moments)) => checked_moment_result(moments.variance()),
        Ok(Err(error)) | Err(error) => abi::AbiOptionalF64Result::error(error),
    }
}

#[cfg(feature = "numeric")]
fn checked_moment_result(
    result: Result<f64, reml_contracts::float_math::MomentsError>,
) -> abi::AbiOptionalF64Result {
    use reml_contracts::float_math::MomentsError;
    match result {
        Ok(value) => abi::AbiOptionalF64Result::ok(Some(value)),
        Err(MomentsError::InsufficientData) => abi::AbiOptionalF64Result::ok(None),
        Err(_) => abi::AbiOptionalF64Result::error(abi::AbiError::from_code(
            abi::AbiErrorCode::NumericComputationFailed,
        )),
    }
}

#[cfg(not(feature = "numeric"))]
pub extern "C" fn reml_runtime_std_math_variance_checked_v1(
    _values: abi::AbiOwnedHandle,
) -> abi::AbiOptionalF64Result {
    abi::AbiOptionalF64Result::error(abi::AbiError::from_code(
        abi::AbiErrorCode::FeatureUnavailable,
    ))
}

/// Computes `std.math.percentile` from a checked iterator.
#[cfg(feature = "numeric")]
pub extern "C" fn reml_runtime_std_math_percentile_checked_v1(
    values: abi::AbiOwnedHandle,
    percentile: f64,
) -> abi::AbiOptionalF64Result {
    match abi::catch_abi_unwind(|| {
        checked_float_values(values).map(|values| {
            crate::numeric::percentile(crate::prelude::iter::Iter::from_list(values), percentile)
        })
    }) {
        Ok(Ok(value)) => abi::AbiOptionalF64Result::ok(value),
        Ok(Err(error)) | Err(error) => abi::AbiOptionalF64Result::error(error),
    }
}

#[cfg(not(feature = "numeric"))]
pub extern "C" fn reml_runtime_std_math_percentile_checked_v1(
    _values: abi::AbiOwnedHandle,
    _percentile: f64,
) -> abi::AbiOptionalF64Result {
    abi::AbiOptionalF64Result::error(abi::AbiError::from_code(
        abi::AbiErrorCode::FeatureUnavailable,
    ))
}

/// Builds a checked rolling-average iterator owner from a checked input iterator.
#[cfg(feature = "numeric")]
pub extern "C" fn reml_runtime_std_math_rolling_average_checked_v1(
    window: i64,
    values: abi::AbiOwnedHandle,
) -> abi::AbiOwnedHandleResult {
    abi::AbiOwnedHandleResult::caught(abi::catch_abi_unwind(|| {
        checked_rolling_output(window, values)
    }))
}

#[cfg(not(feature = "numeric"))]
pub extern "C" fn reml_runtime_std_math_rolling_average_checked_v1(
    _window: i64,
    _values: abi::AbiOwnedHandle,
) -> abi::AbiOwnedHandleResult {
    abi::AbiOwnedHandleResult::error(abi::AbiError::from_code(
        abi::AbiErrorCode::FeatureUnavailable,
    ))
}

/// Computes correlation from two checked iterators.
#[cfg(feature = "numeric")]
pub extern "C" fn reml_runtime_std_math_correlation_checked_v1(
    x: abi::AbiOwnedHandle,
    y: abi::AbiOwnedHandle,
) -> abi::AbiF64Result {
    match abi::catch_abi_unwind(|| checked_correlation_value(x, y)) {
        Ok(Ok(value)) => abi::AbiF64Result::ok(value),
        Ok(Err(error)) | Err(error) => abi::AbiF64Result::error(error),
    }
}

#[cfg(not(feature = "numeric"))]
pub extern "C" fn reml_runtime_std_math_correlation_checked_v1(
    _x: abi::AbiOwnedHandle,
    _y: abi::AbiOwnedHandle,
) -> abi::AbiF64Result {
    abi::AbiF64Result::error(abi::AbiError::from_code(
        abi::AbiErrorCode::FeatureUnavailable,
    ))
}

/// Returns the fixed linear regression record from an iterator of tuple records.
#[cfg(feature = "numeric")]
pub extern "C" fn reml_runtime_std_math_linear_regression_checked_v1(
    points: abi::AbiOwnedHandle,
) -> abi::AbiLinearModelResult {
    match abi::catch_abi_unwind(|| checked_linear_model(points)) {
        Ok(Ok(model)) => {
            abi::AbiLinearModelResult::ok(model.slope, model.intercept, model.r_squared)
        }
        Ok(Err(error)) | Err(error) => abi::AbiLinearModelResult::error(error),
    }
}

#[cfg(not(feature = "numeric"))]
pub extern "C" fn reml_runtime_std_math_linear_regression_checked_v1(
    _points: abi::AbiOwnedHandle,
) -> abi::AbiLinearModelResult {
    abi::AbiLinearModelResult::error(abi::AbiError::from_code(
        abi::AbiErrorCode::FeatureUnavailable,
    ))
}

/// Builds a variable-length histogram record iterator from checked float and bucket iterators.
#[cfg(feature = "numeric")]
pub extern "C" fn reml_runtime_std_math_histogram_checked_v1(
    values: abi::AbiOwnedHandle,
    buckets: abi::AbiOwnedHandle,
) -> abi::AbiOwnedHandleResult {
    abi::AbiOwnedHandleResult::caught(abi::catch_abi_unwind(|| {
        checked_histogram_output(values, buckets)
    }))
}

#[cfg(not(feature = "numeric"))]
pub extern "C" fn reml_runtime_std_math_histogram_checked_v1(
    _values: abi::AbiOwnedHandle,
    _buckets: abi::AbiOwnedHandle,
) -> abi::AbiOwnedHandleResult {
    abi::AbiOwnedHandleResult::error(abi::AbiError::from_code(
        abi::AbiErrorCode::FeatureUnavailable,
    ))
}

/// Builds a variable-length quantile tuple iterator from two checked float iterators.
#[cfg(feature = "numeric")]
pub extern "C" fn reml_runtime_std_math_quantiles_checked_v1(
    values: abi::AbiOwnedHandle,
    points: abi::AbiOwnedHandle,
) -> abi::AbiOwnedHandleResult {
    abi::AbiOwnedHandleResult::caught(abi::catch_abi_unwind(|| {
        checked_quantile_output(values, points)
    }))
}

#[cfg(not(feature = "numeric"))]
pub extern "C" fn reml_runtime_std_math_quantiles_checked_v1(
    _values: abi::AbiOwnedHandle,
    _points: abi::AbiOwnedHandle,
) -> abi::AbiOwnedHandleResult {
    abi::AbiOwnedHandleResult::error(abi::AbiError::from_code(
        abi::AbiErrorCode::FeatureUnavailable,
    ))
}

#[cfg(feature = "numeric")]
fn checked_rolling_output(
    window: i64,
    values: abi::AbiOwnedHandle,
) -> Result<abi::AbiOwnedHandle, abi::AbiError> {
    let window = usize::try_from(window)
        .map_err(|_| abi::AbiError::from_code(abi::AbiErrorCode::NumericInvalidInput))?;
    let values = checked_float_values(values)?;
    let iter =
        crate::numeric::rolling_average(window, crate::prelude::iter::Iter::from_list(values));
    let mut output = Vec::new();
    while let Some(value) = iter.next() {
        output.push(unsafe { reml_box_float(value) });
    }
    Ok(runtime_box_checked_iter_values_owned(output))
}

#[cfg(feature = "numeric")]
fn checked_histogram_output(
    values: abi::AbiOwnedHandle,
    buckets: abi::AbiOwnedHandle,
) -> Result<abi::AbiOwnedHandle, abi::AbiError> {
    let values = checked_float_values(values)?;
    let buckets = checked_histogram_buckets(buckets)?;
    let states = crate::numeric::histogram(
        crate::prelude::iter::Iter::from_list(values),
        crate::prelude::collectors::List::from_vec(buckets),
    )
    .map_err(|_| abi::AbiError::from_code(abi::AbiErrorCode::NumericComputationFailed))?;
    let output = states
        .iter()
        .map(|state| unsafe { runtime_build_histogram_state_payload(&state) })
        .collect::<Vec<_>>();
    Ok(runtime_box_checked_iter_values_owned(output))
}

#[cfg(feature = "numeric")]
fn checked_quantile_output(
    values: abi::AbiOwnedHandle,
    points: abi::AbiOwnedHandle,
) -> Result<abi::AbiOwnedHandle, abi::AbiError> {
    let values = checked_float_values(values)?;
    let points = checked_float_values(points)?;
    let entries = crate::numeric::statistics::quantiles_as_float_entries(
        crate::prelude::iter::Iter::from_list(values),
        crate::prelude::collectors::List::from_vec(points),
    )
    .map_err(|_| abi::AbiError::from_code(abi::AbiErrorCode::NumericComputationFailed))?;
    let output = entries
        .iter()
        .map(|(point, value)| unsafe { runtime_build_quantile_pair_payload(point, value) })
        .collect::<Vec<_>>();
    Ok(runtime_box_checked_iter_values_owned(output))
}

#[cfg(feature = "numeric")]
fn checked_correlation_value(
    x: abi::AbiOwnedHandle,
    y: abi::AbiOwnedHandle,
) -> Result<f64, abi::AbiError> {
    let x = checked_float_values(x)?;
    let y = checked_float_values(y)?;
    crate::numeric::correlation(
        crate::prelude::iter::Iter::from_list(x),
        crate::prelude::iter::Iter::from_list(y),
    )
    .map_err(|_| abi::AbiError::from_code(abi::AbiErrorCode::NumericComputationFailed))
}

#[cfg(feature = "numeric")]
fn checked_linear_model(
    points: abi::AbiOwnedHandle,
) -> Result<crate::numeric::statistics::LinearModel, abi::AbiError> {
    let points = checked_float_pair_values(points)?;
    crate::numeric::statistics::linear_regression(crate::prelude::iter::Iter::from_list(points))
        .map_err(|_| abi::AbiError::from_code(abi::AbiErrorCode::NumericComputationFailed))
}

#[cfg(test)]
mod numeric_checked_abi_tests {
    use super::{
        reml_runtime_std_math_clamp_checked_v1, reml_runtime_std_math_histogram_checked_v1,
        reml_runtime_std_math_linear_regression_checked_v1, reml_runtime_std_math_mean_checked_v1,
        reml_runtime_std_math_quantiles_checked_v1,
        reml_runtime_std_math_rolling_average_checked_v1,
        reml_runtime_std_math_round_to_checked_v1, reml_runtime_std_math_truncate_to_checked_v1,
        reml_runtime_std_math_z_score_checked_v1,
    };

    #[cfg(feature = "numeric")]
    use crate::{
        reml_runtime_collections_iter_release_v1, reml_runtime_std_math_correlation_checked_v1,
        reml_runtime_std_math_percentile_checked_v1, reml_runtime_std_math_variance_checked_v1,
    };

    #[cfg(feature = "numeric")]
    fn checked_float_iter(values: &[f64]) -> crate::abi::AbiOwnedHandle {
        let values = values
            .iter()
            .map(|value| unsafe { crate::reml_box_float(*value) })
            .collect::<Vec<_>>();
        super::runtime_box_checked_iter_values_owned(values)
    }

    #[cfg(feature = "numeric")]
    fn checked_histogram_bucket_iter(buckets: &[(&str, f64, f64)]) -> crate::abi::AbiOwnedHandle {
        let values = buckets
            .iter()
            .map(|(label, min, max)| {
                let label = unsafe { crate::runtime_box_string(label) };
                let min = unsafe { crate::reml_box_float(*min) };
                let max = unsafe { crate::reml_box_float(*max) };
                let mut fields = [label, min, max];
                let record =
                    unsafe { crate::reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
                for field in fields {
                    unsafe { crate::dec_ref(field) };
                }
                record
            })
            .collect::<Vec<_>>();
        super::runtime_box_checked_iter_values_owned(values)
    }

    #[cfg(feature = "numeric")]
    #[test]
    fn round_to_checked_returns_numeric_value() {
        let result = reml_runtime_std_math_round_to_checked_v1(12.345, 2);
        assert_eq!(result.abi_version, 1);
        assert_eq!(result.status, 0);
        assert!((result.value - 12.35).abs() < 1e-9);
        assert_eq!(result.error_code.length, 0);
    }

    #[cfg(feature = "numeric")]
    #[test]
    fn remaining_scalar_checked_apis_preserve_value_and_option_contracts() {
        let truncated = reml_runtime_std_math_truncate_to_checked_v1(12.349, 2);
        assert_eq!(truncated.status, 0);
        assert!((truncated.value - 12.34).abs() < 1e-9);

        let clamped = reml_runtime_std_math_clamp_checked_v1(12.0, 0.0, 10.0);
        assert_eq!(clamped.status, 0);
        assert_eq!(clamped.value, 10.0);

        let some = reml_runtime_std_math_z_score_checked_v1(50.0, 40.0, 5.0);
        assert_eq!((some.status, some.has_value), (0, 1));
        assert!((some.value - 2.0).abs() < f64::EPSILON);

        let none = reml_runtime_std_math_z_score_checked_v1(1.0, 0.0, 0.0);
        assert_eq!((none.status, none.has_value), (0, 0));
    }

    #[cfg(feature = "numeric")]
    #[test]
    fn iterator_and_record_checked_math_apis_preserve_ownership_contracts() {
        let values = checked_float_iter(&[1.0, 2.0, 3.0, 4.0]);
        let mean = reml_runtime_std_math_mean_checked_v1(values);
        assert_eq!((mean.status, mean.has_value), (0, 1));
        assert!((mean.value - 2.5).abs() < f64::EPSILON);
        let variance = reml_runtime_std_math_variance_checked_v1(values);
        assert_eq!((variance.status, variance.has_value), (0, 1));
        let percentile = reml_runtime_std_math_percentile_checked_v1(values, 0.5);
        assert_eq!((percentile.status, percentile.has_value), (0, 1));

        let invalid_window = reml_runtime_std_math_rolling_average_checked_v1(-1, values);
        assert_eq!(invalid_window.status, 1);

        let rolling = reml_runtime_std_math_rolling_average_checked_v1(2, values);
        assert_eq!(rolling.status, 0);
        assert_eq!(
            reml_runtime_collections_iter_release_v1(rolling.handle).status,
            0
        );
        assert_eq!(reml_runtime_collections_iter_release_v1(values).status, 0);

        let x = checked_float_iter(&[1.0, 2.0, 3.0]);
        let y = checked_float_iter(&[2.0, 4.0, 6.0]);
        let correlation = reml_runtime_std_math_correlation_checked_v1(x, y);
        assert_eq!(correlation.status, 0);
        assert!((correlation.value - 1.0).abs() < 1e-9);
        assert_eq!(reml_runtime_collections_iter_release_v1(x).status, 0);
        assert_eq!(reml_runtime_collections_iter_release_v1(y).status, 0);

        let mut tuples = Vec::new();
        for (x, y) in [(1.0, 3.0), (2.0, 5.0), (3.0, 7.0)] {
            let x = unsafe { crate::reml_box_float(x) };
            let y = unsafe { crate::reml_box_float(y) };
            let mut fields = [x, y];
            let tuple = unsafe { crate::reml_tuple_from(2, fields.as_mut_ptr()) };
            unsafe {
                crate::dec_ref(x);
                crate::dec_ref(y);
            }
            tuples.push(tuple);
        }
        let points = super::runtime_box_checked_iter_values_owned(tuples);
        let model = reml_runtime_std_math_linear_regression_checked_v1(points);
        assert_eq!(model.status, 0);
        assert!((model.slope - 2.0).abs() < 1e-9);
        assert!((model.intercept - 1.0).abs() < 1e-9);
        assert_eq!(reml_runtime_collections_iter_release_v1(points).status, 0);
    }

    #[cfg(feature = "numeric")]
    #[test]
    fn variable_payload_math_apis_return_releasable_checked_iterators() {
        let values = checked_float_iter(&[1.0, 2.0, 8.0]);
        let buckets = checked_histogram_bucket_iter(&[("low", 0.0, 5.0), ("high", 5.0, 10.0)]);
        let histogram = reml_runtime_std_math_histogram_checked_v1(values, buckets);
        assert_eq!(histogram.status, 0);
        crate::collections_iter_owner::with_checked_iter_values(histogram.handle, |states| {
            assert_eq!(states.len(), 2);
            let low_count = unsafe { crate::reml_field_access(states[0], c"1".as_ptr()) };
            let high_count = unsafe { crate::reml_field_access(states[1], c"1".as_ptr()) };
            assert_eq!(unsafe { crate::reml_unbox_i64(low_count) }, 2);
            assert_eq!(unsafe { crate::reml_unbox_i64(high_count) }, 1);
        })
        .expect("histogram output");
        assert_eq!(
            reml_runtime_collections_iter_release_v1(histogram.handle).status,
            0
        );
        assert_eq!(reml_runtime_collections_iter_release_v1(values).status, 0);
        assert_eq!(reml_runtime_collections_iter_release_v1(buckets).status, 0);

        let samples = checked_float_iter(&[10.0, 20.0, 30.0]);
        let points = checked_float_iter(&[0.0, 0.5, 1.0]);
        let quantiles = reml_runtime_std_math_quantiles_checked_v1(samples, points);
        assert_eq!(quantiles.status, 0);
        crate::collections_iter_owner::with_checked_iter_values(quantiles.handle, |entries| {
            assert_eq!(entries.len(), 3);
            let point = unsafe { crate::reml_tuple_get(entries[1], 0) };
            let value = unsafe { crate::reml_tuple_get(entries[1], 1) };
            assert!((unsafe { crate::reml_unbox_float(point) } - 0.5).abs() < f64::EPSILON);
            assert!((unsafe { crate::reml_unbox_float(value) } - 20.0).abs() < f64::EPSILON);
        })
        .expect("quantiles output");
        assert_eq!(
            reml_runtime_collections_iter_release_v1(quantiles.handle).status,
            0
        );
        assert_eq!(reml_runtime_collections_iter_release_v1(samples).status, 0);
        assert_eq!(reml_runtime_collections_iter_release_v1(points).status, 0);
    }

    #[cfg(feature = "numeric")]
    #[test]
    fn variable_payload_math_errors_do_not_consume_input_owners() {
        let values = checked_float_iter(&[1.0, 2.0]);
        let invalid_buckets = checked_float_iter(&[0.0, 1.0]);
        let histogram = reml_runtime_std_math_histogram_checked_v1(values, invalid_buckets);
        assert_eq!(histogram.status, 1);
        let code = unsafe {
            std::slice::from_raw_parts(
                histogram.error_code.data,
                histogram.error_code.length as usize,
            )
        };
        assert_eq!(code, b"runtime.numeric.invalid_input");
        assert_eq!(reml_runtime_collections_iter_release_v1(values).status, 0);
        assert_eq!(
            reml_runtime_collections_iter_release_v1(invalid_buckets).status,
            0
        );

        let values = checked_float_iter(&[1.0, 2.0]);
        let empty_points = checked_float_iter(&[]);
        let quantiles = reml_runtime_std_math_quantiles_checked_v1(values, empty_points);
        assert_eq!(quantiles.status, 1);
        let code = unsafe {
            std::slice::from_raw_parts(
                quantiles.error_code.data,
                quantiles.error_code.length as usize,
            )
        };
        assert_eq!(code, b"runtime.numeric.computation_failed");
        assert_eq!(reml_runtime_collections_iter_release_v1(values).status, 0);
        assert_eq!(
            reml_runtime_collections_iter_release_v1(empty_points).status,
            0
        );
    }

    #[cfg(not(feature = "numeric"))]
    #[test]
    fn round_to_checked_reports_feature_unavailable() {
        let result = reml_runtime_std_math_round_to_checked_v1(12.345, 2);
        assert_eq!(result.abi_version, 1);
        assert_eq!(result.status, 1);
        let code = unsafe {
            std::slice::from_raw_parts(result.error_code.data, result.error_code.length as usize)
        };
        assert_eq!(code, b"runtime.feature.unavailable");
    }

    #[cfg(not(feature = "numeric"))]
    #[test]
    fn remaining_scalar_checked_apis_report_feature_unavailable() {
        let truncate = reml_runtime_std_math_truncate_to_checked_v1(12.349, 2);
        let clamp = reml_runtime_std_math_clamp_checked_v1(12.0, 0.0, 10.0);
        let z_score = reml_runtime_std_math_z_score_checked_v1(50.0, 40.0, 5.0);
        for (status, code) in [
            (truncate.status, truncate.error_code),
            (clamp.status, clamp.error_code),
            (z_score.status, z_score.error_code),
        ] {
            assert_eq!(status, 1);
            let bytes = unsafe { std::slice::from_raw_parts(code.data, code.length as usize) };
            assert_eq!(bytes, b"runtime.feature.unavailable");
        }
    }

    #[cfg(not(feature = "numeric"))]
    #[test]
    fn iterator_and_record_checked_math_apis_report_feature_unavailable() {
        let unavailable = crate::abi::AbiOwnedHandle {
            pointer: std::ptr::null_mut(),
            generation: 0,
        };
        assert_eq!(reml_runtime_std_math_mean_checked_v1(unavailable).status, 1);
        assert_eq!(
            reml_runtime_std_math_rolling_average_checked_v1(2, unavailable).status,
            1
        );
        assert_eq!(
            reml_runtime_std_math_linear_regression_checked_v1(unavailable).status,
            1
        );
        assert_eq!(
            reml_runtime_std_math_histogram_checked_v1(unavailable, unavailable).status,
            1
        );
        assert_eq!(
            reml_runtime_std_math_quantiles_checked_v1(unavailable, unavailable).status,
            1
        );
    }

    #[cfg(feature = "numeric")]
    #[test]
    fn checked_numeric_prioritizes_input_errors_and_preserves_borrowed_inputs() {
        let values = checked_float_iter(&[1.0, 2.0]);
        let stale = crate::abi::AbiOwnedHandle {
            generation: values.generation + 1,
            ..values
        };
        let bad_values =
            super::runtime_box_checked_iter_values_owned(vec![unsafe { crate::reml_box_i64(1) }]);
        let short = checked_float_iter(&[1.0]);
        let results = [
            (
                reml_runtime_std_math_rolling_average_checked_v1(-1, stale).error_code,
                b"runtime.numeric.invalid_input".as_slice(),
            ),
            (
                reml_runtime_std_math_rolling_average_checked_v1(1, stale).error_code,
                b"runtime.abi.handle_generation_mismatch".as_slice(),
            ),
            (
                reml_runtime_std_math_correlation_checked_v1(bad_values, stale).error_code,
                b"runtime.numeric.invalid_input".as_slice(),
            ),
            (
                reml_runtime_std_math_correlation_checked_v1(values, stale).error_code,
                b"runtime.abi.handle_generation_mismatch".as_slice(),
            ),
            (
                reml_runtime_std_math_correlation_checked_v1(values, short).error_code,
                b"runtime.numeric.computation_failed".as_slice(),
            ),
            (
                reml_runtime_std_math_histogram_checked_v1(bad_values, stale).error_code,
                b"runtime.numeric.invalid_input".as_slice(),
            ),
            (
                reml_runtime_std_math_quantiles_checked_v1(bad_values, stale).error_code,
                b"runtime.numeric.invalid_input".as_slice(),
            ),
        ];
        for (code, expected) in results {
            assert_eq!(
                unsafe { std::slice::from_raw_parts(code.data, code.length as usize) },
                expected
            );
        }
        assert_eq!(reml_runtime_std_math_mean_checked_v1(values).status, 0);
        for handle in [values, bad_values, short] {
            assert_eq!(reml_runtime_collections_iter_release_v1(handle).status, 0);
        }
    }
}
