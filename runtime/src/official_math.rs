//! Deterministic in-process conformance provider for `reml-official-math`.
//!
//! The public ABI uses Reml record, list, and sum representations independently of Rust type layouts.

use std::collections::HashSet;
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;

use once_cell::sync::Lazy;
use reml_contracts::float_math::{
    interpolate_finite, is_quantile_probability, pearson, PearsonError,
};

const MAX_RANK: usize = 8;
const MAX_DIMENSION: usize = 1_048_576;
const MAX_ELEMENTS: usize = 1_048_576;

static LIVE_RESULTS: Lazy<Mutex<HashSet<usize>>> = Lazy::new(|| Mutex::new(HashSet::new()));

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShapeError {
    RankMismatch,
    DimensionMismatch,
    ElementCountMismatch,
    LimitExceeded,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StatsError {
    EmptyInput,
    InvalidProbability,
    NonFiniteInput,
    ZeroVariance,
    InsufficientData,
    CallbackFailure,
    LimitExceeded,
    InvalidShape,
    NumericalInstability,
    LengthMismatch,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QuantileMethod {
    Lower,
    Higher,
    Nearest,
    Midpoint,
    Linear,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StatsOptions {
    pub ignore_nan: bool,
    pub min_count: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VarianceOptions {
    pub ignore_nan: bool,
    pub min_count: usize,
    pub delta_degrees: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Array<T> {
    pub shape: Vec<usize>,
    pub values: Vec<T>,
}

impl<T> Array<T> {
    pub fn validate(&self) -> Result<(), ShapeError> {
        validate_shape(&self.shape, self.values.len())
    }

    pub fn map<U>(&self, mut callback: impl FnMut(&T) -> U) -> Result<Array<U>, StatsError> {
        self.validate().map_err(shape_to_stats)?;
        Ok(Array {
            shape: self.shape.clone(),
            values: self.values.iter().map(&mut callback).collect(),
        })
    }

    pub fn reduce<U>(
        &self,
        initial: U,
        mut callback: impl FnMut(U, &T) -> Result<U, StatsError>,
    ) -> Result<U, StatsError> {
        self.validate().map_err(shape_to_stats)?;
        let mut accumulator = initial;
        for value in &self.values {
            accumulator = callback(accumulator, value)?;
        }
        Ok(accumulator)
    }
}

fn validate_shape(shape: &[usize], value_count: usize) -> Result<(), ShapeError> {
    if shape.len() > MAX_RANK {
        return Err(ShapeError::RankMismatch);
    }
    if shape.iter().any(|dimension| *dimension > MAX_DIMENSION) {
        return Err(ShapeError::LimitExceeded);
    }
    let expected = if shape.is_empty() {
        1
    } else {
        shape
            .iter()
            .try_fold(1usize, |product, dimension| product.checked_mul(*dimension))
            .ok_or(ShapeError::LimitExceeded)?
    };
    if expected > MAX_ELEMENTS {
        return Err(ShapeError::LimitExceeded);
    }
    if expected != value_count {
        return Err(ShapeError::ElementCountMismatch);
    }
    Ok(())
}

fn shape_to_stats(error: ShapeError) -> StatsError {
    match error {
        ShapeError::LimitExceeded => StatsError::LimitExceeded,
        _ => StatsError::InvalidShape,
    }
}

pub fn broadcast<T: Clone>(
    left: &Array<T>,
    right: &Array<T>,
) -> Result<(Array<T>, Array<T>), ShapeError> {
    left.validate()?;
    right.validate()?;
    let rank = left.shape.len().max(right.shape.len());
    if rank > MAX_RANK {
        return Err(ShapeError::RankMismatch);
    }
    let mut output_shape = vec![1usize; rank];
    for (output_axis, output_dimension) in output_shape.iter_mut().enumerate() {
        let left_dimension = trailing_dimension(&left.shape, rank, output_axis);
        let right_dimension = trailing_dimension(&right.shape, rank, output_axis);
        if left_dimension != right_dimension && left_dimension != 1 && right_dimension != 1 {
            return Err(ShapeError::DimensionMismatch);
        }
        *output_dimension = left_dimension.max(right_dimension);
    }
    let output_len = shape_len(&output_shape)?;
    let mut left_values = Vec::with_capacity(output_len);
    let mut right_values = Vec::with_capacity(output_len);
    for output_index in 0..output_len {
        left_values
            .push(left.values[broadcast_offset(output_index, &output_shape, &left.shape)].clone());
        right_values.push(
            right.values[broadcast_offset(output_index, &output_shape, &right.shape)].clone(),
        );
    }
    Ok((
        Array {
            shape: output_shape.clone(),
            values: left_values,
        },
        Array {
            shape: output_shape,
            values: right_values,
        },
    ))
}

fn trailing_dimension(shape: &[usize], output_rank: usize, output_axis: usize) -> usize {
    output_axis
        .checked_sub(output_rank - shape.len())
        .map(|axis| shape[axis])
        .unwrap_or(1)
}

fn shape_len(shape: &[usize]) -> Result<usize, ShapeError> {
    let len = if shape.is_empty() {
        1
    } else {
        shape
            .iter()
            .try_fold(1usize, |product, dimension| product.checked_mul(*dimension))
            .ok_or(ShapeError::LimitExceeded)?
    };
    (len <= MAX_ELEMENTS)
        .then_some(len)
        .ok_or(ShapeError::LimitExceeded)
}

fn broadcast_offset(output_index: usize, output_shape: &[usize], input_shape: &[usize]) -> usize {
    if input_shape.is_empty() {
        return 0;
    }
    let mut remainder = output_index;
    let mut input_offset = 0usize;
    let mut input_stride = 1usize;
    for output_axis in (0..output_shape.len()).rev() {
        let coordinate = remainder % output_shape[output_axis];
        remainder /= output_shape[output_axis].max(1);
        if let Some(input_axis) = output_axis.checked_sub(output_shape.len() - input_shape.len()) {
            let input_dimension = input_shape[input_axis];
            let input_coordinate = if input_dimension == 1 { 0 } else { coordinate };
            input_offset += input_coordinate * input_stride;
            input_stride *= input_dimension;
        }
    }
    input_offset
}

fn filtered_values(array: &Array<f64>, options: StatsOptions) -> Result<Vec<f64>, StatsError> {
    array.validate().map_err(shape_to_stats)?;
    let mut values = Vec::with_capacity(array.values.len());
    for value in &array.values {
        if value.is_nan() {
            if options.ignore_nan {
                continue;
            }
            return Err(StatsError::NonFiniteInput);
        }
        if !value.is_finite() {
            return Err(StatsError::NonFiniteInput);
        }
        values.push(*value);
    }
    if values.is_empty() {
        return Err(StatsError::EmptyInput);
    }
    if values.len() < options.min_count {
        return Err(StatsError::InsufficientData);
    }
    Ok(values)
}

pub fn mean(array: &Array<f64>, options: StatsOptions) -> Result<f64, StatsError> {
    let values = filtered_values(array, options)?;
    finite_statistic(center(&values))
}

fn center(values: &[f64]) -> f64 {
    let first = values[0];
    let count = values.len() as f64;
    let mut identical = true;
    let mut average = 0.0;
    for &value in values {
        identical &= value == first;
        average += value / count;
    }
    if identical {
        first
    } else {
        average
    }
}

fn finite_statistic(value: f64) -> Result<f64, StatsError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(StatsError::NumericalInstability)
    }
}

pub fn variance(array: &Array<f64>, options: VarianceOptions) -> Result<f64, StatsError> {
    let values = filtered_values(
        array,
        StatsOptions {
            ignore_nan: options.ignore_nan,
            min_count: options.min_count,
        },
    )?;
    if values.len() <= options.delta_degrees {
        return Err(StatsError::InsufficientData);
    }
    let center = finite_statistic(center(&values))?;
    let divisor = (values.len() - options.delta_degrees) as f64;
    let scale = divisor.sqrt();
    let mut squared = 0.0;
    let mut normalized = 0.0;
    for value in values {
        let delta = value - center;
        let scaled = delta / scale;
        squared += delta * delta;
        normalized += scaled * scaled;
    }
    if squared.is_finite() {
        finite_statistic(squared / divisor)
    } else {
        finite_statistic(normalized)
    }
}

pub fn correlation(
    left: &Array<f64>,
    right: &Array<f64>,
    options: StatsOptions,
) -> Result<f64, StatsError> {
    left.validate().map_err(shape_to_stats)?;
    right.validate().map_err(shape_to_stats)?;
    if left.values.len() != right.values.len() {
        return Err(StatsError::LengthMismatch);
    }
    if left.shape != right.shape {
        return Err(StatsError::InvalidShape);
    }
    let mut pairs = Vec::with_capacity(left.values.len());
    for (&left, &right) in left.values.iter().zip(&right.values) {
        if left.is_infinite() || right.is_infinite() {
            return Err(StatsError::NonFiniteInput);
        }
        if left.is_nan() || right.is_nan() {
            if options.ignore_nan {
                continue;
            }
            return Err(StatsError::NonFiniteInput);
        }
        pairs.push((left, right));
    }
    if pairs.is_empty() {
        return Err(StatsError::EmptyInput);
    }
    if pairs.len() < options.min_count {
        return Err(StatsError::InsufficientData);
    }
    pearson(&pairs).map_err(|reason| match reason {
        PearsonError::InsufficientData => StatsError::InsufficientData,
        PearsonError::ZeroVariance => StatsError::ZeroVariance,
        PearsonError::NumericalInstability => StatsError::NumericalInstability,
    })
}

pub fn quantile(
    array: &Array<f64>,
    probability: f64,
    method: QuantileMethod,
) -> Result<f64, StatsError> {
    if !is_quantile_probability(probability) {
        return Err(StatsError::InvalidProbability);
    }
    let mut values = filtered_values(
        array,
        StatsOptions {
            ignore_nan: false,
            min_count: 1,
        },
    )?;
    values.sort_by(f64::total_cmp);
    let position = probability * (values.len() - 1) as f64;
    let lower = position.floor() as usize;
    let higher = position.ceil() as usize;
    let fraction = position - lower as f64;
    Ok(match method {
        QuantileMethod::Lower => values[lower],
        QuantileMethod::Higher => values[higher],
        QuantileMethod::Nearest => {
            let index = if fraction < 0.5 {
                lower
            } else if fraction > 0.5 || lower % 2 == 1 {
                higher
            } else {
                lower
            };
            values[index]
        }
        QuantileMethod::Midpoint => interpolate_finite(values[lower], values[higher], 0.5),
        QuantileMethod::Linear => interpolate_finite(values[lower], values[higher], fraction),
    })
}

#[derive(Clone)]
struct BorrowedArray {
    shape: Vec<usize>,
    values: Vec<*mut c_void>,
}

unsafe fn field(value: *mut c_void, index: usize) -> *mut c_void {
    match index {
        0 => unsafe { crate::reml_field_access(value, c"0".as_ptr()) },
        1 => unsafe { crate::reml_field_access(value, c"1".as_ptr()) },
        2 => unsafe { crate::reml_field_access(value, c"2".as_ptr()) },
        _ => std::ptr::null_mut(),
    }
}

unsafe fn borrowed_array(value: *mut c_void) -> Result<BorrowedArray, ShapeError> {
    if value.is_null() {
        return Err(ShapeError::ElementCountMismatch);
    }
    let shape_value = unsafe { field(value, 0) };
    let values_value = unsafe { field(value, 1) };
    let mut shape = Vec::new();
    for dimension in unsafe { crate::runtime_collect_ptr_list(shape_value) } {
        if dimension.is_null()
            || unsafe { crate::reml_get_type_tag(dimension) } != crate::REML_TAG_INT
        {
            return Err(ShapeError::ElementCountMismatch);
        }
        let dimension = unsafe { crate::reml_unbox_i64(dimension) };
        if dimension < 0 {
            return Err(ShapeError::ElementCountMismatch);
        }
        shape.push(usize::try_from(dimension).map_err(|_| ShapeError::LimitExceeded)?);
    }
    let values = unsafe { crate::runtime_collect_ptr_list(values_value) };
    validate_shape(&shape, values.len())?;
    Ok(BorrowedArray { shape, values })
}

unsafe fn float_array(value: *mut c_void) -> Result<Array<f64>, StatsError> {
    let array = unsafe { borrowed_array(value) }.map_err(shape_to_stats)?;
    let mut values = Vec::with_capacity(array.values.len());
    for value in array.values {
        if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_FLOAT {
            return Err(StatsError::NonFiniteInput);
        }
        values.push(unsafe { crate::reml_unbox_float(value) });
    }
    Ok(Array {
        shape: array.shape,
        values,
    })
}

unsafe fn stats_options(value: *mut c_void) -> Result<StatsOptions, StatsError> {
    if value.is_null() {
        return Err(StatsError::InvalidShape);
    }
    let ignore_nan = unsafe { field(value, 0) };
    let min_count = unsafe { field(value, 1) };
    if ignore_nan.is_null()
        || min_count.is_null()
        || unsafe { crate::reml_get_type_tag(ignore_nan) } != crate::REML_TAG_BOOL
        || unsafe { crate::reml_get_type_tag(min_count) } != crate::REML_TAG_INT
    {
        return Err(StatsError::InvalidShape);
    }
    let min_count = unsafe { crate::reml_unbox_i64(min_count) };
    if min_count < 0 {
        return Err(StatsError::InvalidShape);
    }
    Ok(StatsOptions {
        ignore_nan: unsafe { crate::reml_unbox_bool(ignore_nan) },
        min_count: usize::try_from(min_count).map_err(|_| StatsError::LimitExceeded)?,
    })
}

unsafe fn variance_options(value: *mut c_void) -> Result<VarianceOptions, StatsError> {
    let common = unsafe { stats_options(value) }?;
    let delta_degrees = unsafe { field(value, 2) };
    if delta_degrees.is_null()
        || unsafe { crate::reml_get_type_tag(delta_degrees) } != crate::REML_TAG_INT
    {
        return Err(StatsError::InvalidShape);
    }
    let delta_degrees = unsafe { crate::reml_unbox_i64(delta_degrees) };
    if delta_degrees < 0 {
        return Err(StatsError::InvalidShape);
    }
    Ok(VarianceOptions {
        ignore_nan: common.ignore_nan,
        min_count: common.min_count,
        delta_degrees: usize::try_from(delta_degrees).map_err(|_| StatsError::LimitExceeded)?,
    })
}

unsafe fn quantile_method(value: *mut c_void) -> Result<QuantileMethod, StatsError> {
    for (tag, method) in [
        QuantileMethod::Lower,
        QuantileMethod::Higher,
        QuantileMethod::Nearest,
        QuantileMethod::Midpoint,
        QuantileMethod::Linear,
    ]
    .into_iter()
    .enumerate()
    {
        if unsafe { crate::reml_is_ctor_tag(value, tag as i32) } {
            return Ok(method);
        }
    }
    Err(StatsError::InvalidProbability)
}

unsafe fn owned_list_from_borrowed(values: &[*mut c_void]) -> *mut c_void {
    unsafe { crate::runtime_build_ptr_list_payload(values) }
}

unsafe fn owned_shape(shape: &[usize]) -> *mut c_void {
    let values: Vec<*mut c_void> = shape
        .iter()
        .map(|dimension| unsafe {
            crate::reml_box_i64(i64::try_from(*dimension).unwrap_or(i64::MAX))
        })
        .collect();
    let list = unsafe { crate::runtime_build_ptr_list_payload(&values) };
    for value in values {
        unsafe { crate::dec_ref(value) };
    }
    list
}

unsafe fn array_value(shape: &[usize], values: &[*mut c_void]) -> *mut c_void {
    let shape = unsafe { owned_shape(shape) };
    let values = unsafe { owned_list_from_borrowed(values) };
    unsafe { crate::runtime_owned_record(vec![shape, values]) }
}

unsafe fn owned_result(tag: i32, payload: *mut c_void) -> *mut c_void {
    let result = unsafe { crate::reml_adt_new(tag, payload) };
    if !payload.is_null() {
        unsafe { crate::dec_ref(payload) };
    }
    result
}

fn shape_error_tag(error: ShapeError) -> i32 {
    match error {
        ShapeError::RankMismatch => 0,
        ShapeError::DimensionMismatch => 1,
        ShapeError::ElementCountMismatch => 2,
        ShapeError::LimitExceeded => 3,
    }
}

fn stats_error_tag(error: StatsError) -> i32 {
    match error {
        StatsError::EmptyInput => 0,
        StatsError::InvalidProbability => 1,
        StatsError::NonFiniteInput => 2,
        StatsError::ZeroVariance => 3,
        StatsError::InsufficientData => 4,
        StatsError::CallbackFailure => 5,
        StatsError::LimitExceeded => 6,
        StatsError::InvalidShape => 7,
        StatsError::NumericalInstability => 8,
        StatsError::LengthMismatch => 9,
    }
}

unsafe fn shape_error_value(error: ShapeError) -> *mut c_void {
    let error = unsafe { crate::reml_adt_new(shape_error_tag(error), std::ptr::null_mut()) };
    unsafe { owned_result(crate::RESULT_TAG_ERR, error) }
}

unsafe fn stats_error_value(error: StatsError) -> *mut c_void {
    let error = unsafe { crate::reml_adt_new(stats_error_tag(error), std::ptr::null_mut()) };
    unsafe { owned_result(crate::RESULT_TAG_ERR, error) }
}

fn track(value: *mut c_void) -> *mut c_void {
    if !value.is_null() {
        LIVE_RESULTS.lock().unwrap().insert(value as usize);
    }
    value
}

#[export_name = "reml_official_math_array_broadcast_v1"]
pub extern "C" fn math_array_broadcast_v1(left: *mut c_void, right: *mut c_void) -> *mut c_void {
    track(
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let left = borrowed_array(left)?;
            let right = borrowed_array(right)?;
            let left_array = Array {
                shape: left.shape,
                values: left.values,
            };
            let right_array = Array {
                shape: right.shape,
                values: right.values,
            };
            let (left, right) = broadcast(&left_array, &right_array)?;
            let left = array_value(&left.shape, &left.values);
            let right = array_value(&right.shape, &right.values);
            let mut values = [left, right];
            let tuple = crate::reml_tuple_from(2, values.as_mut_ptr());
            crate::dec_ref(left);
            crate::dec_ref(right);
            Ok(owned_result(crate::RESULT_TAG_OK, tuple))
        }))
        .unwrap_or(Err(ShapeError::ElementCountMismatch))
        .unwrap_or_else(|error| unsafe { shape_error_value(error) }),
    )
}

