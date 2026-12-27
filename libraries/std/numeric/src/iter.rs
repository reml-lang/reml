//! Iterator helpers and basic numeric computations.
//!
//! Supports moving averages and z-scores over `Iter<f64>`.

use std::mem;

use reml_contracts::float_math::series::RollingAverage;

use crate::numeric::effects;
use crate::prelude::iter::Iter;

/// Builds a lazy iterator of moving averages over the last `window` values.
///
/// The returned iterator consumes the input and emits an average after the first full window.
/// Returns an empty iterator for a zero window size.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::rolling_average;
/// use reml_runtime::prelude::iter::Iter;
///
/// let values = Iter::from_list(vec![1.0, 2.0, 3.0, 4.0]);
/// let outcome = rolling_average(3, values).collect_vec().expect("collect ok");
/// assert_eq!(outcome.value().as_slice(), &[2.0, 3.0]);
/// ```
///
/// # Notes
///
/// - The returned `Iter<f64>` takes ownership of `values`.
/// - Value lifetimes follow ownership without retaining input borrows.
/// - Thread safety follows `Iter<f64>`.
///
/// A nonfinite input yields NaN for that average and all subsequent averages.
///
/// See also: [`Iter::scan`], [`crate::numeric::mean`]
pub fn rolling_average(window: usize, values: Iter<f64>) -> Iter<f64> {
    let Some(state) = RollingAverage::new(window) else {
        return Iter::empty();
    };
    effects::record_mem_copy(window.saturating_mul(mem::size_of::<f64>()));
    values.scan(state, move |state, value| state.push(value))
}

/// Computes the z-score using a mean and standard deviation.
///
/// Returns `None` if `stddev <= 0`, any input is nonfinite, or the computation becomes nonfinite.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::z_score;
///
/// let score = z_score(50.0, 40.0, 5.0).expect("z-score");
/// assert!((score - 2.0).abs() < 1e-9);
/// ```
///
/// # Notes
///
/// - Inputs are copied by value.
/// - Returns an `f64` by value.
/// - Thread safety follows `f64`.
///
/// See also: [`rolling_average`]
pub fn z_score(value: f64, mean: f64, stddev: f64) -> Option<f64> {
    if stddev <= 0.0 || !stddev.is_finite() {
        return None;
    }
    let delta = value - mean;
    if !delta.is_finite() {
        return None;
    }
    let score = delta / stddev;
    if score.is_finite() {
        Some(score)
    } else {
        None
    }
}
