//! Reads checked and legacy numeric iterators and builds result iterators for `std.math`.
#[cfg(all(test, feature = "numeric"))]
use super::collections_iter_owner::{legacy_list_iter_view, LegacyListIterView};
#[cfg(feature = "numeric")]
use super::collections_iter_owner::{runtime_box_iter_values, with_checked_iter_values};
#[cfg(feature = "numeric")]
use super::{
    abi, reml_box_float, reml_field_access, reml_unbox_string, runtime_string_from_abi,
    REML_TAG_RECORD, REML_TAG_STRING,
};
use super::{
    reml_get_type_tag, reml_tuple_get, reml_unbox_float, runtime_iter_values_from_input,
    REML_TAG_FLOAT, REML_TAG_TUPLE,
};
use std::ffi::c_void;

pub(super) unsafe fn runtime_collect_float_list(list_ptr: *mut c_void) -> Vec<f64> {
    let mut values = Vec::new();
    let mut node = list_ptr as *mut crate::parse::ffi::reml_list_node_t;
    while !node.is_null() {
        values.push(unsafe { reml_unbox_float((*node).head) });
        node = unsafe { (*node).tail };
    }
    values
}

#[cfg(feature = "numeric")]
pub(super) fn runtime_box_float_iter(values: impl IntoIterator<Item = f64>) -> *mut c_void {
    let values = values
        .into_iter()
        .map(|value| unsafe { reml_box_float(value) })
        .collect::<Vec<_>>();
    runtime_box_iter_values(values)
}

#[cfg(feature = "numeric")]
pub(super) fn checked_float_values(handle: abi::AbiOwnedHandle) -> Result<Vec<f64>, abi::AbiError> {
    with_checked_iter_values(handle, |values| {
        values
            .iter()
            .map(|value| checked_float_value(*value))
            .collect::<Result<Vec<_>, _>>()
    })?
}

#[cfg(feature = "numeric")]
pub(super) fn checked_float_moments(
    handle: abi::AbiOwnedHandle,
) -> Result<reml_contracts::float_math::Moments, abi::AbiError> {
    with_checked_iter_values(handle, |values| {
        let mut moments = reml_contracts::float_math::Moments::default();
        for &value in values {
            moments
                .push(checked_float_value(value)?)
                .map_err(|_| abi::AbiError::from_code(abi::AbiErrorCode::NumericInvalidInput))?;
        }
        Ok(moments)
    })?
}

#[cfg(feature = "numeric")]
pub(super) fn checked_float_pair_values(
    handle: abi::AbiOwnedHandle,
) -> Result<Vec<(f64, f64)>, abi::AbiError> {
    with_checked_iter_values(handle, |values| {
        values
            .iter()
            .map(|value| checked_float_pair(*value))
            .collect::<Result<Vec<_>, _>>()
    })?
}

#[cfg(feature = "numeric")]
pub(super) fn checked_histogram_buckets(
    handle: abi::AbiOwnedHandle,
) -> Result<Vec<crate::numeric::HistogramBucket>, abi::AbiError> {
    with_checked_iter_values(handle, |values| {
        values
            .iter()
            .map(|value| checked_histogram_bucket(*value))
            .collect::<Result<Vec<_>, _>>()
    })?
}

#[cfg(all(test, feature = "numeric"))]
unsafe fn runtime_collect_float_pair_list(
    list_ptr: *mut c_void,
) -> Result<Vec<(f64, f64)>, crate::numeric::StatisticsError> {
    let mut values = Vec::new();
    let mut node = list_ptr as *mut crate::parse::ffi::reml_list_node_t;
    while !node.is_null() {
        values.push(unsafe { legacy_float_pair((*node).head)? });
        node = unsafe { (*node).tail };
    }
    Ok(values)
}

#[cfg(feature = "numeric")]
pub(super) unsafe fn runtime_collect_histogram_bucket_list(
    list_ptr: *mut c_void,
) -> Result<Vec<crate::numeric::HistogramBucket>, crate::numeric::StatisticsError> {
    let mut buckets = Vec::new();
    let mut node = list_ptr as *mut crate::parse::ffi::reml_list_node_t;
    while !node.is_null() {
        buckets.push(unsafe { legacy_histogram_bucket((*node).head)? });
        node = unsafe { (*node).tail };
    }
    Ok(buckets)
}

