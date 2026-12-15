//! Groups numeric values into histogram buckets.
//!
//! Validates bucket definitions and accumulates counts and sums.
//! The entry point is [`histogram`](fn@crate::numeric::histogram), with [`HistogramBucket`]
//! for the intervals and [`HistogramBucketState`] for totals.

use std::collections::HashSet;

use crate::{
    numeric::error::StatisticsError,
    prelude::{
        collectors::List,
        ensure::{GuardDiagnostic, IntoDiagnostic},
        iter::Iter,
    },
};

/// Diagnostic code for invalid bucket definitions.
const INVALID_BUCKET_CODE: &str = "data.stats.invalid_bucket";
/// Diagnostic code for a value outside all buckets.
const OUT_OF_RANGE_CODE: &str = "math.statistics.out_of_range";

/// Converts histogram errors to the standard diagnostic.
///
/// Provides the histogram APIs with one conversion from `StatisticsError`
/// to `GuardDiagnostic`.
pub fn histogram_error_to_diagnostic(error: StatisticsError) -> GuardDiagnostic {
    error.into_diagnostic()
}

/// Interval definition for the specification's `HistogramBucket`.
///
/// Includes `min` and excludes `max`, except in the final bucket.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::HistogramBucket;
///
/// let bucket = HistogramBucket::new("low", 0.0, 10.0);
/// assert_eq!(bucket.label, "low");
/// assert_eq!(bucket.min, 0.0);
/// assert_eq!(bucket.max, 10.0);
/// ```
///
/// `label` identifies the bucket. The caller must order the ranges from lowest to highest.
///
/// # Notes
///
/// - The `HistogramBucket` owns its label.
/// - It holds no borrowed references.
/// - Thread safety follows `String` and `f64`.
///
/// See also: [`HistogramBucketState`], [`histogram`]
#[derive(Debug, Clone, PartialEq)]
pub struct HistogramBucket {
    /// Bucket label.
    pub label: String,
    /// Inclusive lower bound.
    pub min: f64,
    /// Upper bound, exclusive except for the final bucket.
    pub max: f64,
}

impl HistogramBucket {
    /// Builds a bucket from a label and range.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::numeric::HistogramBucket;
    ///
    /// let bucket = HistogramBucket::new("mid", 5.0, 15.0);
    /// assert_eq!(bucket.label, "mid");
    /// ```
    pub fn new(label: impl Into<String>, min: f64, max: f64) -> Self {
        Self {
            label: label.into(),
            min,
            max,
        }
    }

    /// Checks whether a value falls within the bucket.
    fn contains(&self, value: f64, inclusive_max: bool) -> bool {
        if inclusive_max {
            value >= self.min && value <= self.max
        } else {
            value >= self.min && value < self.max
        }
    }
}

/// Accumulated state for a `HistogramBucket`.
///
/// `count` is the number of values. `sum` is their total, or `None` when empty.
///
/// # Notes
///
/// - The state owns `bucket` and `sum`.
/// - It holds no borrowed references.
/// - Thread safety follows `HistogramBucket` and `f64`.
///
/// See also: [`HistogramBucket`], [`histogram`]
#[derive(Debug, Clone, PartialEq)]
pub struct HistogramBucketState {
    /// Bucket being counted.
    pub bucket: HistogramBucket,
    /// Number of values in the bucket.
    pub count: u64,
    /// Sum of values in the bucket, or `None` when empty.
    pub sum: Option<f64>,
}

impl HistogramBucketState {
    /// Initializes the state for a bucket.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::numeric::{HistogramBucket, HistogramBucketState};
    ///
    /// let bucket = HistogramBucket::new("low", 0.0, 1.0);
    /// let state = HistogramBucketState::new(bucket);
    /// assert_eq!(state.count, 0);
    /// assert!(state.sum.is_none());
    /// ```
    pub fn new(bucket: HistogramBucket) -> Self {
        Self {
            bucket,
            count: 0,
            sum: None,
        }
    }

    /// Adds one value to the state.
    fn record(&mut self, value: f64) {
        self.count = self.count.saturating_add(1);
        self.sum = Some(self.sum.unwrap_or(0.0) + value);
    }
}

