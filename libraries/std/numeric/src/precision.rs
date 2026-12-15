//! Precision and rounding utilities for `std.math`.
//!
//! Applies precision limits consistently to floating-point and decimal values
//! so numeric results meet the requested precision.

use crate::numeric::error::NumericError;
use crate::numeric::Numeric;

#[cfg(feature = "decimal")]
use rust_decimal::prelude::{FromPrimitive, ToPrimitive};
#[cfg(feature = "decimal")]
use rust_decimal::{Decimal, RoundingStrategy};

/// Precision settings for `std.math`.
///
/// Configures floating-point rounding and decimal digit limits for operations
/// such as `with_precision`.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::precision::Precision;
///
/// let precision = Precision::Float64;
/// let _ = precision;
/// ```
///
/// # Notes
///
/// - `Precision` values are copied.
/// - A value holds no borrowed references.
/// - Thread safety follows `Precision`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Precision {
    /// Rounds to IEEE 754 binary32 precision.
    Float32,
    /// Rounds to IEEE 754 binary64 precision.
    Float64,
    /// Sets decimal digit limits. Requires the `decimal` feature.
    Decimal {
        /// Number of decimal places.
        scale: u8,
        /// Number of significant digits.
        precision: u8,
    },
    /// Applies no precision limit.
    Arbitrary,
}

/// Rounds the value to the requested precision and converts it when needed.
///
/// Selects rounding or conversion according to the `Precision`.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::precision::{with_precision, Precision};
///
/// let value = 12.345_f64;
/// let adjusted = with_precision(value, Precision::Float32).expect("precision");
/// assert!((adjusted - value).abs() < 1e-3);
/// ```
///
/// # Errors
///
/// - Returns `NumericError::UnsupportedPrecision` when `Precision::Decimal` is requested
///   with the `decimal` feature disabled.
/// - Returns `NumericError::InvalidPrecision` if the decimal precision is invalid.
/// - Returns `NumericError::PrecisionOverflow` if the significant digit limit is exceeded.
///
/// # Notes
///
/// - Takes ownership of `value` and returns the rounded value.
/// - The caller owns the result, which holds no borrowed references.
/// - Thread safety follows `T`.
pub fn with_precision<T>(value: T, precision: Precision) -> Result<T, NumericError>
where
    T: PrecisionValue,
{
    value.apply_precision(&precision)
}

/// Rounds the value to the requested number of decimal places.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::precision::round_to;
///
/// let value = 12.34567_f64;
/// assert!((round_to(value, 2) - 12.35).abs() < f64::EPSILON);
/// ```
///
/// # Notes
///
/// - Takes ownership of `value` and returns the rounded value.
/// - Decimals use ties-to-even rounding. Floating-point values use `round` semantics.
/// - Integers are returned unchanged.
pub fn round_to<T>(value: T, places: u8) -> T
where
    T: Numeric + PrecisionValue,
{
    value.round_decimal_places(places)
}

/// Truncates the value to the requested number of decimal places.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::precision::truncate_to;
///
/// let value = 12.34567_f64;
/// assert!((truncate_to(value, 2) - 12.34).abs() < f64::EPSILON);
/// ```
///
/// # Notes
///
/// - Takes ownership of `value` and returns the truncated value.
/// - Decimals use `ToZero`. Floating-point values use `trunc` semantics.
/// - Integers are returned unchanged.
pub fn truncate_to<T>(value: T, places: u8) -> T
where
    T: Numeric + PrecisionValue,
{
    value.truncate_decimal_places(places)
}

/// Trait for types that support precision operations.
///
/// Groups the operations required by `with_precision`, `round_to`, and `truncate_to`.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::precision::PrecisionValue;
///
/// let value = 1.2345_f64;
/// let rounded = value.round_decimal_places(2);
/// assert!((rounded - 1.23).abs() < f64::EPSILON);
/// ```
///
/// # Notes
///
/// - Methods consume `self` and return a value.
/// - The caller owns the returned value, which holds no borrowed references.
/// - Thread safety follows the implementing type.
pub trait PrecisionValue: Sized {
    /// Applies the precision and returns errors as needed.
    fn apply_precision(self, precision: &Precision) -> Result<Self, NumericError>;
    /// Rounds to a given number of decimal places.
    fn round_decimal_places(self, places: u8) -> Self;
    /// Truncates to a given number of decimal places.
    fn truncate_decimal_places(self, places: u8) -> Self;
}

