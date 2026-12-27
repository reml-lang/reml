//! Groups numeric values into histogram buckets.
//!
//! Validates bucket definitions and accumulates counts and sums.
//! The entry point is [`histogram`](fn@crate::numeric::histogram), with [`HistogramBucket`]
//! for the intervals and [`HistogramBucketState`] for totals.

use reml_contracts::float_math::series::{Bucket, BucketCount, HistogramCounter};

use crate::{
    numeric::error::StatisticsError,
    prelude::{
        collectors::List,
        ensure::{GuardDiagnostic, IntoDiagnostic},
        iter::Iter,
    },
};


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
    let count = || -> Result<Vec<HistogramBucketState>, StatisticsError> {
        let buckets = buckets
            .iter()
            .map(|HistogramBucket { label, min, max }| Bucket { label, min, max })
            .collect();
        let mut counter = HistogramCounter::new(buckets)?;
        for value in values.into_iter() {
            counter.push(value)?;
        }
        let states = counter.finish()?;
        Ok(states
            .into_iter()
            .map(|BucketCount { bucket, count, sum }| HistogramBucketState {
                bucket: HistogramBucket::new(bucket.label, bucket.min, bucket.max),
                count,
                sum,
            })
            .collect())
    };
    count()
        .map(List::from_vec)
        .map_err(histogram_error_to_diagnostic)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    const INVALID_BUCKET_CODE: &str = "data.stats.invalid_bucket";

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