/// Builds a histogram from the specified buckets.
///
/// Assigns values to intervals of `[min, max)`, including `max` only for the last bucket.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::{histogram, HistogramBucket};
/// use reml_runtime::prelude::{collectors::List, iter::Iter};
///
/// let values = Iter::from_list(vec![1.0, 2.0, 10.0]);
/// let buckets = List::from_vec(vec![
///     HistogramBucket::new("low", 0.0, 5.0),
///     HistogramBucket::new("high", 5.0, 10.0),
/// ]);
/// let result = histogram(values, buckets).expect("histogram");
/// assert_eq!(result.len(), 2);
/// ```
///
/// # Errors
///
/// - Returns `StatisticsErrorKind::InvalidParameter` if `buckets` is empty.
/// - Returns `StatisticsErrorKind::InvalidParameter` for nonfinite bounds, `min >= max`,
///   duplicate labels, or overlapping ranges.
/// - Returns `StatisticsErrorKind::InvalidParameter` if a range overlaps the preceding range.
/// - Returns `StatisticsErrorKind::InsufficientData` if `values` is empty.
/// - Returns `StatisticsErrorKind::NumericalInstability` if a value is nonfinite.
/// - Returns `StatisticsErrorKind::InvalidParameter` if a value falls outside all buckets.
///
/// # Notes
///
/// - Takes ownership of `values` and `buckets` and collects them internally.
/// - The caller owns the result, which holds no borrowed references.
/// - Thread safety follows `List` and `Iter`.
///
/// See also: [`HistogramBucket`], [`HistogramBucketState`]
pub fn histogram(
    values: Iter<f64>,
    buckets: List<HistogramBucket>,
) -> Result<List<HistogramBucketState>, GuardDiagnostic> {
    if buckets.is_empty() {
        return Err(histogram_error_to_diagnostic(
            StatisticsError::invalid_parameter("histogram requires at least one bucket")
                .with_rule("H-01")
                .with_context_code(INVALID_BUCKET_CODE),
        ));
    }

    let bucket_vec: Vec<HistogramBucket> = buckets.iter().collect();
    validate_buckets(&bucket_vec)?;

    let mut states: Vec<HistogramBucketState> = bucket_vec
        .into_iter()
        .map(HistogramBucketState::new)
        .collect();

    let mut sample_count = 0usize;

    for value in values.into_iter() {
        sample_count += 1;
        if !value.is_finite() {
            return Err(histogram_error_to_diagnostic(
                StatisticsError::numerical_instability(format!(
                    "encountered non-finite value {value} in histogram input"
                ))
                .with_rule("H-05")
                .with_value(value),
            ));
        }

        let len = states.len();
        let mut matched = false;
        for (index, state) in states.iter_mut().enumerate() {
            let inclusive_max = index == len - 1;
            if state.bucket.contains(value, inclusive_max) {
                state.record(value);
                matched = true;
                break;
            }
        }
        if !matched {
            return Err(histogram_error_to_diagnostic(
                StatisticsError::invalid_parameter(format!(
                    "value {value} does not fit any histogram bucket"
                ))
                .with_rule("H-06")
                .with_context_code(OUT_OF_RANGE_CODE)
                .with_value(value),
            ));
        }
    }

    if sample_count == 0 {
        return Err(histogram_error_to_diagnostic(
            StatisticsError::insufficient_data("histogram requires at least one sample value")
                .with_rule("H-07"),
        ));
    }

    Ok(List::from_vec(states))
}