#[cfg(all(test, feature = "numeric"))]
pub(super) unsafe fn runtime_collect_float_iter(iter_ptr: *mut c_void) -> Option<Vec<f64>> {
    if iter_ptr.is_null() {
        return Some(Vec::new());
    }
    match unsafe { legacy_list_iter_view(iter_ptr) } {
        None => None,
        Some(LegacyListIterView::Empty) => Some(Vec::new()),
        Some(LegacyListIterView::Current(current)) => {
            Some(unsafe { runtime_collect_float_list(current) })
        }
    }
}

#[cfg(all(test, feature = "numeric"))]
pub(super) unsafe fn runtime_collect_float_pair_iter(
    iter_ptr: *mut c_void,
) -> Result<Option<Vec<(f64, f64)>>, crate::numeric::StatisticsError> {
    if iter_ptr.is_null() {
        return Ok(Some(Vec::new()));
    }
    match unsafe { legacy_list_iter_view(iter_ptr) } {
        None => Ok(None),
        Some(LegacyListIterView::Empty) => Ok(Some(Vec::new())),
        Some(LegacyListIterView::Current(current)) => {
            Ok(Some(unsafe { runtime_collect_float_pair_list(current)? }))
        }
    }
}

#[cfg(feature = "numeric")]
fn checked_float_value(value: *mut c_void) -> Result<f64, abi::AbiError> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_FLOAT {
        return Err(abi::AbiError::from_code(
            abi::AbiErrorCode::NumericInvalidInput,
        ));
    }
    Ok(unsafe { reml_unbox_float(value) })
}

#[cfg(feature = "numeric")]
fn checked_float_pair(value: *mut c_void) -> Result<(f64, f64), abi::AbiError> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_TUPLE {
        return Err(abi::AbiError::from_code(
            abi::AbiErrorCode::NumericInvalidInput,
        ));
    }
    let x = unsafe { reml_tuple_get(value, 0) };
    let y = unsafe { reml_tuple_get(value, 1) };
    if x.is_null()
        || y.is_null()
        || unsafe { reml_get_type_tag(x) } != REML_TAG_FLOAT
        || unsafe { reml_get_type_tag(y) } != REML_TAG_FLOAT
    {
        return Err(abi::AbiError::from_code(
            abi::AbiErrorCode::NumericInvalidInput,
        ));
    }
    Ok((unsafe { reml_unbox_float(x) }, unsafe {
        reml_unbox_float(y)
    }))
}

#[cfg(feature = "numeric")]
fn checked_histogram_bucket(
    value: *mut c_void,
) -> Result<crate::numeric::HistogramBucket, abi::AbiError> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_RECORD {
        return Err(abi::AbiError::from_code(
            abi::AbiErrorCode::NumericInvalidInput,
        ));
    }
    let label = unsafe { reml_field_access(value, c"0".as_ptr()) };
    let min = unsafe { reml_field_access(value, c"1".as_ptr()) };
    let max = unsafe { reml_field_access(value, c"2".as_ptr()) };
    if label.is_null()
        || min.is_null()
        || max.is_null()
        || unsafe { reml_get_type_tag(label) } != REML_TAG_STRING
        || unsafe { reml_get_type_tag(min) } != REML_TAG_FLOAT
        || unsafe { reml_get_type_tag(max) } != REML_TAG_FLOAT
    {
        return Err(abi::AbiError::from_code(
            abi::AbiErrorCode::NumericInvalidInput,
        ));
    }
    Ok(crate::numeric::HistogramBucket::new(
        unsafe { runtime_string_from_abi(reml_unbox_string(label)) },
        unsafe { reml_unbox_float(min) },
        unsafe { reml_unbox_float(max) },
    ))
}

#[cfg(all(test, feature = "numeric"))]
unsafe fn legacy_float_pair(
    tuple_ptr: *mut c_void,
) -> Result<(f64, f64), crate::numeric::StatisticsError> {
    if tuple_ptr.is_null() {
        return Err(crate::numeric::StatisticsError::invalid_parameter(
            "std.math.linear_regression encountered null point payload",
        )
        .with_context_code("math.statistics.point_bridge"));
    }

    let x_ptr = unsafe { reml_tuple_get(tuple_ptr, 0) };
    let y_ptr = unsafe { reml_tuple_get(tuple_ptr, 1) };
    if x_ptr.is_null() || y_ptr.is_null() {
        return Err(crate::numeric::StatisticsError::invalid_parameter(
            "std.math.linear_regression expects (Float, Float) tuples",
        )
        .with_context_code("math.statistics.point_bridge"));
    }

    Ok((unsafe { reml_unbox_float(x_ptr) }, unsafe {
        reml_unbox_float(y_ptr)
    }))
}

