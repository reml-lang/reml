//! Legacy math feature fallbacks, borrowed inputs, statistics, and result and option construction.
#[cfg(feature = "numeric")]
use super::numeric_iter_abi::runtime_box_float_iter;
use super::numeric_iter_abi::{
    runtime_float_iter_from_runtime_input, runtime_float_pair_iter_from_runtime_input,
};
#[cfg(feature = "numeric")]
use super::numeric_payload_abi::runtime_histogram_payload_from_runtime_inputs;
use super::numeric_payload_abi::{
    runtime_build_linear_model_payload, runtime_quantiles_payload_from_runtime_inputs,
};
#[cfg(feature = "numeric")]
use super::runtime_build_guard_diagnostic_payload;
use super::{ok_result, reml_result_err_payload};
use super::{reml_box_float, reml_get_type_tag, reml_unbox_float, REML_TAG_FLOAT};
use crate::numeric::{StatisticsError, StatisticsErrorKind};
use reml_contracts::float_math::{self, Moments, MomentsError};
use std::ffi::c_void;
#[cfg(feature = "iter_ffi_exports")]
use std::ops::ControlFlow;

pub(super) fn runtime_option_float_payload(value: Option<f64>) -> *mut c_void {
    value.map_or(std::ptr::null_mut(), |value| unsafe {
        reml_box_float(value)
    })
}

#[cfg(feature = "numeric")]
#[allow(non_snake_case)]
pub extern "C" fn std_u002Emath_u002Ehistogram(
    values: *mut c_void,
    buckets: *mut c_void,
) -> *mut c_void {
    match unsafe { runtime_histogram_payload_from_runtime_inputs(values, buckets) } {
        Ok(payload) => ok_result(payload),
        Err(diagnostic) => unsafe {
            reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic))
        },
    }
}

#[cfg(not(feature = "numeric"))]
#[allow(non_snake_case)]
pub extern "C" fn std_u002Emath_u002Ehistogram(
    _values: *mut c_void,
    _buckets: *mut c_void,
) -> *mut c_void {
    std::ptr::null_mut()
}

#[allow(non_snake_case)]
pub extern "C" fn std_u002Emath_u002Ecorrelation(x: *mut c_void, y: *mut c_void) -> *mut c_void {
    match legacy_correlation_value(x, y) {
        Ok(value) => ok_result(unsafe { reml_box_float(value) }),
        Err(error) => statistics_error_payload(error),
    }
}

#[allow(non_snake_case)]
pub extern "C" fn std_u002Emath_u002Elinear_regression(points: *mut c_void) -> *mut c_void {
    match legacy_linear_model(points) {
        Ok(model) => ok_result(unsafe { runtime_build_linear_model_payload(&model) }),
        Err(error) => statistics_error_payload(error),
    }
}

#[allow(non_snake_case)]
pub extern "C" fn std_u002Emath_u002Equantiles(
    values: *mut c_void,
    points: *mut c_void,
) -> *mut c_void {
    match unsafe { runtime_quantiles_payload_from_runtime_inputs(values, points) } {
        Ok(payload) => ok_result(payload),
        Err(error) => statistics_error_payload(error),
    }
}

#[allow(non_snake_case)]
pub extern "C" fn std_u002Emath_u002Eround_to(value: f64, places: i64) -> f64 {
    float_math::round_to(value, places.into())
}

#[allow(non_snake_case)]
pub extern "C" fn std_u002Emath_u002Etruncate_to(value: f64, places: i64) -> f64 {
    float_math::truncate_to(value, places.into())
}

#[allow(non_snake_case)]
pub extern "C" fn std_u002Emath_u002Eclamp(value: f64, min: f64, max: f64) -> f64 {
    match float_math::checked_clamp(value, min, max) {
        Ok(value) => value,
        Err(error) => {
            unsafe extern "C" {
                fn reml_panic_raise(data: *const u8, length: i64);
            }
            let message = error.message();
            unsafe { reml_panic_raise(message.as_ptr(), message.len() as i64) };
            f64::NAN
        }
    }
}

