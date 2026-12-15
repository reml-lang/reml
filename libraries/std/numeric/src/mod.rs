//! Traits and basic statistical utilities
//! for the `std.math` specification.
//! Follows the specification and currently focuses on floating-point types.
//! The `numeric` feature also enables the optional numeric ABI providers.
//! The `decimal` feature adds the decimal and finance APIs.

/// Numeric operations for arbitrary-precision decimals.
#[cfg(feature = "decimal")]
pub mod decimal;
/// Internal effect tracking for numeric operations, primarily memory use.
mod effects;
/// Error types for numeric APIs.
pub mod error;
/// Financial numeric utilities.
#[cfg(feature = "decimal")]
pub mod finance;
/// Converts numeric sequences to histograms.
pub mod histogram;
/// Internal iterator helpers for numeric statistics.
mod iter;
/// Rounding and precision utilities.
pub mod precision;
/// Statistical utilities including correlation and regression.
pub mod statistics;
#[cfg(feature = "decimal")]
pub use decimal::Decimal;

use std::cmp::Ordering;
use std::collections::HashMap;
use std::hash::Hash;
use std::mem;
use std::ops::{Add, Div, Mul, Sub};

#[cfg(feature = "bigint")]
use num_bigint::{BigInt, BigUint};
#[cfg(feature = "ratio")]
use num_rational::BigRational;

use crate::prelude::iter::{EffectLabels, Iter};

pub use error::{NumericError, NumericErrorKind, StatisticsError, StatisticsErrorKind};
#[cfg(feature = "decimal")]
pub use finance::{compound_interest, currency_add, net_present_value, CurrencyCode};
pub use histogram::{
    histogram, histogram_error_to_diagnostic, HistogramBucket, HistogramBucketState,
};
pub use iter::{rolling_average, z_score};
pub use precision::{round_to, truncate_to, with_precision, Precision};
pub use statistics::{
    correlation, linear_regression, quantiles, quantiles_as_float_entries, LinearModel,
    QuantilePoint,
};

/// Basic numeric trait for `std.math`.
///
/// Minimal shared operations for integers, floating-point types, and arbitrary-precision types.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::Numeric;
///
/// assert_eq!(<i32 as Numeric>::zero(), 0);
/// assert_eq!(<i32 as Numeric>::one(), 1);
/// assert_eq!(<i32 as Numeric>::abs(-3), 3);
/// assert_eq!(<i32 as Numeric>::clamp(10, 0, 5), 5);
/// ```
///
/// # Notes
///
/// - Methods consume values. Clone a value if it is needed afterward.
/// - Values have no lifetime requirements.
/// - Thread safety depends on the implementing type.
///
/// See also: [`Floating`]
pub trait Numeric: PartialOrd + Clone {
    /// Returns the additive identity.
    fn zero() -> Self;
    /// Returns the multiplicative identity.
    fn one() -> Self;
    /// Returns the absolute value.
    fn abs(self) -> Self;
    /// Clamps the value to `min..=max`.
    fn clamp(self, min: Self, max: Self) -> Self;
}

/// Extends the `std.math` contract for statistical operations.
///
/// Requires comparisons that include NaN and infinity and conversions involving `usize` and `f64`.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::Floating;
///
/// let value = 1.5f64;
/// assert!(!value.is_nan());
/// assert_eq!(<f64 as Floating>::from_usize(2), 2.0);
/// assert!(<f64 as Floating>::try_from_f64(0.25).is_some());
/// assert_eq!(value.total_cmp(&2.0), std::cmp::Ordering::Less);
/// ```
///
/// # Notes
///
/// - Operations copy or move values without retaining borrows.
/// - Values have no lifetime requirements.
/// - Thread safety depends on the implementing type.
/// - `total_cmp` implements a total order that includes NaN.
///
/// See also: [`Numeric`], [`percentile`]
pub trait Floating:
    Numeric
    + Clone
    + PartialOrd
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + Div<Output = Self>
{
    /// Converts a `usize` to this type.
    fn from_usize(value: usize) -> Self;
    /// Checks the `f64` conversion and returns `None` for nonfinite values.
    fn try_from_f64(value: f64) -> Option<Self>;
    /// Converts to `f64`.
    fn to_f64(&self) -> f64;
    /// Checks whether the value is NaN.
    fn is_nan(&self) -> bool;
    /// Checks whether the value is infinite.
    fn is_infinite(&self) -> bool;
    /// Compares the values in a total order that includes NaN.
    fn total_cmp(&self, other: &Self) -> Ordering;
}