#[export_name = "reml_official_math_map_v1"]
pub extern "C" fn math_map_v1(array: *mut c_void, callback: *mut c_void) -> *mut c_void {
    track(crate::callback::propagating(|| {
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let array = borrowed_array(array).map_err(shape_to_stats)?;
            if callback.is_null() {
                return Err(StatsError::CallbackFailure);
            }
            let mut mapped = Vec::with_capacity(array.values.len());
            for value in array.values {
                if crate::callback::panicked() {
                    break;
                }
                let mut arguments = [value];
                mapped.push(crate::callback::call(callback, &mut arguments));
            }
            let result = if crate::callback::panicked() {
                std::ptr::null_mut()
            } else {
                array_value(&array.shape, &mapped)
            };
            for value in mapped {
                if !value.is_null() {
                    crate::dec_ref(value);
                }
            }
            Ok(owned_result(crate::RESULT_TAG_OK, result))
        }))
        .unwrap_or(Err(StatsError::CallbackFailure))
        .unwrap_or_else(|error| unsafe { stats_error_value(error) })
    }))
}

#[export_name = "reml_official_math_reduce_v1"]
pub extern "C" fn math_reduce_v1(array: *mut c_void, reducer: *mut c_void) -> *mut c_void {
    track(crate::callback::propagating(|| {
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let array = match borrowed_array(array) {
                Ok(array) => array,
                Err(error) => return stats_error_value(shape_to_stats(error)),
            };
            if reducer.is_null() {
                return stats_error_value(StatsError::CallbackFailure);
            }
            let initial = field(reducer, 0);
            let callback = field(reducer, 1);
            if callback.is_null() {
                return stats_error_value(StatsError::CallbackFailure);
            }
            crate::inc_ref(initial);
            let mut accumulator = initial;
            for value in array.values {
                let mut arguments = [accumulator, value];
                let outcome = crate::callback::call(callback, &mut arguments);
                if outcome.is_null()
                    || (!crate::reml_is_ctor_tag(outcome, crate::RESULT_TAG_OK)
                        && !crate::reml_is_ctor_tag(outcome, crate::RESULT_TAG_ERR))
                {
                    if !outcome.is_null() {
                        crate::dec_ref(outcome);
                    }
                    crate::dec_ref(accumulator);
                    return stats_error_value(StatsError::CallbackFailure);
                }
                if crate::reml_is_ctor_tag(outcome, crate::RESULT_TAG_ERR) {
                    crate::dec_ref(accumulator);
                    return outcome;
                }
                let next = crate::reml_adt_payload(outcome);
                crate::inc_ref(next);
                crate::dec_ref(outcome);
                crate::dec_ref(accumulator);
                accumulator = next;
            }
            owned_result(crate::RESULT_TAG_OK, accumulator)
        }))
        .unwrap_or_else(|_| unsafe { stats_error_value(StatsError::CallbackFailure) })
    }))
}

