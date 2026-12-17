//! Builds fixed record, list, and map layouts and connects legacy inputs to statistics.
use super::collections_map_abi::runtime_map_insert_owned_local;
#[cfg(feature = "numeric")]
use super::numeric_iter_abi::runtime_collect_histogram_bucket_list;
use super::numeric_iter_abi::{runtime_collect_float_list, runtime_float_iter_from_runtime_input};
#[cfg(feature = "numeric")]
use super::numeric_legacy_abi::runtime_option_float_payload;
use super::{dec_ref, reml_box_float, reml_record_from, Map_u002Eempty_map};
#[cfg(feature = "numeric")]
use super::{
    reml_box_i64, reml_tuple_from, runtime_box_string, runtime_list_push_back_owned_local,
    List_u002Eempty,
};
use std::ffi::c_void;

#[cfg(feature = "numeric")]
unsafe fn runtime_build_histogram_bucket_payload(
    bucket: &crate::numeric::HistogramBucket,
) -> *mut c_void {
    let label = unsafe { runtime_box_string(&bucket.label) };
    let min = unsafe { reml_box_float(bucket.min) };
    let max = unsafe { reml_box_float(bucket.max) };
    unsafe { numeric_record_from_owned_fields([label, min, max]) }
}

#[cfg(feature = "numeric")]
pub(super) unsafe fn runtime_build_histogram_state_payload(
    state: &crate::numeric::HistogramBucketState,
) -> *mut c_void {
    let bucket = unsafe { runtime_build_histogram_bucket_payload(&state.bucket) };
    let count = unsafe { reml_box_i64(state.count as i64) };
    let sum = runtime_option_float_payload(state.sum);
    unsafe { numeric_record_from_owned_fields([bucket, count, sum]) }
}

#[cfg(feature = "numeric")]
unsafe fn runtime_build_histogram_state_list_payload(
    states: crate::prelude::collectors::List<crate::numeric::HistogramBucketState>,
) -> *mut c_void {
    let payloads: Vec<*mut c_void> = states
        .iter()
        .map(|state| unsafe { runtime_build_histogram_state_payload(&state) })
        .collect();
    let list = unsafe { crate::runtime_build_ptr_list_payload(&payloads) };
    for payload in payloads {
        unsafe { dec_ref(payload) };
    }
    list
}

pub(super) unsafe fn runtime_build_linear_model_payload(
    model: &crate::numeric::statistics::LinearModel,
) -> *mut c_void {
    let slope = unsafe { reml_box_float(model.slope) };
    let intercept = unsafe { reml_box_float(model.intercept) };
    let r_squared = unsafe { reml_box_float(model.r_squared) };
    unsafe { numeric_record_from_owned_fields([slope, intercept, r_squared]) }
}

pub(super) unsafe fn runtime_quantiles_payload_from_runtime_inputs(
    values: *mut c_void,
    points: *mut c_void,
) -> Result<*mut c_void, crate::numeric::StatisticsError> {
    let percentile_points = unsafe { runtime_collect_float_list(points) };
    let quantiles = crate::numeric::statistics::quantiles(
        runtime_float_iter_from_runtime_input(values)?,
        crate::prelude::collectors::List::from_vec(percentile_points),
    )?;

    Ok(unsafe { quantile_entries_payload(quantiles.into_map()) })
}

#[cfg(feature = "numeric")]
pub(super) unsafe fn runtime_histogram_payload_from_runtime_inputs(
    values: *mut c_void,
    buckets: *mut c_void,
) -> Result<*mut c_void, crate::prelude::ensure::GuardDiagnostic> {
    let values = runtime_float_iter_from_runtime_input(values)
        .map_err(crate::prelude::ensure::IntoDiagnostic::into_diagnostic)?;
    let buckets = unsafe { runtime_collect_histogram_bucket_list(buckets) }
        .map_err(crate::prelude::ensure::IntoDiagnostic::into_diagnostic)?;
    let states =
        crate::numeric::histogram(values, crate::prelude::collectors::List::from_vec(buckets))?;
    Ok(unsafe { runtime_build_histogram_state_list_payload(states) })
}