fn statistics_moments(
    values: *mut c_void,
    source: &str,
    finish: fn(&Moments) -> Result<f64, MomentsError>,
) -> *mut c_void {
    let mut moments = Moments::default();
    let mut accept = |value: *mut c_void| {
        if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_FLOAT {
            return Err(MomentsError::InvalidParameter);
        }
        moments.push(unsafe { reml_unbox_float(value) })
    };
    #[cfg(feature = "iter_ffi_exports")]
    {
        let traversed = unsafe {
            crate::prelude::iter::ffi::visit_iter_with_errors(values, true, source, |item| {
                match accept(item) {
                    Ok(()) => ControlFlow::Continue(()),
                    Err(error) => ControlFlow::Break(statistics_moments_error(error)),
                }
            })
        };
        match traversed {
            Ok(Some(ControlFlow::Continue(()))) => {}
            Ok(Some(ControlFlow::Break(result))) => return result,
            Ok(None) => return statistics_moments_error(MomentsError::InvalidParameter),
            Err(_) => {
                return statistics_error_payload(StatisticsError::invalid_parameter(
                    "statistics input iterator failed",
                ))
            }
        }
    }
    #[cfg(not(feature = "iter_ffi_exports"))]
    {
        let _ = source;
        let Some(values) =
            (unsafe { super::collections_iter_owner::RetainedIterInput::new(values) })
        else {
            return statistics_moments_error(MomentsError::InvalidParameter);
        };
        for item in values {
            if let Err(error) = accept(item) {
                return statistics_moments_error(error);
            }
        }
    }
    match finish(&moments) {
        Ok(value) => ok_result(unsafe { reml_box_float(value) }),
        Err(error) => statistics_moments_error(error),
    }
}

fn statistics_moments_error(error: MomentsError) -> *mut c_void {
    let kind = match error {
        MomentsError::InsufficientData => StatisticsErrorKind::InsufficientData,
        MomentsError::InvalidParameter => StatisticsErrorKind::InvalidParameter,
        MomentsError::NonFiniteInput => StatisticsErrorKind::NonFiniteInput,
        MomentsError::NumericalInstability => StatisticsErrorKind::NumericalInstability,
    };
    statistics_error_payload(StatisticsError::new(kind, error.message()))
}

#[allow(non_snake_case)]
pub extern "C" fn std_u002Emath_u002Emean(values: *mut c_void) -> *mut c_void {
    statistics_moments(values, "std.math.mean", Moments::mean)
}

#[cfg(feature = "numeric")]
#[allow(non_snake_case)]
pub extern "C" fn std_u002Emath_u002Erolling_average(
    window: i64,
    values: *mut c_void,
) -> *mut c_void {
    match runtime_float_iter_from_runtime_input(values) {
        Ok(iter) => {
            let iter = crate::numeric::rolling_average(window.max(0) as usize, iter);
            let mut output = Vec::new();
            while let Some(value) = iter.next() {
                output.push(value);
            }
            runtime_box_float_iter(output)
        }
        Err(_) => std::ptr::null_mut(),
    }
}

#[cfg(not(feature = "numeric"))]
#[allow(non_snake_case)]
pub extern "C" fn std_u002Emath_u002Erolling_average(
    _window: i64,
    _values: *mut c_void,
) -> *mut c_void {
    std::ptr::null_mut()
}

#[allow(non_snake_case)]
pub extern "C" fn std_u002Emath_u002Evariance(values: *mut c_void) -> *mut c_void {
    statistics_moments(values, "std.math.variance", Moments::variance)
}

#[cfg(feature = "numeric")]
#[allow(non_snake_case)]
pub extern "C" fn std_u002Emath_u002Epercentile(
    values: *mut c_void,
    percentile: f64,
) -> *mut c_void {
    match runtime_float_iter_from_runtime_input(values) {
        Ok(iter) => runtime_option_float_payload(crate::numeric::percentile(iter, percentile)),
        Err(_) => std::ptr::null_mut(),
    }
}

#[cfg(not(feature = "numeric"))]
#[allow(non_snake_case)]
pub extern "C" fn std_u002Emath_u002Epercentile(
    _values: *mut c_void,
    _percentile: f64,
) -> *mut c_void {
    std::ptr::null_mut()
}

#[allow(non_snake_case)]
pub extern "C" fn std_u002Emath_u002Ez_score(value: f64, mean: f64, stddev: f64) -> *mut c_void {
    runtime_option_float_payload(float_math::z_score(value, mean, stddev))
}

fn legacy_correlation_value(
    x: *mut c_void,
    y: *mut c_void,
) -> Result<f64, crate::numeric::StatisticsError> {
    // Preserve tuple evaluation by converting both sides and giving the left error precedence.
    match (
        runtime_float_iter_from_runtime_input(x),
        runtime_float_iter_from_runtime_input(y),
    ) {
        (Ok(x_iter), Ok(y_iter)) => crate::numeric::correlation(x_iter, y_iter),
        (Err(error), _) | (_, Err(error)) => Err(error),
    }
}

