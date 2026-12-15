//! Advanced statistics utilities for `std.math`.
//!
//! Implements quantiles, Pearson correlation, and simple linear regression
//! for the public API when the `numeric` feature is enabled.

use std::mem;

use ordered_float::OrderedFloat;
use reml_contracts::float_math::{
    is_quantile_probability, pearson, sorted_linear_quantile, PearsonError,
};

use crate::prelude::{
    collectors::{List, Map},
    iter::Iter,
};

use super::{effects, StatisticsError};

/// Diagnostic context code for `quantiles`.
const QUANTILE_CONTEXT: &str = "math.statistics.quantiles";
/// Diagnostic context code for `correlation`.
const CORRELATION_CONTEXT: &str = "math.statistics.correlation";
/// Diagnostic context code for `linear_regression`.
const REGRESSION_CONTEXT: &str = "math.statistics.linear_regression";

/// Quantile point used as a `Map` key.
pub type QuantilePoint = OrderedFloat<f64>;

/// Linear regression model returned by the statistics API.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinearModel {
    /// Slope of the regression line `y = slope * x + intercept`.
    pub slope: f64,
    /// Intercept of the regression line `y = slope * x + intercept`.
    pub intercept: f64,
    /// Coefficient of determination in the range `0.0..=1.0`.
    pub r_squared: f64,
}

impl LinearModel {
    /// Predicts the value for a given `x`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::numeric::statistics::LinearModel;
    ///
    /// let model = LinearModel {
    ///     slope: 2.0,
    ///     intercept: 1.0,
    ///     r_squared: 0.9,
    /// };
    /// assert_eq!(model.predict(3.0), 7.0);
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies `self` by value.
    /// - Returns an `f64` by value.
    /// - Thread safety follows `LinearModel`.
    pub fn predict(&self, x: f64) -> f64 {
        self.slope.mul_add(x, self.intercept)
    }
}

/// Computes multiple quantiles.
///
/// Accepts finite quantile points within `0.0..=1.0` and returns their values in a `Map`.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::statistics::quantiles;
/// use reml_runtime::prelude::{collectors::List, iter::Iter};
///
/// let samples = Iter::from_list(vec![10.0, 20.0, 30.0]);
/// let points = List::from_vec(vec![0.5]);
/// let result = quantiles(samples, points).expect("quantiles");
/// assert_eq!(result.len(), 1);
/// ```
///
/// # Errors
///
/// - Returns `StatisticsErrorKind::InsufficientData` if `values` is empty.
/// - Returns `StatisticsErrorKind::InvalidParameter` if `points` is empty.
/// - Nonfinite data produces `StatisticsErrorKind::NonFiniteInput`.
/// - Nonfinite or out-of-range quantile points produce `StatisticsErrorKind::InvalidParameter`.
///
/// # Notes
///
/// - Consumes the inputs, collects the values and points, and sorts the data.
/// - The caller owns the result, which holds no borrowed references.
/// - Thread safety follows `Map` and `OrderedFloat`.
pub fn quantiles(
    values: Iter<f64>,
    points: List<f64>,
) -> Result<Map<QuantilePoint, f64>, StatisticsError> {
    let mut samples: Vec<f64> = values.into_iter().collect();
    if samples.is_empty() {
        return Err(
            StatisticsError::insufficient_data("quantiles requires at least one sample")
                .with_context_code(QUANTILE_CONTEXT),
        );
    }
    for &value in &samples {
        if !value.is_finite() {
            return Err(
                StatisticsError::non_finite_input("quantiles input must be finite", value)
                    .with_context_code(QUANTILE_CONTEXT),
            );
        }
    }
    effects::record_mem_copy(samples.len().saturating_mul(mem::size_of::<f64>()));
    samples.sort_by(|a, b| a.total_cmp(b));

    let mut query_points: Vec<f64> = points.iter().collect();
    if query_points.is_empty() {
        return Err(StatisticsError::invalid_parameter(
            "quantiles requires at least one percentile point",
        )
        .with_context_code(QUANTILE_CONTEXT));
    }
    for &point in &query_points {
        if !is_quantile_probability(point) {
            return Err(StatisticsError::invalid_parameter(format!(
                "percentile point {point} must be finite and within [0, 1]"
            ))
            .with_context_code(QUANTILE_CONTEXT));
        }
    }
    effects::record_mem_copy(query_points.len().saturating_mul(mem::size_of::<f64>()));
    query_points.sort_by(|a, b| a.total_cmp(b));

    let mut result = Map::new();
    for point in query_points {
        let value = sorted_linear_quantile(&samples, point);
        result = result.insert(OrderedFloat::from(point), value);
    }
    Ok(result)
}