#[cfg(feature = "numeric")]
unsafe fn legacy_histogram_bucket(
    bucket_value: *mut c_void,
) -> Result<crate::numeric::HistogramBucket, crate::numeric::StatisticsError> {
    if bucket_value.is_null() {
        return Err(crate::numeric::StatisticsError::invalid_parameter(
            "std.math.histogram encountered null bucket payload",
        )
        .with_context_code("math.histogram.bucket_bridge"));
    }

    let label_field = unsafe { reml_field_access(bucket_value, c"0".as_ptr()) };
    let min_field = unsafe { reml_field_access(bucket_value, c"1".as_ptr()) };
    let max_field = unsafe { reml_field_access(bucket_value, c"2".as_ptr()) };
    if label_field.is_null() || min_field.is_null() || max_field.is_null() {
        return Err(crate::numeric::StatisticsError::invalid_parameter(
            "std.math.histogram expects HistogramBucket records",
        )
        .with_context_code("math.histogram.bucket_bridge"));
    }

    let label = unsafe { runtime_string_from_abi(reml_unbox_string(label_field)) };
    let min = unsafe { reml_unbox_float(min_field) };
    let max = unsafe { reml_unbox_float(max_field) };
    Ok(crate::numeric::HistogramBucket::new(label, min, max))
}