/// Compatibility name for `Floating`.
///
/// The specification uses `OrderedFloat`, which refers to the same contract during migration.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::{Floating, OrderedFloat};
///
/// fn requires_ordered_float<T: OrderedFloat>(_value: T) {}
/// requires_ordered_float(1.0f64);
///
/// let value = 1.0f64;
/// assert!(<f64 as Floating>::try_from_f64(value).is_some());
/// ```
///
/// # Notes
///
/// - Exposes the same contract as [`Floating`].
/// - Automatically implemented for every `T: Floating`.
/// - Thread safety depends on the underlying type.
///
/// See also: [`Floating`]
pub trait OrderedFloat: Floating {}

impl<T> OrderedFloat for T where T: Floating {}

/// Linearly interpolates between two points.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::lerp;
///
/// let value = lerp(0.0f64, 10.0, 0.5);
/// assert!((value - 5.0).abs() < 1e-9);
/// ```
///
/// # Notes
///
/// - Takes values by copy or move.
/// - The result retains no borrowed data.
/// - Thread safety depends on the implementation of `T`.
///
/// See also: [`Floating`]
pub fn lerp<T>(start: T, end: T, t: T) -> T
where
    T: Floating,
{
    let span = end - start.clone();
    start + span * t
}

/// Clamps a value to `min..=max`.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::clamp;
///
/// assert_eq!(clamp(10_i32, 0, 5), 5);
/// assert_eq!(clamp(2.5_f64, 0.0, 2.0), 2.0);
/// ```
///
/// # Notes
///
/// - Consumes its arguments by value.
/// - The result retains no borrowed data.
/// - Thread safety depends on the implementation of `T`.
///
/// See also: [`Numeric::clamp`]
pub fn clamp<T>(value: T, min: T, max: T) -> T
where
    T: Numeric,
{
    value.clamp(min, max)
}

/// Computes the mean using Welford's algorithm.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::mean;
/// use reml_runtime::prelude::iter::Iter;
///
/// let iter = Iter::from_list(vec![1.0f64, 2.0, 3.0]);
/// let avg = mean(iter).unwrap();
/// assert!((avg - 2.0).abs() < 1e-9);
/// ```
///
/// # Notes
///
/// - Consumes the `Iter<T>`.
/// - The result retains no borrowed data.
/// - Thread safety depends on `T` and the implementation of `Iter<T>`.
///
/// See also: [`variance`], [`IterNumericExt::mean`]
pub fn mean<T>(iter: Iter<T>) -> Option<T>
where
    T: Floating,
{
    let (count, mean) = iter
        .try_fold(
            (0usize, T::zero()),
            |(count, mean), value| -> Result<_, ()> {
                let new_count = count + 1;
                let count_t = T::from_usize(new_count);
                let delta = value - mean.clone();
                let next_mean = mean + delta / count_t;
                Ok((new_count, next_mean))
            },
        )
        .ok()?;
    if count == 0 {
        None
    } else {
        Some(mean)
    }
}

/// Computes the population variance using Welford's algorithm.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::variance;
/// use reml_runtime::prelude::iter::Iter;
///
/// let iter = Iter::from_list(vec![1.0f64, 2.0, 3.0, 4.0]);
/// let var = variance(iter).unwrap();
/// assert!((var - 1.25).abs() < 1e-9);
/// ```
///
/// # Notes
///
/// - Consumes the `Iter<T>`.
/// - The result retains no borrowed data.
/// - Thread safety depends on `T` and the implementation of `Iter<T>`.
///
/// See also: [`mean`], [`IterNumericExt::variance`]
pub fn variance<T>(iter: Iter<T>) -> Option<T>
where
    T: Floating,
{
    let (count, _mean, m2) = iter
        .try_fold(
            (0usize, T::zero(), T::zero()),
            |(count, mean, m2), value| -> Result<_, ()> {
                let new_count = count + 1;
                let count_t = T::from_usize(new_count);
                let delta = value.clone() - mean.clone();
                let updated_mean = mean + delta.clone() / count_t;
                let delta2 = value - updated_mean.clone();
                let updated_m2 = m2 + delta * delta2;
                Ok((new_count, updated_mean, updated_m2))
            },
        )
        .ok()?;
    if count < 2 {
        return None;
    }
    let denom = T::from_usize(count);
    Some(m2 / denom)
}