/// Converts `quantiles` results to a sequence of entries with `Float` keys.
///
/// For callers that need the `Map<Float, Float>` contract, converts `QuantilePoint`
/// keys (`OrderedFloat<f64>`) into a `List` of `(Float, Float)` pairs.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::statistics::quantiles_as_float_entries;
/// use reml_runtime::prelude::{collectors::List, iter::Iter};
///
/// let samples = Iter::from_list(vec![10.0, 20.0, 30.0]);
/// let points = List::from_vec(vec![0.5]);
/// let entries = quantiles_as_float_entries(samples, points).expect("quantiles");
/// assert_eq!(entries.len(), 1);
/// ```
///
/// # Errors
///
/// - Returns the same errors as [`quantiles`].
///
/// # Notes
///
/// - Consumes the inputs and collects and sorts data as `quantiles` does.
/// - Preserves ascending map key order in the returned `List<(f64, f64)>`.
/// - Thread safety follows `List`.
///
/// See also: [`quantiles`], [`QuantilePoint`]
pub fn quantiles_as_float_entries(
    values: Iter<f64>,
    points: List<f64>,
) -> Result<List<(f64, f64)>, StatisticsError> {
    let quantile_map = quantiles(values, points)?;
    let entries = quantile_map
        .into_map()
        .into_iter()
        .map(|(point, value)| (point.into_inner(), value))
        .collect();
    Ok(List::from_vec(entries))
}

/// Computes the Pearson correlation coefficient for two sequences.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::statistics::correlation;
/// use reml_runtime::prelude::iter::Iter;
///
/// let x = Iter::from_list(vec![1.0, 2.0, 3.0]);
/// let y = Iter::from_list(vec![2.0, 4.0, 6.0]);
/// let corr = correlation(x, y).expect("correlation");
/// assert!((corr - 1.0).abs() < 1e-9);
/// ```
///
/// # Errors
///
/// - Returns `LengthMismatch` for different lengths and `InsufficientData` for fewer than two pairs.
/// - Returns `NonFiniteInput` for NaN or infinity and `ZeroVariance` for a constant sequence.
/// - Returns `NumericalInstability` if arithmetic cannot produce a finite coefficient.
///
/// # Notes
///
/// - Takes ownership of `x` and `y` and consumes both iterators.
/// - Returns an `f64` by value.
/// - Thread safety follows `Iter`.
pub fn correlation(x: Iter<f64>, y: Iter<f64>) -> Result<f64, StatisticsError> {
    let mut x_iter = x.into_iter();
    let mut y_iter = y.into_iter();

    let mut pairs = Vec::new();
    loop {
        match (x_iter.next(), y_iter.next()) {
            (Some(x), Some(y)) => {
                if !x.is_finite() || !y.is_finite() {
                    return Err(StatisticsError::non_finite_input(
                        "correlation input must be finite",
                        if !x.is_finite() { x } else { y },
                    )
                    .with_context_code(CORRELATION_CONTEXT));
                }
                pairs.push((x, y));
            }
            (None, None) => break,
            (Some(_), None) | (None, Some(_)) => {
                return Err(StatisticsError::length_mismatch(
                    "correlation requires iterators with equal length",
                )
                .with_context_code(CORRELATION_CONTEXT));
            }
        }
    }

    pearson(&pairs).map_err(|reason| {
        match reason {
            PearsonError::InsufficientData => {
                StatisticsError::insufficient_data("correlation requires at least two pairs")
            }
            PearsonError::ZeroVariance => {
                StatisticsError::zero_variance("correlation requires both sequences to vary")
            }
            PearsonError::NumericalInstability => StatisticsError::numerical_instability(
                "correlation could not produce a finite coefficient",
            ),
        }
        .with_context_code(CORRELATION_CONTEXT)
    })
}