fn stats_export(operation: impl FnOnce() -> Result<f64, StatsError>) -> *mut c_void {
    track(
        catch_unwind(AssertUnwindSafe(operation))
            .unwrap_or(Err(StatsError::CallbackFailure))
            .map(|value| unsafe {
                let value = crate::reml_box_float(value);
                owned_result(crate::RESULT_TAG_OK, value)
            })
            .unwrap_or_else(|error| unsafe { stats_error_value(error) }),
    )
}

#[export_name = "reml_official_math_mean_v1"]
pub extern "C" fn math_mean_v1(array: *mut c_void, options: *mut c_void) -> *mut c_void {
    stats_export(|| unsafe { mean(&float_array(array)?, stats_options(options)?) })
}

#[export_name = "reml_official_math_variance_v1"]
pub extern "C" fn math_variance_v1(array: *mut c_void, options: *mut c_void) -> *mut c_void {
    stats_export(|| unsafe { variance(&float_array(array)?, variance_options(options)?) })
}

#[export_name = "reml_official_math_correlation_v1"]
pub extern "C" fn math_correlation_v1(
    left: *mut c_void,
    right: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    stats_export(|| unsafe {
        correlation(
            &float_array(left)?,
            &float_array(right)?,
            stats_options(options)?,
        )
    })
}