/// Computes a percentile using the nearest-rank method with linear interpolation.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::percentile;
/// use reml_runtime::prelude::iter::Iter;
///
/// let iter = Iter::from_list(vec![10.0f64, 30.0, 20.0, 40.0]);
/// let p = percentile(iter, 0.5).unwrap();
/// assert!((p - 25.0).abs() < 1e-9);
/// ```
///
/// # Notes
///
/// - Consumes the `Iter<T>` and allocates and sorts a `Vec<T>`.
/// - Copies or moves values without retaining borrows.
/// - Thread safety depends on `T` and the implementation of `Iter<T>`.
///
/// See also: [`quantiles`], [`IterNumericExt::percentile`]
pub fn percentile<T>(iter: Iter<T>, percentile: T) -> Option<T>
where
    T: Floating,
{
    if percentile.is_nan() {
        return None;
    }
    let mut values: Vec<T> = iter.into_iter().collect();
    if values.is_empty() {
        return None;
    }
    if values.len() == 1 {
        return values.first().cloned();
    }
    effects::record_mem_copy(values.len().saturating_mul(mem::size_of::<T>()));
    values.sort_by(|a, b| a.total_cmp(b));
    let p = percentile.clamp(T::zero(), T::one()).to_f64();
    let steps = (values.len() - 1) as f64;
    let rank = p * steps;
    let lower = rank.floor();
    let upper = rank.ceil();
    if lower == upper {
        return values.get(lower as usize).cloned();
    }
    let lower_value = values[lower as usize].clone();
    let upper_value = values[upper as usize].clone();
    let weight = T::try_from_f64(rank - lower)?;
    let span = upper_value.clone() - lower_value.clone();
    Some(lower_value + span * weight)
}

/// Computes the median, taking the lower middle value for even-sized inputs.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::median;
/// use reml_runtime::prelude::iter::Iter;
///
/// let iter = Iter::from_list(vec![1, 4, 2, 3]);
/// assert_eq!(median(iter), Some(2));
/// ```
///
/// # Notes
///
/// - Consumes the `Iter<T>` and allocates and sorts a `Vec<T>`.
/// - Copies or moves values without retaining borrows.
/// - Thread safety depends on `T` and the implementation of `Iter<T>`.
///
/// See also: [`percentile`], [`IterNumericExt::median`]
pub fn median<T>(iter: Iter<T>) -> Option<T>
where
    T: Numeric + PartialOrd + Clone,
{
    let mut values: Vec<T> = iter.into_iter().collect();
    if values.is_empty() {
        return None;
    }
    effects::record_mem_copy(values.len().saturating_mul(mem::size_of::<T>()));
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    let mid = values.len() / 2;
    if values.len().is_multiple_of(2) {
        values.get(mid - 1).cloned()
    } else {
        values.get(mid).cloned()
    }
}