/// Fits a simple linear regression model.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::statistics::linear_regression;
/// use reml_runtime::prelude::iter::Iter;
///
/// let points = Iter::from_list(vec![(1.0, 2.0), (2.0, 4.0), (3.0, 6.1)]);
/// let model = linear_regression(points).expect("linear_regression");
/// assert!(model.r_squared > 0.99);
/// ```
///
/// # Errors
///
/// - Returns `StatisticsErrorKind::InsufficientData` for fewer than two samples.
/// - Returns `StatisticsErrorKind::NonFiniteInput` if `x` or `y` contains NaN or infinity.
/// - Returns `StatisticsErrorKind::InvalidParameter` if the regression line would be vertical.
///
/// # Notes
///
/// - Consumes `points` and aggregates them internally.
/// - The returned [`LinearModel`] is a value with no borrowed references.
/// - Thread safety follows `LinearModel`.
pub fn linear_regression(points: Iter<(f64, f64)>) -> Result<LinearModel, StatisticsError> {
    let mut count = 0usize;
    let mut sum_x = 0.0;
    let mut sum_y = 0.0;
    let mut sum_xx = 0.0;
    let mut sum_yy = 0.0;
    let mut sum_xy = 0.0;

    for (x, y) in points.into_iter() {
        if !x.is_finite() || !y.is_finite() {
            return Err(StatisticsError::non_finite_input(
                "linear_regression input must be finite",
                if !x.is_finite() { x } else { y },
            )
            .with_context_code(REGRESSION_CONTEXT));
        }
        count += 1;
        sum_x += x;
        sum_y += y;
        sum_xx += x * x;
        sum_yy += y * y;
        sum_xy += x * y;
    }

    if count < 2 {
        return Err(StatisticsError::insufficient_data(
            "linear_regression requires at least two samples",
        )
        .with_context_code(REGRESSION_CONTEXT));
    }

    let n = count as f64;
    let denominator = n * sum_xx - sum_x * sum_x;
    let y_variation = n * sum_yy - sum_y * sum_y;
    if !denominator.is_finite()
        || !y_variation.is_finite()
        || denominator < 0.0
        || y_variation < 0.0
    {
        return Err(StatisticsError::numerical_instability(
            "linear_regression variance could not be computed",
        )
        .with_context_code(REGRESSION_CONTEXT));
    }
    if denominator == 0.0 {
        return Err(StatisticsError::invalid_parameter(
            "linear_regression cannot fit a vertical line",
        )
        .with_context_code(REGRESSION_CONTEXT));
    }

    let numerator = n * sum_xy - sum_x * sum_y;
    let slope = numerator / denominator;
    if !slope.is_finite() {
        return Err(StatisticsError::numerical_instability(
            "linear_regression slope became non-finite",
        )
        .with_context_code(REGRESSION_CONTEXT));
    }
    let intercept = (sum_y - slope * sum_x) / n;
    if !intercept.is_finite() {
        return Err(StatisticsError::numerical_instability(
            "linear_regression intercept became non-finite",
        )
        .with_context_code(REGRESSION_CONTEXT));
    }

    let r = if y_variation == 0.0 {
        0.0
    } else {
        ((numerator / denominator.sqrt()) / y_variation.sqrt()).clamp(-1.0, 1.0)
    };
    let r_squared = r * r;

    Ok(LinearModel {
        slope,
        intercept,
        r_squared,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::numeric::{take_numeric_effects_snapshot, StatisticsErrorKind};
    use crate::prelude::collectors::List;
    use crate::prelude::iter::Iter;

    fn iter_from(values: &[f64]) -> Iter<f64> {
        Iter::from_list(values.to_vec())
    }

    #[test]
    fn quantiles_returns_expected_percentiles() {
        let samples = iter_from(&[10.0, 30.0, 20.0, 40.0, 50.0]);
        let points = List::from_vec(vec![0.25, 0.50, 0.95, 0.50, 0.0, 1.0]);
        let result = quantiles(samples, points).expect("quantiles succeeded");
        assert_eq!(result.len(), 5);
        assert_eq!(result.get(&OrderedFloat::from(0.0)), Some(&10.0));
        assert_eq!(result.get(&OrderedFloat::from(1.0)), Some(&50.0));
        let median = result.get(&OrderedFloat::from(0.5)).copied().unwrap();
        assert!((median - 30.0).abs() < 1e-9);

        let effects = take_numeric_effects_snapshot();
        assert!(effects.mem, "quantiles should record effect {{mem}}");
        assert!(
            effects.mem_bytes >= 5 * mem::size_of::<f64>(),
            "mem_bytes should reflect sample allocation"
        );
    }

    #[test]
    fn std_math_quantiles_lane_root() {
        let samples = iter_from(&[10.0, 20.0, 30.0, 40.0]);
        let points = List::from_vec(vec![0.50, 0.75]);
        let result = quantiles(samples, points).expect("quantiles lane root");
        assert_eq!(result.len(), 2);
        let p50 = result.get(&OrderedFloat::from(0.5)).copied().unwrap();
        let p75 = result.get(&OrderedFloat::from(0.75)).copied().unwrap();
        assert!((p50 - 25.0).abs() < 1e-9);
        assert!((p75 - 32.5).abs() < 1e-9);
    }

    #[test]
    fn quantiles_entries_support_float_key_consumers() {
        let samples = iter_from(&[10.0, 20.0, 30.0, 40.0]);
        let points = List::from_vec(vec![0.50, 0.75]);
        let entries =
            quantiles_as_float_entries(samples, points).expect("quantiles entries succeeded");

        assert_eq!(entries.len(), 2);
        let pairs: Vec<(f64, f64)> = entries.iter().collect();
        assert!((pairs[0].0 - 0.5).abs() < 1e-9);
        assert!((pairs[1].0 - 0.75).abs() < 1e-9);
    }

    #[test]
    fn correlation_detects_relationship() {
        let x = iter_from(&[1.0, 2.0, 3.0, 4.0]);
        let y = iter_from(&[2.0, 4.0, 6.0, 8.0]);
        let corr = correlation(x, y).expect("correlation succeeded");
        assert!((corr - 1.0).abs() < 1e-9);
    }

    #[test]
    fn linear_regression_produces_reasonable_model() {
        let points = Iter::from_list(vec![(1.0, 2.0), (2.0, 4.1), (3.0, 6.2), (4.0, 8.2)]);
        let model = linear_regression(points).expect("linear_regression succeeded");
        assert!((model.slope - 2.06).abs() < 0.05);
        assert!(model.r_squared > 0.99);
        let predicted = model.predict(5.0);
        assert!((predicted - 10.3).abs() < 0.2);
    }

    #[test]
    fn correlation_rejects_mismatched_len() {
        let err = correlation(iter_from(&[1.0, 2.0]), iter_from(&[3.0]))
            .expect_err("length mismatch should error");
        assert_eq!(err.kind, StatisticsErrorKind::LengthMismatch);
    }

    #[test]
    fn std_math_correlation_lane_root() {
        let success = correlation(iter_from(&[1.0, 2.0, 3.0]), iter_from(&[2.0, 4.0, 6.0]))
            .expect("correlation lane root success");
        assert!((success - 1.0).abs() < 1e-9);

        let mismatch = correlation(iter_from(&[1.0, 2.0]), iter_from(&[3.0]))
            .expect_err("correlation lane root mismatch");
        assert_eq!(mismatch.kind, StatisticsErrorKind::LengthMismatch);

        let insufficient = correlation(iter_from(&[1.0]), iter_from(&[2.0]))
            .expect_err("correlation lane root insufficient");
        assert_eq!(insufficient.kind, StatisticsErrorKind::InsufficientData);
    }

    #[test]
    fn std_math_linear_regression_lane_root() {
        let success = linear_regression(Iter::from_list(vec![(1.0, 2.0), (2.0, 4.1), (3.0, 6.2)]))
            .expect("linear_regression lane root success");
        assert!((success.slope - 2.1).abs() < 0.1);
        assert!(success.r_squared > 0.99);

        let insufficient = linear_regression(Iter::from_list(vec![(1.0, 2.0)]))
            .expect_err("linear_regression lane root insufficient");
        assert_eq!(insufficient.kind, StatisticsErrorKind::InsufficientData);

        let vertical = linear_regression(Iter::from_list(vec![(1.0, 2.0), (1.0, 4.0)]))
            .expect_err("linear_regression lane root vertical");
        assert_eq!(vertical.kind, StatisticsErrorKind::InvalidParameter);
    }
}