fn legacy_linear_model(
    points: *mut c_void,
) -> Result<crate::numeric::statistics::LinearModel, crate::numeric::StatisticsError> {
    let points_iter = runtime_float_pair_iter_from_runtime_input(points)?;
    crate::numeric::statistics::linear_regression(points_iter)
}

fn statistics_error_payload(error: crate::numeric::StatisticsError) -> *mut c_void {
    unsafe {
        let kind = crate::reml_adt_new(error.kind.tag(), std::ptr::null_mut());
        let message = crate::runtime_box_string(&error.message);
        let mut fields = [kind, message];
        let record = crate::reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        crate::dec_ref(kind);
        crate::dec_ref(message);
        reml_result_err_payload(record)
    }
}

#[cfg(all(test, feature = "numeric"))]
mod std_math_arc_lifecycle_tests {
    use super::*;
    use crate::{
        dec_ref, inc_ref, reml_adt_payload, reml_box_float, reml_field_access, reml_get_type_tag,
        reml_is_ctor_tag, reml_record_from, reml_runtime_list_head, reml_tuple_from,
        reml_unbox_string, runtime_box_string, runtime_list_push_back_owned_local,
        runtime_string_from_abi, List_u002Eempty, REML_TAG_FLOAT, REML_TAG_RECORD, REML_TAG_STRING,
        RESULT_TAG_ERR, RESULT_TAG_OK,
    };

    unsafe extern "C" {
        fn List_u002Eiter(value: *mut c_void) -> *mut c_void;
    }

    fn float_list(values: &[f64]) -> *mut c_void {
        let mut list = unsafe { List_u002Eempty() };
        for value in values {
            let boxed = unsafe { reml_box_float(*value) };
            list = unsafe { runtime_list_push_back_owned_local(list, boxed) };
            unsafe { dec_ref(boxed) };
        }
        list
    }

    fn float_iter(values: &[f64]) -> *mut c_void {
        let list = float_list(values);
        let iter = unsafe { List_u002Eiter(list) };
        unsafe { dec_ref(list) };
        iter
    }

    fn point_iter(points: &[(f64, f64)]) -> *mut c_void {
        let mut list = unsafe { List_u002Eempty() };
        for (x, y) in points {
            let mut fields = [unsafe { reml_box_float(*x) }, unsafe { reml_box_float(*y) }];
            let point = unsafe { reml_tuple_from(2, fields.as_mut_ptr()) };
            for field in fields {
                unsafe { dec_ref(field) };
            }
            list = unsafe { runtime_list_push_back_owned_local(list, point) };
            unsafe { dec_ref(point) };
        }
        let iter = unsafe { List_u002Eiter(list) };
        unsafe { dec_ref(list) };
        iter
    }

    fn histogram_buckets() -> *mut c_void {
        let mut list = unsafe { List_u002Eempty() };
        for (label, min, max) in [("low", 0.0, 2.0), ("high", 2.0, 5.0)] {
            let mut fields = [
                unsafe { runtime_box_string(label) },
                unsafe { reml_box_float(min) },
                unsafe { reml_box_float(max) },
            ];
            let bucket = unsafe { reml_record_from(3, fields.as_mut_ptr()) };
            for field in fields {
                unsafe { dec_ref(field) };
            }
            list = unsafe { runtime_list_push_back_owned_local(list, bucket) };
            unsafe { dec_ref(bucket) };
        }
        list
    }