/// Returns the mode. Ties are resolved by first occurrence.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::mode;
/// use reml_runtime::prelude::iter::Iter;
///
/// let iter = Iter::from_list(vec![3, 1, 3, 2, 2, 3]);
/// assert_eq!(mode(iter), Some(3));
/// ```
///
/// # Notes
///
/// - Consumes the `Iter<T>` and counts frequencies in a `HashMap`.
/// - Copies or moves values without retaining borrows.
/// - Thread safety depends on `T` and the implementation of `Iter<T>`.
///
/// See also: [`median`], [`IterNumericExt::mode`]
pub fn mode<T>(iter: Iter<T>) -> Option<T>
where
    T: Numeric + Eq + Hash + Clone,
{
    let mut counts: HashMap<T, (usize, usize)> = HashMap::new();
    let mut best_value: Option<T> = None;
    let mut best_count = 0usize;
    let mut best_first_seen = usize::MAX;

    for (index, value) in iter.into_iter().enumerate() {
        let entry = counts.entry(value.clone()).or_insert((0, index));
        entry.0 += 1;
        let count = entry.0;
        let first_seen = entry.1;
        if count > best_count || (count == best_count && first_seen < best_first_seen) {
            best_count = count;
            best_first_seen = first_seen;
            best_value = Some(value);
        }
    }

    best_value
}

/// Returns the minimum and maximum as a pair.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::range;
/// use reml_runtime::prelude::iter::Iter;
///
/// let iter = Iter::from_list(vec![3, 1, 5, 2]);
/// assert_eq!(range(iter), Some((1, 5)));
/// ```
///
/// # Notes
///
/// - Consumes the `Iter<T>`.
/// - The result retains no borrowed data.
/// - Thread safety depends on `T` and the implementation of `Iter<T>`.
///
/// See also: [`median`], [`IterNumericExt::range`]
pub fn range<T>(iter: Iter<T>) -> Option<(T, T)>
where
    T: Numeric + Ord + Clone,
{
    let mut iterator = iter.into_iter();
    let first = iterator.next()?;
    let mut min_value = first.clone();
    let mut max_value = first;
    for value in iterator {
        if value < min_value {
            min_value = value.clone();
        }
        if value > max_value {
            max_value = value.clone();
        }
    }
    Some((min_value, max_value))
}

/// Numeric extension methods for `Iter<T>`.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::IterNumericExt;
/// use reml_runtime::prelude::iter::Iter;
///
/// let iter = Iter::from_list(vec![2.0f64, 4.0, 6.0]);
/// let mean_value = iter.clone().mean().unwrap();
/// assert!((mean_value - 4.0).abs() < 1e-9);
/// ```
///
/// # Notes
///
/// - Each method consumes the iterator.
/// - The result retains no borrowed data.
/// - Thread safety depends on `T` and the implementation of `Iter<T>`.
///
/// See also: [`mean`], [`variance`], [`percentile`]
pub trait IterNumericExt<T>: Sized {
    /// Computes the mean of the iterator.
    fn mean(self) -> Option<T>
    where
        T: Floating;
    /// Computes the variance of the iterator.
    fn variance(self) -> Option<T>
    where
        T: Floating;
    /// Computes a percentile of the iterator.
    fn percentile(self, percentile: T) -> Option<T>
    where
        T: Floating;
    /// Computes the median of the iterator.
    fn median(self) -> Option<T>
    where
        T: Numeric + PartialOrd + Clone;
    /// Computes the mode of the iterator.
    fn mode(self) -> Option<T>
    where
        T: Numeric + Eq + Hash + Clone;
    /// Computes the minimum and maximum of the iterator.
    fn range(self) -> Option<(T, T)>
    where
        T: Numeric + Ord + Clone;
}

impl<T> IterNumericExt<T> for Iter<T> {
    fn mean(self) -> Option<T>
    where
        T: Floating,
    {
        crate::numeric::mean(self)
    }

    fn variance(self) -> Option<T>
    where
        T: Floating,
    {
        crate::numeric::variance(self)
    }

    fn percentile(self, percentile: T) -> Option<T>
    where
        T: Floating,
    {
        crate::numeric::percentile(self, percentile)
    }

    fn median(self) -> Option<T>
    where
        T: Numeric + PartialOrd + Clone,
    {
        crate::numeric::median(self)
    }

    fn mode(self) -> Option<T>
    where
        T: Numeric + Eq + Hash + Clone,
    {
        crate::numeric::mode(self)
    }

    fn range(self) -> Option<(T, T)>
    where
        T: Numeric + Ord + Clone,
    {
        crate::numeric::range(self)
    }
}