/// Registers the record owner and releases temporary fields in construction order.
pub(crate) unsafe fn numeric_record_from_owned_fields<const N: usize>(
    mut fields: [*mut c_void; N],
) -> *mut c_void {
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    for field in fields {
        unsafe { dec_ref(field) };
    }
    record
}

unsafe fn quantile_entries_payload(
    entries: impl IntoIterator<Item = (crate::numeric::statistics::QuantilePoint, f64)>,
) -> *mut c_void {
    let mut map = unsafe { Map_u002Eempty_map() };
    for (point, value) in entries {
        let key = unsafe { reml_box_float(point.into_inner()) };
        let value = unsafe { reml_box_float(value) };
        map = unsafe { runtime_map_insert_owned_local(map, key, value) };
    }
    map
}

#[cfg(feature = "numeric")]
pub(super) unsafe fn runtime_build_quantile_pair_payload(point: f64, value: f64) -> *mut c_void {
    let point = unsafe { reml_box_float(point) };
    let value = unsafe { reml_box_float(value) };
    let mut fields = [point, value];
    let tuple = unsafe { reml_tuple_from(fields.len() as i64, fields.as_mut_ptr()) };
    for field in fields {
        unsafe { dec_ref(field) };
    }
    tuple
}

#[cfg(all(test, feature = "numeric"))]
mod numeric_payload_boundary_tests {
    use super::*;
    use crate::{
        inc_ref, reml_field_access, reml_get_type_tag, reml_unbox_float, reml_unbox_i64,
        reml_unbox_string, runtime_string_from_abi, REML_TAG_RECORD,
    };

    #[test]
    fn numeric_payload_preserves_field_order_options_and_independent_nested_owners() {
        let model = crate::numeric::statistics::LinearModel {
            slope: 2.0,
            intercept: 1.0,
            r_squared: 0.75,
        };
        let payload = unsafe { runtime_build_linear_model_payload(&model) };
        for (key, value) in [(c"0", 2.0), (c"1", 1.0), (c"2", 0.75)] {
            assert_eq!(
                unsafe { reml_unbox_float(reml_field_access(payload, key.as_ptr())) },
                value
            );
        }
        unsafe { dec_ref(payload) };
        for sum in [None, Some(7.5)] {
            let state = crate::numeric::HistogramBucketState {
                bucket: crate::numeric::HistogramBucket::new("low", 1.0, 4.0),
                count: 3,
                sum,
            };
            let payload = unsafe { runtime_build_histogram_state_payload(&state) };
            assert_eq!(unsafe { reml_get_type_tag(payload) }, REML_TAG_RECORD);
            let bucket = unsafe { reml_field_access(payload, c"0".as_ptr()) };
            assert_eq!(
                unsafe { reml_unbox_i64(reml_field_access(payload, c"1".as_ptr())) },
                3
            );
            let sum_field = unsafe { reml_field_access(payload, c"2".as_ptr()) };
            match sum {
                None => assert!(sum_field.is_null()),
                Some(value) => assert_eq!(unsafe { reml_unbox_float(sum_field) }, value),
            }
            unsafe {
                inc_ref(bucket);
                dec_ref(payload);
            }
            assert_eq!(
                unsafe {
                    runtime_string_from_abi(reml_unbox_string(reml_field_access(
                        bucket,
                        c"0".as_ptr(),
                    )))
                },
                "low"
            );
            assert_eq!(
                unsafe { reml_unbox_float(reml_field_access(bucket, c"1".as_ptr())) },
                1.0
            );
            assert_eq!(
                unsafe { reml_unbox_float(reml_field_access(bucket, c"2".as_ptr())) },
                4.0
            );
            unsafe { dec_ref(bucket) };
        }
    }
}