pub(super) fn runtime_float_iter_from_runtime_input(
    values: *mut c_void,
) -> Result<crate::prelude::iter::Iter<f64>, crate::numeric::StatisticsError> {
    let samples = runtime_numeric_values(values)?
        .into_iter()
        .map(|value| {
            if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_FLOAT {
                Err(invalid_statistical_input("expected a Float sample"))
            } else {
                Ok(unsafe { reml_unbox_float(value) })
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(crate::prelude::iter::Iter::from_list(samples))
}

pub(super) fn runtime_float_pair_iter_from_runtime_input(
    values: *mut c_void,
) -> Result<crate::prelude::iter::Iter<(f64, f64)>, crate::numeric::StatisticsError> {
    let samples = runtime_numeric_values(values)?
        .into_iter()
        .map(|value| {
            if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_TUPLE {
                return Err(invalid_statistical_input(
                    "expected a (Float, Float) sample",
                ));
            }
            let (x, y) = unsafe { (reml_tuple_get(value, 0), reml_tuple_get(value, 1)) };
            if x.is_null()
                || y.is_null()
                || unsafe { reml_get_type_tag(x) } != REML_TAG_FLOAT
                || unsafe { reml_get_type_tag(y) } != REML_TAG_FLOAT
            {
                return Err(invalid_statistical_input(
                    "expected a (Float, Float) sample",
                ));
            }
            Ok(unsafe { (reml_unbox_float(x), reml_unbox_float(y)) })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(crate::prelude::iter::Iter::from_list(samples))
}

fn runtime_numeric_values(
    values: *mut c_void,
) -> Result<Vec<*mut c_void>, crate::numeric::StatisticsError> {
    unsafe { runtime_iter_values_from_input(values) }
        .ok_or_else(|| invalid_statistical_input("unable to read the statistics iterator"))
}

fn invalid_statistical_input(message: &str) -> crate::numeric::StatisticsError {
    crate::numeric::StatisticsError::invalid_parameter(message)
        .with_context_code("math.statistics.iter_bridge")
}

#[cfg(all(test, feature = "numeric"))]
mod numeric_reader_boundary_tests {
    use super::*;
    use crate::collections_iter_owner::runtime_box_checked_iter_values_owned;
    use crate::{dec_ref, reml_box_i64, reml_record_from, reml_tuple_from};

    #[test]
    fn checked_iterator_validates_generation_first_and_keeps_owner_on_invalid_element() {
        let empty_tuple = unsafe { reml_tuple_from(2, [std::ptr::null_mut(); 2].as_mut_ptr()) };
        let empty_record = unsafe { reml_record_from(3, [std::ptr::null_mut(); 3].as_mut_ptr()) };
        for value in [
            std::ptr::null_mut(),
            unsafe { reml_box_i64(1) },
            empty_tuple,
            empty_record,
        ] {
            let handle = runtime_box_checked_iter_values_owned(vec![value]);
            for error in [
                checked_float_values(handle).unwrap_err(),
                checked_float_pair_values(handle).unwrap_err(),
                checked_histogram_buckets(handle).unwrap_err(),
            ] {
                assert_eq!(error.code(), abi::AbiErrorCode::NumericInvalidInput);
            }
            let stale = abi::AbiOwnedHandle {
                generation: handle.generation + 1,
                ..handle
            };
            assert_eq!(
                checked_float_values(stale).unwrap_err().code(),
                abi::AbiErrorCode::HandleGenerationMismatch
            );
            assert_eq!(
                crate::reml_runtime_collections_iter_release_v1(handle).status,
                0
            );
            assert_eq!(
                checked_histogram_buckets(handle).unwrap_err().code(),
                abi::AbiErrorCode::HandleReleased
            );
        }
    }

    #[test]
    fn legacy_iterator_reports_distinct_errors_for_null_elements_and_missing_fields() {
        let empty_tuple = unsafe { reml_tuple_from(2, [std::ptr::null_mut(); 2].as_mut_ptr()) };
        let empty_record = unsafe { reml_record_from(3, [std::ptr::null_mut(); 3].as_mut_ptr()) };
        let mut node = crate::parse::ffi::reml_list_node_t {
            head: std::ptr::null_mut(),
            tail: std::ptr::null_mut(),
        };
        let list = std::ptr::from_mut(&mut node).cast();
        let error = unsafe { runtime_collect_float_pair_list(list) }.unwrap_err();
        assert_eq!(
            error.message,
            "std.math.linear_regression encountered null point payload"
        );
        assert_eq!(error.context_code, Some("math.statistics.point_bridge"));
        let error = unsafe { runtime_collect_histogram_bucket_list(list) }.unwrap_err();
        assert_eq!(
            error.message,
            "std.math.histogram encountered null bucket payload"
        );
        assert_eq!(error.context_code, Some("math.histogram.bucket_bridge"));
        unsafe { (*(list as *mut crate::parse::ffi::reml_list_node_t)).head = empty_tuple };
        let error = unsafe { runtime_collect_float_pair_list(list) }.unwrap_err();
        assert_eq!(
            error.message,
            "std.math.linear_regression expects (Float, Float) tuples"
        );
        assert_eq!(error.context_code, Some("math.statistics.point_bridge"));
        unsafe { (*(list as *mut crate::parse::ffi::reml_list_node_t)).head = empty_record };
        let error = unsafe { runtime_collect_histogram_bucket_list(list) }.unwrap_err();
        assert_eq!(
            error.message,
            "std.math.histogram expects HistogramBucket records"
        );
        assert_eq!(error.context_code, Some("math.histogram.bucket_bridge"));
        unsafe {
            dec_ref(empty_tuple);
            dec_ref(empty_record);
        }
    }

    #[test]
    fn legacy_numeric_distinguishes_nil_and_invalid_layout_and_borrows_current_inputs() {
        assert_eq!(
            unsafe { runtime_collect_float_iter(std::ptr::null_mut()) },
            Some(vec![])
        );
        assert_eq!(
            unsafe { runtime_collect_float_pair_iter(std::ptr::null_mut()) }.unwrap(),
            Some(vec![])
        );
        let invalid = unsafe { reml_box_i64(1) };
        assert_eq!(unsafe { runtime_collect_float_iter(invalid) }, None);
        assert_eq!(
            unsafe { runtime_collect_float_pair_iter(invalid) }.unwrap(),
            None
        );
        unsafe { dec_ref(invalid) };
        let value = unsafe { reml_box_float(3.5) };
        let list =
            unsafe { crate::runtime_list_push_back_owned_local(crate::List_u002Eempty(), value) };
        unsafe { dec_ref(value) };
        let iter = unsafe { crate::List_u002Eiter(list) };
        unsafe { dec_ref(list) };
        for _ in 0..2 {
            assert_eq!(unsafe { runtime_collect_float_iter(iter) }, Some(vec![3.5]));
        }
        unsafe { dec_ref(iter) };
    }
}