/// Validates the bucket array.
fn validate_buckets(buckets: &[HistogramBucket]) -> Result<(), GuardDiagnostic> {
    let mut last_max = f64::NEG_INFINITY;
    let mut label_set: HashSet<String> = HashSet::new();
    let mut range_set: HashSet<(u64, u64)> = HashSet::new();

    for (index, bucket) in buckets.iter().enumerate() {
        if !bucket.min.is_finite() || !bucket.max.is_finite() {
            return Err(histogram_error_to_diagnostic(
                StatisticsError::invalid_parameter(format!(
                    "bucket `{}` contains non-finite bounds ({}, {})",
                    bucket.label, bucket.min, bucket.max
                ))
                .with_bucket_context(index, bucket.label.clone())
                .with_rule("H-02")
                .with_context_code(INVALID_BUCKET_CODE),
            ));
        }
        if bucket.min >= bucket.max {
            return Err(histogram_error_to_diagnostic(
                StatisticsError::invalid_parameter(format!(
                    "bucket `{}` must satisfy min < max (found {} >= {})",
                    bucket.label, bucket.min, bucket.max
                ))
                .with_bucket_context(index, bucket.label.clone())
                .with_rule("H-02")
                .with_context_code(INVALID_BUCKET_CODE),
            ));
        }
        if index > 0 && bucket.min < last_max {
            return Err(histogram_error_to_diagnostic(
                StatisticsError::invalid_parameter(format!(
                    "bucket `{}` overlaps with previous bucket ({} < previous max {})",
                    bucket.label, bucket.min, last_max
                ))
                .with_bucket_context(index, bucket.label.clone())
                .with_rule("H-03")
                .with_context_code(INVALID_BUCKET_CODE),
            ));
        }
        if !label_set.insert(bucket.label.clone()) {
            return Err(histogram_error_to_diagnostic(
                StatisticsError::invalid_parameter(format!(
                    "bucket label `{}` is duplicated",
                    bucket.label
                ))
                .with_bucket_context(index, bucket.label.clone())
                .with_rule("H-04")
                .with_context_code(INVALID_BUCKET_CODE),
            ));
        }
        let key = (bucket.min.to_bits(), bucket.max.to_bits());
        if !range_set.insert(key) {
            return Err(histogram_error_to_diagnostic(
                StatisticsError::invalid_parameter(format!(
                    "bucket range [{}, {}) is duplicated",
                    bucket.min, bucket.max
                ))
                .with_bucket_context(index, bucket.label.clone())
                .with_rule("H-04")
                .with_context_code(INVALID_BUCKET_CODE),
            ));
        }

        last_max = bucket.max;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn iter_from(values: &[f64]) -> Iter<f64> {
        Iter::from_list(values.to_vec())
    }

    #[test]
    fn histogram_counts_values_and_sum() {
        let buckets = List::from_vec(vec![
            HistogramBucket::new("low", 0.0, 10.0),
            HistogramBucket::new("high", 10.0, 20.0),
        ]);
        let values = iter_from(&[1.5, 2.5, 15.0, 19.5, 10.0]);
        let states = histogram(values, buckets).unwrap();
        let vec = states.to_vec();
        assert_eq!(vec.len(), 2);
        assert_eq!(vec[0].bucket.label, "low");
        assert_eq!(vec[0].count, 2);
        assert!((vec[0].sum.unwrap() - 4.0).abs() < f64::EPSILON);
        assert_eq!(vec[1].bucket.label, "high");
        assert_eq!(vec[1].count, 3);
        assert!((vec[1].sum.unwrap() - 44.5).abs() < f64::EPSILON);
    }

    #[test]
    fn histogram_rejects_overlapping_buckets() {
        let buckets = List::from_vec(vec![
            HistogramBucket::new("a", 0.0, 5.0),
            HistogramBucket::new("b", 4.0, 10.0),
        ]);
        let diag = histogram(iter_from(&[1.0]), buckets).unwrap_err();
        assert_eq!(diag.code, INVALID_BUCKET_CODE);
        assert_eq!(
            diag.audit_metadata
                .get("numeric.statistics.rule")
                .and_then(Value::as_str),
            Some("H-03")
        );
    }

    #[test]
    fn histogram_requires_sample_values() {
        let buckets = List::from_vec(vec![HistogramBucket::new("single", 0.0, 5.0)]);
        let diag = histogram(iter_from(&[]), buckets).unwrap_err();
        assert_eq!(diag.code, "math.statistics.insufficient_data");
    }

    #[test]
    fn histogram_error_helper_preserves_diagnostic_code() {
        let diag = histogram_error_to_diagnostic(
            StatisticsError::invalid_parameter("invalid bucket")
                .with_context_code(INVALID_BUCKET_CODE),
        );
        assert_eq!(diag.code, INVALID_BUCKET_CODE);
    }

    #[test]
    fn std_math_histogram_lane_root_covers_success_and_invalid_bucket() {
        let success_buckets = List::from_vec(vec![
            HistogramBucket::new("low", 0.0, 10.0),
            HistogramBucket::new("high", 10.0, 20.0),
        ]);
        let success_states = histogram(iter_from(&[1.0, 12.0, 18.0]), success_buckets).unwrap();
        let success_vec = success_states.to_vec();
        assert_eq!(success_vec.len(), 2);
        assert_eq!(success_vec[0].count, 1);
        assert_eq!(success_vec[1].count, 2);

        let invalid_buckets = List::from_vec(vec![
            HistogramBucket::new("overlap-a", 0.0, 10.0),
            HistogramBucket::new("overlap-b", 9.0, 20.0),
        ]);
        let diag = histogram(iter_from(&[1.0]), invalid_buckets).unwrap_err();
        assert_eq!(diag.code, INVALID_BUCKET_CODE);
        assert_eq!(
            diag.audit_metadata
                .get("numeric.statistics.rule")
                .and_then(Value::as_str),
            Some("H-03")
        );
        assert_eq!(
            diag.audit_metadata
                .get("numeric.statistics.bucket_label")
                .and_then(Value::as_str),
            Some("overlap-b")
        );
    }
}