/// Implements `PrecisionValue` for floating-point types.
macro_rules! impl_precision_for_float {
    ($ty:ty) => {
        impl PrecisionValue for $ty {
            fn apply_precision(self, precision: &Precision) -> Result<Self, NumericError> {
                match precision {
                    Precision::Float32 => Ok((self as f32) as $ty),
                    Precision::Float64 => Ok((self as f64) as $ty),
                    Precision::Decimal { scale, precision } => {
                        #[cfg(feature = "decimal")]
                        {
                            apply_decimal_precision_to_float(self as f64, *scale, *precision)
                                .map(|value| value as $ty)
                        }
                        #[cfg(not(feature = "decimal"))]
                        {
                            Err(NumericError::unsupported_precision(
                                "decimal precision requires the `decimal` feature",
                            )
                            .with_precision_kind("decimal")
                            .with_precision_scale(*scale)
                            .with_precision_digits(*precision))
                        }
                    }
                    Precision::Arbitrary => Ok(self),
                }
            }

            fn round_decimal_places(self, places: u8) -> Self {
                round_float(self as f64, places) as $ty
            }

            fn truncate_decimal_places(self, places: u8) -> Self {
                truncate_float(self as f64, places) as $ty
            }
        }
    };
}

/// Implements `PrecisionValue` for signed integer types.
macro_rules! impl_precision_for_signed {
    ($($ty:ty),* $(,)?) => {
        $(
            impl PrecisionValue for $ty {
                fn apply_precision(self, precision: &Precision) -> Result<Self, NumericError> {
                    match precision {
                        Precision::Float32 | Precision::Float64 | Precision::Arbitrary => Ok(self),
                        Precision::Decimal { scale, precision } => Err(
                            NumericError::unsupported_precision(
                                "decimal precision is not available for integral types",
                            )
                            .with_precision_kind("decimal")
                            .with_precision_scale(*scale)
                            .with_precision_digits(*precision),
                        ),
                    }
                }

                fn round_decimal_places(self, _places: u8) -> Self {
                    self
                }

                fn truncate_decimal_places(self, _places: u8) -> Self {
                    self
                }
            }
        )*
    };
}

/// Implements `PrecisionValue` for unsigned integer types.
macro_rules! impl_precision_for_unsigned {
    ($($ty:ty),* $(,)?) => {
        $(
            impl PrecisionValue for $ty {
                fn apply_precision(self, precision: &Precision) -> Result<Self, NumericError> {
                    match precision {
                        Precision::Float32 | Precision::Float64 | Precision::Arbitrary => Ok(self),
                        Precision::Decimal { scale, precision } => Err(
                            NumericError::unsupported_precision(
                                "decimal precision is not available for integral types",
                            )
                            .with_precision_kind("decimal")
                            .with_precision_scale(*scale)
                            .with_precision_digits(*precision),
                        ),
                    }
                }

                fn round_decimal_places(self, _places: u8) -> Self {
                    self
                }

                fn truncate_decimal_places(self, _places: u8) -> Self {
                    self
                }
            }
        )*
    };
}

impl_precision_for_float!(f32);
impl_precision_for_float!(f64);
impl_precision_for_signed!(i8, i16, i32, i64, i128, isize);
impl_precision_for_unsigned!(u8, u16, u32, u64, u128, usize);

#[cfg(feature = "decimal")]
impl PrecisionValue for Decimal {
    fn apply_precision(self, precision: &Precision) -> Result<Self, NumericError> {
        match precision {
            Precision::Float32 => {
                let float_value = self.to_f32().ok_or_else(|| {
                    NumericError::conversion_failed("Decimal -> f32 conversion failed")
                        .with_precision_kind("float32")
                })?;
                Decimal::from_f32(float_value)
                    .ok_or_else(|| {
                        NumericError::conversion_failed("f32 -> Decimal conversion failed")
                            .with_precision_kind("float32")
                    })
                    .map(|value| value.normalize())
            }
            Precision::Float64 => {
                let float_value = self.to_f64().ok_or_else(|| {
                    NumericError::conversion_failed("Decimal -> f64 conversion failed")
                        .with_precision_kind("float64")
                })?;
                Decimal::from_f64(float_value)
                    .ok_or_else(|| {
                        NumericError::conversion_failed("f64 -> Decimal conversion failed")
                            .with_precision_kind("float64")
                    })
                    .map(|value| value.normalize())
            }
            Precision::Decimal { scale, precision } => {
                apply_decimal_precision_decimal(self, *scale, *precision)
            }
            Precision::Arbitrary => Ok(self),
        }
    }

    fn round_decimal_places(self, places: u8) -> Self {
        self.round_dp_with_strategy(places as u32, RoundingStrategy::MidpointNearestEven)
            .normalize()
    }

    fn truncate_decimal_places(self, places: u8) -> Self {
        self.round_dp_with_strategy(places as u32, RoundingStrategy::ToZero)
            .normalize()
    }
}

/// Rounds an `f64` to the requested decimal places.
fn round_float(value: f64, places: u8) -> f64 {
    let factor = 10f64.powi(i32::from(places));
    (value * factor).round() / factor
}