#[export_name = "reml_official_math_quantile_v1"]
pub extern "C" fn math_quantile_v1(
    array: *mut c_void,
    probability: *mut c_void,
    method: *mut c_void,
) -> *mut c_void {
    stats_export(|| unsafe {
        if probability.is_null() || crate::reml_get_type_tag(probability) != crate::REML_TAG_FLOAT {
            return Err(StatsError::InvalidProbability);
        }
        quantile(
            &float_array(array)?,
            crate::reml_unbox_float(probability),
            quantile_method(method)?,
        )
    })
}

#[export_name = "reml_official_math_value_release_v1"]
pub extern "C" fn math_value_release_v1(value: *mut c_void) -> bool {
    if value.is_null() || !LIVE_RESULTS.lock().unwrap().remove(&(value as usize)) {
        return false;
    }
    unsafe { crate::dec_ref(value) };
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static MAP_CALLS: AtomicUsize = AtomicUsize::new(0);
    static REDUCE_CALLS: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" {
        fn reml_closure_new(environment: *mut c_void, code: *mut c_void) -> *mut c_void;
    }

    fn array(shape: &[usize], values: &[f64]) -> Array<f64> {
        Array {
            shape: shape.to_vec(),
            values: values.to_vec(),
        }
    }

    unsafe fn runtime_array(shape: &[i64], values: &[f64]) -> *mut c_void {
        let shape = shape
            .iter()
            .map(|value| unsafe { crate::reml_box_i64(*value) })
            .collect::<Vec<_>>();
        let values = values
            .iter()
            .map(|value| unsafe { crate::reml_box_float(*value) })
            .collect::<Vec<_>>();
        let shape = unsafe { crate::runtime_owned_list(shape) };
        let values = unsafe { crate::runtime_owned_list(values) };
        unsafe { crate::runtime_owned_record(vec![shape, values]) }
    }

    unsafe fn runtime_int_array(shape: &[i64], values: &[i64]) -> *mut c_void {
        let shape = shape
            .iter()
            .map(|value| unsafe { crate::reml_box_i64(*value) })
            .collect::<Vec<_>>();
        let values = values
            .iter()
            .map(|value| unsafe { crate::reml_box_i64(*value) })
            .collect::<Vec<_>>();
        let shape = unsafe { crate::runtime_owned_list(shape) };
        let values = unsafe { crate::runtime_owned_list(values) };
        unsafe { crate::runtime_owned_record(vec![shape, values]) }
    }

    unsafe fn runtime_stats_options(ignore_nan: bool, min_count: i64) -> *mut c_void {
        let ignore_nan = unsafe { crate::reml_box_bool(ignore_nan as u8) };
        let min_count = unsafe { crate::reml_box_i64(min_count) };
        unsafe { crate::runtime_owned_record(vec![ignore_nan, min_count]) }
    }

    unsafe extern "C" fn map_callback(
        _environment: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        MAP_CALLS.fetch_add(1, Ordering::SeqCst);
        unsafe { crate::reml_box_i64(crate::reml_unbox_i64(*argv) * 2) }
    }

    unsafe extern "C" fn reduce_callback(
        _environment: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 2);
        REDUCE_CALLS.fetch_add(1, Ordering::SeqCst);
        let value = unsafe {
            crate::reml_box_i64(crate::reml_unbox_i64(*argv) + crate::reml_unbox_i64(*argv.add(1)))
        };
        let result = unsafe { crate::reml_adt_new(crate::RESULT_TAG_OK, value) };
        unsafe { crate::dec_ref(value) };
        result
    }

    #[test]
    fn validates_shapes_and_trailing_axis_broadcasting() {
        assert_eq!(
            array(&[2, 2], &[1.0]).validate(),
            Err(ShapeError::ElementCountMismatch)
        );
        let (left, right) = broadcast(
            &array(&[2, 1], &[1.0, 2.0]),
            &array(&[1, 3], &[10.0, 20.0, 30.0]),
        )
        .expect("broadcast");
        assert_eq!(left.shape, vec![2, 3]);
        assert_eq!(left.values, vec![1.0, 1.0, 1.0, 2.0, 2.0, 2.0]);
        assert_eq!(right.values, vec![10.0, 20.0, 30.0, 10.0, 20.0, 30.0]);
    }

    #[test]
    fn map_and_reduce_visit_each_element_once_in_row_major_order() {
        let input = Array {
            shape: vec![3],
            values: vec![1, 2, 3],
        };
        let mut calls = 0;
        let mapped = input
            .map(|value| {
                calls += 1;
                value * 2
            })
            .expect("map");
        assert_eq!(calls, 3);
        assert_eq!(mapped.values, vec![2, 4, 6]);
        let mut order = Vec::new();
        let total = input
            .reduce(0, |acc, value| {
                order.push(*value);
                Ok(acc + value)
            })
            .expect("reduce");
        assert_eq!(order, vec![1, 2, 3]);
        assert_eq!(total, 6);
    }

    #[test]
    fn statistics_return_typed_errors_for_nan_ddof_shape_and_zero_variance() {
        let input = array(&[4], &[1.0, 2.0, 3.0, f64::NAN]);
        assert_eq!(
            mean(
                &input,
                StatsOptions {
                    ignore_nan: true,
                    min_count: 3
                }
            ),
            Ok(2.0)
        );
        assert_eq!(
            mean(
                &input,
                StatsOptions {
                    ignore_nan: true,
                    min_count: 4,
                }
            ),
            Err(StatsError::InsufficientData)
        );
        assert_eq!(
            mean(
                &input,
                StatsOptions {
                    ignore_nan: false,
                    min_count: 1
                }
            ),
            Err(StatsError::NonFiniteInput)
        );
        assert_eq!(
            variance(
                &array(&[3], &[1.0, 2.0, 3.0]),
                VarianceOptions {
                    ignore_nan: false,
                    min_count: 1,
                    delta_degrees: 1,
                }
            ),
            Ok(1.0)
        );
        assert_eq!(
            correlation(
                &array(&[2], &[1.0, 2.0]),
                &array(&[1, 2], &[1.0, 2.0]),
                StatsOptions {
                    ignore_nan: false,
                    min_count: 1
                },
            ),
            Err(StatsError::InvalidShape)
        );
        assert_eq!(
            correlation(
                &array(&[2], &[1.0, 1.0]),
                &array(&[2], &[1.0, 2.0]),
                StatsOptions {
                    ignore_nan: false,
                    min_count: 1
                },
            ),
            Err(StatsError::ZeroVariance)
        );
    }

    #[test]
    fn five_quantile_methods_preserve_interpolation_and_round_half_to_even() {
        let input = array(&[4], &[0.0, 10.0, 20.0, 30.0]);
        assert_eq!(quantile(&input, 0.5, QuantileMethod::Lower), Ok(10.0));
        assert_eq!(quantile(&input, 0.5, QuantileMethod::Higher), Ok(20.0));
        assert_eq!(quantile(&input, 0.5, QuantileMethod::Nearest), Ok(20.0));
        assert_eq!(quantile(&input, 0.5, QuantileMethod::Midpoint), Ok(15.0));
        assert_eq!(quantile(&input, 0.5, QuantileMethod::Linear), Ok(15.0));
        assert_eq!(
            quantile(&input, f64::NAN, QuantileMethod::Linear),
            Err(StatsError::InvalidProbability)
        );
    }

    #[test]
    fn package_result_release_rejects_double_release() {
        let value = unsafe { crate::reml_box_float(1.0) };
        track(value);
        assert!(math_value_release_v1(value));
        assert!(!math_value_release_v1(value));
    }

    #[test]
    fn abi_mean_map_and_reduce_preserve_carriers_and_balance_owners() {
        unsafe {
            let floats = runtime_array(&[3], &[1.0, 2.0, 3.0]);
            let options = runtime_stats_options(false, 1);
            let mean_result = math_mean_v1(floats, options);
            assert!(crate::reml_is_ctor_tag(mean_result, crate::RESULT_TAG_OK));
            assert_eq!(
                crate::reml_unbox_float(crate::reml_adt_payload(mean_result)),
                2.0
            );
            assert!(math_value_release_v1(mean_result));
            assert!(!math_value_release_v1(mean_result));
            crate::dec_ref(options);
            crate::dec_ref(floats);

            let integers = runtime_int_array(&[3], &[1, 2, 3]);
            let map_closure = reml_closure_new(std::ptr::null_mut(), map_callback as *mut c_void);
            MAP_CALLS.store(0, Ordering::SeqCst);
            let mapped = math_map_v1(integers, map_closure);
            assert!(crate::reml_is_ctor_tag(mapped, crate::RESULT_TAG_OK));
            assert_eq!(MAP_CALLS.load(Ordering::SeqCst), 3);
            let mapped_array = crate::reml_adt_payload(mapped);
            let mapped_values = crate::runtime_collect_ptr_list(field(mapped_array, 1));
            assert_eq!(
                mapped_values
                    .iter()
                    .map(|value| crate::reml_unbox_i64(*value))
                    .collect::<Vec<_>>(),
                vec![2, 4, 6]
            );
            assert!(math_value_release_v1(mapped));
            crate::dec_ref(map_closure);

            let initial = crate::reml_box_i64(0);
            let reduce_closure =
                reml_closure_new(std::ptr::null_mut(), reduce_callback as *mut c_void);
            let reducer = crate::runtime_owned_record(vec![initial, reduce_closure]);
            REDUCE_CALLS.store(0, Ordering::SeqCst);
            let reduced = math_reduce_v1(integers, reducer);
            assert!(crate::reml_is_ctor_tag(reduced, crate::RESULT_TAG_OK));
            assert_eq!(REDUCE_CALLS.load(Ordering::SeqCst), 3);
            assert_eq!(crate::reml_unbox_i64(crate::reml_adt_payload(reduced)), 6);
            assert!(math_value_release_v1(reduced));
            crate::dec_ref(reducer);
            crate::dec_ref(integers);
        }
    }

    #[test]
    fn abi_returns_typed_errors_for_invalid_shapes_and_missing_callbacks() {
        unsafe {
            let malformed = runtime_int_array(&[2], &[1]);
            let mapped = math_map_v1(malformed, std::ptr::null_mut());
            assert!(crate::reml_is_ctor_tag(mapped, crate::RESULT_TAG_ERR));
            let error = crate::reml_adt_payload(mapped);
            assert!(crate::reml_is_ctor_tag(
                error,
                stats_error_tag(StatsError::InvalidShape)
            ));
            assert!(math_value_release_v1(mapped));
            crate::dec_ref(malformed);

            let valid = runtime_int_array(&[1], &[1]);
            let reduced = math_reduce_v1(valid, std::ptr::null_mut());
            assert!(crate::reml_is_ctor_tag(reduced, crate::RESULT_TAG_ERR));
            let error = crate::reml_adt_payload(reduced);
            assert!(crate::reml_is_ctor_tag(
                error,
                stats_error_tag(StatsError::CallbackFailure)
            ));
            assert!(math_value_release_v1(reduced));
            crate::dec_ref(valid);
        }
    }
}