    #[test]
    fn nine_math_apis_borrow_inputs_and_return_releasable_owned_results() {
        let values = float_iter(&[1.0, 2.0, 3.0, 4.0]);

        for optional in [
            std_u002Emath_u002Epercentile(values, 0.5),
            std_u002Emath_u002Ez_score(3.0, 2.0, 0.5),
        ] {
            assert!(!optional.is_null());
            unsafe { dec_ref(optional) };
        }
        for statistic in [
            std_u002Emath_u002Emean(values),
            std_u002Emath_u002Evariance(values),
        ] {
            assert!(unsafe { reml_is_ctor_tag(statistic, RESULT_TAG_OK) });
            unsafe { dec_ref(statistic) };
        }

        let averaged = std_u002Emath_u002Erolling_average(2, values);
        assert!(!averaged.is_null());
        unsafe { dec_ref(averaged) };

        let y = float_iter(&[2.0, 4.0, 6.0, 8.0]);
        let correlation = std_u002Emath_u002Ecorrelation(values, y);
        assert!(unsafe { reml_is_ctor_tag(correlation, RESULT_TAG_OK) });
        unsafe { dec_ref(correlation) };

        let points = point_iter(&[(0.0, 1.0), (1.0, 3.0), (2.0, 5.0)]);
        let regression = std_u002Emath_u002Elinear_regression(points);
        assert!(unsafe { reml_is_ctor_tag(regression, RESULT_TAG_OK) });
        let model = unsafe { reml_adt_payload(regression) };
        unsafe { inc_ref(model) };
        unsafe { dec_ref(regression) };
        for index in [c"0", c"1", c"2"] {
            let field = unsafe { reml_field_access(model, index.as_ptr()) };
            assert_eq!(unsafe { reml_get_type_tag(field) }, REML_TAG_FLOAT);
        }
        unsafe { dec_ref(model) };

        let buckets = histogram_buckets();
        let histogram = std_u002Emath_u002Ehistogram(values, buckets);
        assert!(unsafe { reml_is_ctor_tag(histogram, RESULT_TAG_OK) });
        let states = unsafe { reml_adt_payload(histogram) };
        let state = reml_runtime_list_head(states);
        assert_eq!(unsafe { reml_get_type_tag(state) }, REML_TAG_RECORD);
        let bucket = unsafe { reml_field_access(state, c"0".as_ptr()) };
        unsafe { inc_ref(bucket) };
        unsafe { dec_ref(histogram) };
        unsafe { dec_ref(state) };
        let label = unsafe { reml_field_access(bucket, c"0".as_ptr()) };
        assert_eq!(unsafe { reml_get_type_tag(label) }, REML_TAG_STRING);
        assert_eq!(
            unsafe { runtime_string_from_abi(reml_unbox_string(label)) },
            "low"
        );
        unsafe { dec_ref(bucket) };

        let quantile_points = float_list(&[0.25, 0.5, 0.75]);
        let quantiles = std_u002Emath_u002Equantiles(values, quantile_points);
        assert!(unsafe { reml_is_ctor_tag(quantiles, RESULT_TAG_OK) });
        unsafe { dec_ref(quantiles) };

        let after_result_drop = std_u002Emath_u002Emean(values);
        assert!(unsafe { reml_is_ctor_tag(after_result_drop, RESULT_TAG_OK) });
        unsafe { dec_ref(after_result_drop) };

        for input in [values, y, points, buckets, quantile_points] {
            unsafe { dec_ref(input) };
        }
    }

    #[test]
    fn math_error_none_and_empty_iterators_release_owned_values() {
        assert!(std_u002Emath_u002Ez_score(1.0, 0.0, 0.0).is_null());
        let empty_mean = std_u002Emath_u002Emean(std::ptr::null_mut());
        assert!(unsafe { reml_is_ctor_tag(empty_mean, RESULT_TAG_ERR) });
        unsafe { dec_ref(empty_mean) };

        let empty_average = std_u002Emath_u002Erolling_average(0, std::ptr::null_mut());
        assert!(!empty_average.is_null());
        unsafe { dec_ref(empty_average) };

        let short = float_iter(&[1.0]);
        let long = float_iter(&[1.0, 2.0]);
        let mismatch = std_u002Emath_u002Ecorrelation(short, long);
        assert!(unsafe { reml_is_ctor_tag(mismatch, RESULT_TAG_ERR) });
        unsafe { dec_ref(mismatch) };
        let short_still_owned = std_u002Emath_u002Emean(short);
        assert!(unsafe { reml_is_ctor_tag(short_still_owned, RESULT_TAG_OK) });
        unsafe { dec_ref(short_still_owned) };

        let one_point = point_iter(&[(0.0, 1.0)]);
        let unstable = std_u002Emath_u002Elinear_regression(one_point);
        assert!(unsafe { reml_is_ctor_tag(unstable, RESULT_TAG_ERR) });
        unsafe { dec_ref(unstable) };
        let one_point_still_owned = std_u002Emath_u002Elinear_regression(one_point);
        assert!(unsafe { reml_is_ctor_tag(one_point_still_owned, RESULT_TAG_ERR) });
        unsafe { dec_ref(one_point_still_owned) };

        for input in [short, long, one_point] {
            unsafe { dec_ref(input) };
        }
    }
}

#[cfg(test)]
mod legacy_math_boundary_tests {
    use super::*;
    use crate::collections_iter_owner::runtime_box_iter_values_owned;
    use crate::dec_ref;