/// Implements `Numeric` for signed types.
macro_rules! impl_numeric_for_signed {
    ($($ty:ty),* $(,)?) => {
        $(
            impl Numeric for $ty {
                fn zero() -> Self {
                    0
                }

                fn one() -> Self {
                    1
                }

                fn abs(self) -> Self {
                    <$ty>::abs(self)
                }

                fn clamp(self, min: Self, max: Self) -> Self {
                    debug_assert!(min <= max, "min must be <= max");
                    if self < min {
                        min
                    } else if self > max {
                        max
                    } else {
                        self
                    }
                }
            }
        )*
    };
}

/// Implements `Numeric` for unsigned types.
macro_rules! impl_numeric_for_unsigned {
    ($($ty:ty),* $(,)?) => {
        $(
            impl Numeric for $ty {
                fn zero() -> Self {
                    0
                }

                fn one() -> Self {
                    1
                }

                fn abs(self) -> Self {
                    self
                }

                fn clamp(self, min: Self, max: Self) -> Self {
                    debug_assert!(min <= max, "min must be <= max");
                    if self < min {
                        min
                    } else if self > max {
                        max
                    } else {
                        self
                    }
                }
            }
        )*
    };
}

/// Implements `Numeric` and `Floating` for floating-point types.
macro_rules! impl_numeric_for_float {
    ($($ty:ty),* $(,)?) => {
        $(
            impl Numeric for $ty {
                fn zero() -> Self {
                    0.0
                }

                fn one() -> Self {
                    1.0
                }

                fn abs(self) -> Self {
                    <$ty>::abs(self)
                }

                fn clamp(self, min: Self, max: Self) -> Self {
                    <$ty>::clamp(self, min, max)
                }
            }

            impl Floating for $ty {
                fn from_usize(value: usize) -> Self {
                    value as $ty
                }

                fn try_from_f64(value: f64) -> Option<Self> {
                    if value.is_finite() {
                        Some(value as $ty)
                    } else {
                        None
                    }
                }

                fn to_f64(&self) -> f64 {
                    *self as f64
                }

                fn is_nan(&self) -> bool {
                    <$ty>::is_nan(*self)
                }

                fn is_infinite(&self) -> bool {
                    <$ty>::is_infinite(*self)
                }

                fn total_cmp(&self, other: &Self) -> Ordering {
                    <$ty>::total_cmp(self, other)
                }
            }
        )*
    };
}

impl_numeric_for_signed!(i8, i16, i32, i64, i128, isize);
impl_numeric_for_unsigned!(u8, u16, u32, u64, u128, usize);
impl_numeric_for_float!(f32, f64);

#[cfg(feature = "bigint")]
impl Numeric for BigInt {
    fn zero() -> Self {
        BigInt::from(0)
    }

    fn one() -> Self {
        BigInt::from(1)
    }

    fn abs(self) -> Self {
        if self < BigInt::from(0) {
            -self
        } else {
            self
        }
    }

    fn clamp(self, min: Self, max: Self) -> Self {
        debug_assert!(min <= max, "min must be <= max");
        if self < min {
            min
        } else if self > max {
            max
        } else {
            self
        }
    }
}

#[cfg(feature = "bigint")]
impl Numeric for BigUint {
    fn zero() -> Self {
        BigUint::from(0u8)
    }

    fn one() -> Self {
        BigUint::from(1u8)
    }

    fn abs(self) -> Self {
        self
    }

    fn clamp(self, min: Self, max: Self) -> Self {
        debug_assert!(min <= max, "min must be <= max");
        if self < min {
            min
        } else if self > max {
            max
        } else {
            self
        }
    }
}

#[cfg(feature = "ratio")]
impl Numeric for BigRational {
    fn zero() -> Self {
        BigRational::from_integer(BigInt::from(0))
    }

    fn one() -> Self {
        BigRational::from_integer(BigInt::from(1))
    }

    fn abs(self) -> Self {
        if self < BigRational::from_integer(BigInt::from(0)) {
            -self
        } else {
            self
        }
    }

    fn clamp(self, min: Self, max: Self) -> Self {
        debug_assert!(min <= max, "min must be <= max");
        if self < min {
            min
        } else if self > max {
            max
        } else {
            self
        }
    }
}