/// Truncates an `f64` to the requested decimal places.
fn truncate_float(value: f64, places: u8) -> f64 {
    let factor = 10f64.powi(i32::from(places));
    (value * factor).trunc() / factor
}

#[cfg(feature = "decimal")]
/// Rounds an `f64` to the requested precision through a decimal conversion.
fn apply_decimal_precision_to_float(
    value: f64,
    scale: u8,
    digits: u8,
) -> Result<f64, NumericError> {
    let decimal = Decimal::from_f64(value).ok_or_else(|| {
        NumericError::conversion_failed("f64 -> Decimal conversion failed")
            .with_precision_kind("decimal")
            .with_precision_scale(scale)
            .with_precision_digits(digits)
            .with_value_repr(value.to_string())
    })?;
    apply_decimal_precision_decimal(decimal, scale, digits)?
        .to_f64()
        .ok_or_else(|| {
            NumericError::conversion_failed("Decimal -> f64 conversion failed")
                .with_precision_kind("decimal")
                .with_precision_scale(scale)
                .with_precision_digits(digits)
                .with_value_repr(value.to_string())
        })
}

#[cfg(feature = "decimal")]
/// Applies precision to a decimal and validates the significant digit count.
fn apply_decimal_precision_decimal(
    value: Decimal,
    scale: u8,
    digits: u8,
) -> Result<Decimal, NumericError> {
    validate_decimal_precision(scale, digits)?;
    let rounded = value.round_dp_with_strategy(scale as u32, RoundingStrategy::MidpointNearestEven);
    let normalized = rounded.normalize();
    let digit_count = count_significant_digits(&normalized);
    if digit_count > u32::from(digits) {
        return Err(
            NumericError::precision_overflow("value exceeds requested precision")
                .with_precision_kind("decimal")
                .with_precision_scale(scale)
                .with_precision_digits(digits)
                .with_value_repr(normalized.to_string()),
        );
    }
    Ok(normalized)
}

#[cfg(feature = "decimal")]
/// Validates the decimal `scale` and `precision`.
fn validate_decimal_precision(scale: u8, digits: u8) -> Result<(), NumericError> {
    const DECIMAL_MAX_PRECISION: u8 = 28;
    if digits == 0 {
        return Err(
            NumericError::invalid_precision("precision must be greater than zero")
                .with_precision_kind("decimal")
                .with_precision_digits(digits),
        );
    }
    if scale > digits {
        return Err(
            NumericError::invalid_precision("scale cannot exceed precision")
                .with_precision_kind("decimal")
                .with_precision_scale(scale)
                .with_precision_digits(digits),
        );
    }
    if digits > DECIMAL_MAX_PRECISION {
        return Err(
            NumericError::invalid_precision("precision exceeds Decimal::MAX_PRECISION")
                .with_precision_kind("decimal")
                .with_precision_digits(digits),
        );
    }
    Ok(())
}

#[cfg(feature = "decimal")]
/// Counts significant digits in a decimal.
fn count_significant_digits(value: &Decimal) -> u32 {
    value
        .normalize()
        .to_string()
        .chars()
        .filter(|c| c.is_ascii_digit())
        .count() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::numeric::error::NumericErrorKind;

    #[test]
    fn round_and_truncate_f64_values() {
        let value = 12.34567_f64;
        assert!((round_to(value, 2) - 12.35).abs() < f64::EPSILON);
        assert!((truncate_to(value, 2) - 12.34).abs() < f64::EPSILON);
    }

    #[cfg(not(feature = "decimal"))]
    #[test]
    fn decimal_precision_requires_decimal_feature() {
        let err = with_precision(
            12.345_f64,
            Precision::Decimal {
                scale: 2,
                precision: 8,
            },
        )
        .expect_err("decimal precision should be unavailable without decimal feature");
        assert_eq!(err.kind, NumericErrorKind::UnsupportedPrecision);
    }

    #[cfg(feature = "decimal")]
    #[test]
    fn decimal_precision_enforces_digit_limits() {
        let value = Decimal::from_f64(1234.56789).expect("decimal");
        let adjusted = with_precision(
            value,
            Precision::Decimal {
                scale: 3,
                precision: 8,
            },
        )
        .unwrap();
        assert_eq!(adjusted.to_string(), "1234.568");
    }

    #[cfg(feature = "decimal")]
    #[test]
    fn decimal_precision_overflow_returns_error() {
        let value = Decimal::from_f64(999999999.0).expect("decimal");
        let err = with_precision(
            value,
            Precision::Decimal {
                scale: 2,
                precision: 4,
            },
        )
        .expect_err("should fail");
        assert_eq!(err.kind, NumericErrorKind::PrecisionOverflow);
    }
}