    #[test]
    fn scalar_rounding_truncation_and_clamp_follow_public_bounds() {
        unsafe extern "C" {
            fn reml_panic_generation() -> u64;
            fn reml_panic_take_task_failure(include_cancellation: bool) -> *mut c_void;
            fn reml_panic_dispose_task_failure(failure: *mut c_void);
        }
        assert_eq!(std_u002Emath_u002Eround_to(12.9, -1), 13.0);
        assert_eq!(std_u002Emath_u002Etruncate_to(-12.9, -1), -12.0);
        assert_eq!(std_u002Emath_u002Eround_to(1e-19, 19), 0.0);
        assert!(std_u002Emath_u002Etruncate_to(1e-19, 19) > 0.0);
        assert_eq!(std_u002Emath_u002Eclamp(12.0, 0.0, 10.0), 10.0);
        assert_eq!(std_u002Emath_u002Eclamp(3.0, 5.0, 7.0), 5.0);
        assert_eq!(std_u002Emath_u002Eclamp(5.0, 2.0, 2.0), 2.0);
        let before = unsafe { reml_panic_generation() };
        assert!(std_u002Emath_u002Eclamp(3.0, 5.0, 2.0).is_nan());
        assert_ne!(unsafe { reml_panic_generation() }, before);
        let failure = unsafe { reml_panic_take_task_failure(false) };
        assert!(!failure.is_null());
        unsafe { reml_panic_dispose_task_failure(failure) };
    }

    #[test]
    fn basic_statistics_borrow_inputs_and_distinguish_missing_results() {
        let single = runtime_box_iter_values_owned(vec![unsafe { reml_box_float(4.0) }]);
        let pair = runtime_box_iter_values_owned(vec![unsafe { reml_box_float(1.0) }, unsafe {
            reml_box_float(3.0)
        }]);
        let mean = std_u002Emath_u002Emean(single);
        let variance = std_u002Emath_u002Evariance(pair);
        let single_variance = std_u002Emath_u002Evariance(single);
        for (result, expected) in [(mean, 4.0), (variance, 1.0), (single_variance, 0.0)] {
            assert!(unsafe { crate::reml_is_ctor_tag(result, crate::RESULT_TAG_OK) });
            assert_eq!(
                unsafe { reml_unbox_float(crate::reml_adt_payload(result)) },
                expected
            );
            unsafe { dec_ref(result) };
        }
        let score = std_u002Emath_u002Ez_score(10.0, 6.0, 2.0);
        assert_eq!(unsafe { reml_unbox_float(score) }, 2.0);
        unsafe { dec_ref(score) };
        assert!(std_u002Emath_u002Ez_score(1.0, 0.0, -0.0).is_null());
        assert!(std_u002Emath_u002Ez_score(f64::MAX, 0.0, 0.5).is_null());
        unsafe { dec_ref(single) };
        unsafe { dec_ref(pair) };
    }

    #[cfg(not(feature = "numeric"))]
    #[test]
    fn disabled_extended_numeric_operations_return_null() {
        let nil = std::ptr::null_mut();
        for output in [
            std_u002Emath_u002Ehistogram(nil, nil),
            std_u002Emath_u002Erolling_average(-1, nil),
            std_u002Emath_u002Epercentile(nil, 0.5),
        ] {
            assert!(output.is_null());
        }
    }

    #[test]
    fn standard_statistics_return_typed_failures_with_the_default_runtime() {
        let nil = std::ptr::null_mut();
        for result in [
            std_u002Emath_u002Emean(nil),
            std_u002Emath_u002Evariance(nil),
            std_u002Emath_u002Ecorrelation(nil, nil),
            std_u002Emath_u002Elinear_regression(nil),
            std_u002Emath_u002Equantiles(nil, nil),
        ] {
            assert!(unsafe { crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR) });
            let error = unsafe { crate::reml_adt_payload(result) };
            let fields = unsafe { crate::p50_errors_record_fields(error, 2) }
                .expect("StatisticsError record");
            assert!(unsafe { crate::reml_is_ctor_tag(fields[0], 0) });
            unsafe { crate::inc_ref(error) };
            let diagnostic = crate::reml_std_errors_diagnostic_from_error_v1(error, 2);
            unsafe { crate::dec_ref(result) };
            let public = unsafe {
                crate::diagnostic_payload_abi::runtime_guard_diagnostic_from_public(diagnostic)
            }
            .expect("independent public Diagnostic");
            assert_eq!(public.code, "math.statistics.insufficient_data");
            assert_eq!(
                public.extensions["numeric.statistics"]["kind"],
                "insufficient_data"
            );
            assert_eq!(
                public.audit_metadata["numeric.statistics.kind"],
                "insufficient_data"
            );
            unsafe { crate::dec_ref(diagnostic) };
        }
    }
}