/// Takes a snapshot of effects recorded by the numeric API.
///
/// Each call resets the recorded effects. Call it again to observe effects
/// produced after the current snapshot.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::take_numeric_effects_snapshot;
///
/// let _labels = take_numeric_effects_snapshot();
/// ```
///
/// # Notes
///
/// - Effects are tracked in thread-local storage.
/// - The caller owns the snapshot independently of the stored state.
/// - Thread-local isolation makes concurrent calls safe.
///
/// See also: [`crate::prelude::iter::EffectLabels`]
pub fn take_numeric_effects_snapshot() -> EffectLabels {
    effects::take_recorded_effects().to_labels()
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "decimal")]
    use super::Decimal;
    use super::*;
    #[cfg(feature = "decimal")]
    use rust_decimal::prelude::FromPrimitive;

    fn iter_from_slice(values: &[f64]) -> Iter<f64> {
        Iter::from_list(values.to_vec())
    }

    #[test]
    fn numeric_trait_basics() {
        assert_eq!(i64::zero(), 0);
        assert_eq!(f32::one(), 1.0);
        assert_eq!((-3i32).abs(), 3);
        assert_eq!(<u32 as Numeric>::clamp(5, 0, 3), 3);
        assert!(((-5.5f64).abs() - 5.5).abs() < f64::EPSILON);
    }

    #[test]
    fn clamp_free_function_facade_works() {
        assert_eq!(clamp(10_i32, 0, 5), 5);
        assert_eq!(clamp(-2_i32, -1, 3), -1);
        assert!((clamp(1.25_f64, 0.0, 1.0) - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn lerp_midpoint() {
        let result = lerp(0.0f64, 10.0, 0.5);
        assert!((result - 5.0).abs() < 1e-9);
    }

    #[test]
    fn ordered_float_alias_tracks_floating_contract() {
        fn assert_ordered_float_trait<T: OrderedFloat>(_value: T) {}
        let value = 1.5f64;
        assert_ordered_float_trait(value);
        assert!(<f64 as Floating>::try_from_f64(value).is_some());
        assert_eq!(value.total_cmp(&2.0), Ordering::Less);
    }

    #[test]
    fn std_math_first_gate_subset_root() {
        assert!((round_to(12.345_f64, 2) - 12.35).abs() < 1e-9);
        assert!((truncate_to(12.349_f64, 2) - 12.34).abs() < 1e-9);
        assert!((clamp(2.5_f64, 0.0, 2.0) - 2.0).abs() < 1e-9);

        let avg = mean(iter_from_slice(&[1.0, 2.0, 3.0])).expect("mean");
        assert!((avg - 2.0).abs() < 1e-9);

        let var = variance(iter_from_slice(&[1.0, 2.0, 3.0])).expect("variance");
        assert!((var - (2.0_f64 / 3.0_f64)).abs() < 1e-9);

        let p50 = percentile(iter_from_slice(&[1.0, 2.0, 3.0]), 0.5).expect("percentile");
        assert!((p50 - 2.0).abs() < 1e-9);
    }

    #[test]
    fn mean_and_variance() {
        let samples = iter_from_slice(&[1.0, 2.0, 3.0, 4.0]);
        let avg = mean(samples).unwrap();
        assert!((avg - 2.5).abs() < 1e-9);

        let samples = iter_from_slice(&[1.0, 2.0, 3.0, 4.0]);
        let var = variance(samples).unwrap();
        assert!((var - 1.25).abs() < 1e-9);
    }

    #[test]
    fn percentile_linear_interpolation() {
        let samples = iter_from_slice(&[10.0, 30.0, 20.0, 40.0]);
        let median = percentile(samples, 0.5).unwrap();
        assert!((median - 25.0).abs() < 1e-9);
    }

    #[test]
    fn iter_extension_methods() {
        let samples = iter_from_slice(&[2.0, 4.0, 6.0]);
        let iter = samples;
        let mean_value = iter.clone().mean().unwrap();
        assert!((mean_value - 4.0).abs() < 1e-9);

        let variance_value = iter_from_slice(&[2.0, 4.0, 6.0]).variance().unwrap();
        assert!((variance_value - 2.6666666666666665).abs() < 1e-9);

        let percentile_value = iter_from_slice(&[2.0, 4.0, 6.0]).percentile(0.75).unwrap();
        assert!((percentile_value - 5.0).abs() < 1e-9);
    }

    #[test]
    fn median_mode_and_range_cover_basic_cases() {
        let data = vec![8i32, 2, 3, 2, 7, 9];
        let median_value = Iter::from_list(data.clone()).median().unwrap();
        assert_eq!(median_value, 3);

        let mode_value = Iter::from_list(data.clone()).mode().unwrap();
        assert_eq!(mode_value, 2);

        let range_values = Iter::from_list(data).range().unwrap();
        assert_eq!(range_values.0, 2);
        assert_eq!(range_values.1, 9);
    }

    #[cfg(feature = "decimal")]
    #[test]
    fn decimal_numeric_supports_basic_clamp() {
        let three = Decimal::new(3, 0);
        let five = Decimal::new(5, 0);
        assert_eq!(<Decimal as Numeric>::abs(Decimal::new(-3, 0)), three);
        assert_eq!(
            <Decimal as Numeric>::clamp(five, Decimal::new(0, 0), three),
            three
        );
    }

    #[cfg(feature = "bigint")]
    #[test]
    fn bigint_numeric_handles_sign() {
        let neg = BigInt::from(-10);
        assert_eq!(<BigInt as Numeric>::abs(neg.clone()), BigInt::from(10));
        assert_eq!(
            <BigInt as Numeric>::clamp(neg, BigInt::from(-5), BigInt::from(5)),
            BigInt::from(-5)
        );
    }

    #[cfg(feature = "ratio")]
    #[test]
    fn ratio_numeric_provides_bounds() {
        let half = BigRational::new(BigInt::from(1), BigInt::from(2));
        let two = BigRational::new(BigInt::from(2), BigInt::from(1));
        let four = BigRational::new(BigInt::from(4), BigInt::from(1));
        assert_eq!(<BigRational as Numeric>::abs(-half.clone()), half);
        assert_eq!(
            <BigRational as Numeric>::clamp(four, half.clone(), two.clone()),
            two
        );
    }

    #[cfg(feature = "decimal")]
    #[test]
    fn decimal_mean_and_variance_support_precision_ops() {
        let samples = vec![
            Decimal::new(10, 1),
            Decimal::new(30, 1),
            Decimal::new(50, 1),
            Decimal::new(70, 1),
        ];
        let mean_value = mean(Iter::from_list(samples.clone())).expect("mean");
        assert_eq!(mean_value, Decimal::from(4));

        let variance_value = variance(Iter::from_list(samples)).expect("variance");
        assert_eq!(variance_value, Decimal::from(5));
    }

    #[cfg(feature = "decimal")]
    #[test]
    fn currency_add_respects_scale_and_validates_code() {
        let usd = CurrencyCode::from("usd");
        let amount = currency_add(Decimal::new(12345, 3), Decimal::new(5005, 2), usd).unwrap();
        assert_eq!(amount, Decimal::new(6240, 2));

        let err = currency_add(
            Decimal::new(10, 0),
            Decimal::new(5, 0),
            CurrencyCode::from("zzz"),
        )
        .expect_err("unknown currency");
        assert_eq!(err.kind, NumericErrorKind::UnsupportedCurrency);
    }

    #[cfg(feature = "decimal")]
    #[test]
    fn compound_interest_and_npv_return_expected_values() {
        let principal = Decimal::new(1000, 0);
        let amount = compound_interest(principal, 0.05, 2).expect("compound interest");
        assert_eq!(amount.round_dp(2), Decimal::from_f64(1102.5).unwrap());

        let cashflows = Iter::from_list(vec![
            Decimal::new(-1000, 0),
            Decimal::new(400, 0),
            Decimal::new(400, 0),
            Decimal::new(400, 0),
        ]);
        let npv = net_present_value(cashflows, 0.1).expect("npv");
        assert!(npv < Decimal::ZERO);
    }
}
