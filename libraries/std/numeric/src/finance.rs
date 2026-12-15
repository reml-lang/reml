#![cfg(feature = "decimal")]

//! Financial calculations on decimal values.
//!
//! Provides currency rounding, compound interest, and net present value.
//! Available with the `decimal` feature.
//!
//! See also: [`currency_add`], [`compound_interest`], [`net_present_value`]

use once_cell::sync::Lazy;
use rust_decimal::prelude::FromPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};

use crate::numeric::error::NumericError;
use crate::prelude::iter::Iter;

/// Currency code normalized to ASCII uppercase.
///
/// Normalizing case makes comparisons and lookups consistent.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::CurrencyCode;
///
/// let code = CurrencyCode::new("jpy");
/// assert_eq!(code.as_str(), "JPY");
/// ```
///
/// # Notes
///
/// - `CurrencyCode` takes ownership of `code`.
/// - The value holds no borrowed references.
/// - Thread safety for shared access follows `String`.
///
/// `to_ascii_uppercase` leaves non-ASCII characters unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CurrencyCode {
    /// Currency code in ASCII uppercase.
    code: String,
}

impl CurrencyCode {
    /// Takes a currency code and normalizes it to ASCII uppercase.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::numeric::CurrencyCode;
    ///
    /// let code = CurrencyCode::new("usd");
    /// assert_eq!(code.as_str(), "USD");
    /// ```
    ///
    /// # Notes
    ///
    /// - `CurrencyCode` takes ownership of `code`.
    /// - The code holds no borrow of the input.
    /// - Thread safety for shared access follows `String`.
    pub fn new(code: impl Into<String>) -> Self {
        Self {
            code: code.into().to_ascii_uppercase(),
        }
    }

    /// Borrows the currency code.
    ///
    /// The string is normalized to ASCII uppercase.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::numeric::CurrencyCode;
    ///
    /// let code = CurrencyCode::new("eur");
    /// assert_eq!(code.as_str(), "EUR");
    /// ```
    ///
    /// # Notes
    ///
    /// - The result is borrowed.
    /// - The returned `&str` borrows from `self`.
    /// - The string is valid for the duration of that borrow.
    /// - Thread safety for shared access follows `String`.
    pub fn as_str(&self) -> &str {
        &self.code
    }
}

impl From<&str> for CurrencyCode {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl From<String> for CurrencyCode {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

/// Internal mapping between a currency code and its decimal places.
struct CurrencySpec {
    /// Currency code in ASCII uppercase.
    code: &'static str,
    /// Number of decimal places.
    scale: u8,
}

/// Supported currencies and their decimal places.
static CURRENCY_TABLE: Lazy<Vec<CurrencySpec>> = Lazy::new(|| {
    vec![
        CurrencySpec {
            code: "USD",
            scale: 2,
        },
        CurrencySpec {
            code: "EUR",
            scale: 2,
        },
        CurrencySpec {
            code: "JPY",
            scale: 0,
        },
        CurrencySpec {
            code: "GBP",
            scale: 2,
        },
    ]
});

/// Looks up the `CurrencySpec` for a currency code.
fn lookup_currency(code: &CurrencyCode) -> Option<&'static CurrencySpec> {
    let upper = code.as_str();
    CURRENCY_TABLE
        .iter()
        .find(|spec| spec.code.eq_ignore_ascii_case(upper))
}

/// Returns the sum rounded to the currency's decimal places.
///
/// Rounds using [`RoundingStrategy::MidpointNearestEven`] at the scale for the currency.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::{currency_add, CurrencyCode, Decimal};
///
/// let a = Decimal::new(1234, 3);
/// let b = Decimal::new(0, 0);
/// let total = currency_add(a, b, CurrencyCode::new("USD")).unwrap();
/// assert_eq!(total, Decimal::new(123, 2));
/// ```
///
/// # Errors
///
/// - Returns `Err` if the currency code is absent from `CURRENCY_TABLE`.
///
/// # Notes
///
/// - Takes `a`, `b`, and `currency` by value.
/// - The result retains no borrowed data.
/// - Concurrent reads of the table are safe.
///
/// `CURRENCY_TABLE` defines the supported currencies.
///
/// See also: [`CurrencyCode`], [`NumericError`]
pub fn currency_add(
    a: Decimal,
    b: Decimal,
    currency: CurrencyCode,
) -> Result<Decimal, NumericError> {
    let spec = lookup_currency(&currency).ok_or_else(|| {
        NumericError::unsupported_currency("unsupported currency code")
            .with_currency_code(currency.as_str())
    })?;

    let result =
        (a + b).round_dp_with_strategy(spec.scale as u32, RoundingStrategy::MidpointNearestEven);
    Ok(result)
}

/// Computes the future value of a principal with compound interest.
///
/// Returns `principal * (1 + rate)^periods`, or the original principal when `periods == 0`.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::{compound_interest, Decimal};
///
/// let principal = Decimal::new(10000, 2);
/// let result = compound_interest(principal, 0.05, 2).unwrap();
/// assert!(result > principal);
/// ```
///
/// # Errors
///
/// - Returns `Err` if the rate cannot be converted to a finite value.
///
/// # Notes
///
/// - Takes `principal` by value.
/// - The result retains no borrowed data.
/// - Thread safety for shared access follows `Decimal`.
///
/// See also: [`net_present_value`]
pub fn compound_interest(
    principal: Decimal,
    rate: f64,
    periods: u32,
) -> Result<Decimal, NumericError> {
    let rate_decimal = Decimal::from_f64(rate).ok_or_else(|| {
        NumericError::conversion_failed("invalid rate provided").with_value_repr(rate.to_string())
    })?;
    let factor = Decimal::ONE + rate_decimal;
    let result = if periods == 0 {
        principal
    } else {
        principal * pow_decimal(factor, periods)
    };
    Ok(result.normalize())
}

/// Computes net present value at the specified discount rate.
///
/// Sums cash flows discounted by `(1 + rate)^t`, starting at period zero.
///
/// # Examples
///
/// ```
/// use reml_runtime::numeric::{net_present_value, Decimal};
/// use reml_runtime::prelude::iter::Iter;
///
/// let cashflows = Iter::from_list(vec![Decimal::new(10000, 2), Decimal::new(10000, 2)]);
/// let npv = net_present_value(cashflows, 0.0).unwrap();
/// assert_eq!(npv, Decimal::new(20000, 2));
/// ```
///
/// # Errors
///
/// - Returns `Err` if the rate cannot be converted to a finite value.
/// - Returns `Err` if `1 + rate` is zero.
///
/// # Notes
///
/// - Consumes `cashflows`.
/// - The result retains no borrowed data.
/// - Thread safety follows `Iter<Decimal>`.
///
/// See also: [`compound_interest`]
pub fn net_present_value(cashflows: Iter<Decimal>, rate: f64) -> Result<Decimal, NumericError> {
    let rate_decimal = Decimal::from_f64(rate).ok_or_else(|| {
        NumericError::conversion_failed("invalid discount rate provided")
            .with_value_repr(rate.to_string())
    })?;
    let factor = Decimal::ONE + rate_decimal;
    if factor == Decimal::ZERO {
        return Err(
            NumericError::invalid_precision("discount factor cannot be zero")
                .with_value_repr(rate.to_string()),
        );
    }

    let mut total = Decimal::ZERO;
    let mut discount = Decimal::ONE;
    for (index, amount) in cashflows.into_iter().enumerate() {
        if index > 0 {
            discount *= factor;
        }
        total += amount / discount;
    }
    Ok(total.normalize())
}

/// Computes `base` raised to `exp` by repeated multiplication.
fn pow_decimal(base: Decimal, exp: u32) -> Decimal {
    let mut result = Decimal::ONE;
    for _ in 0..exp {
        result *= base;
    }
    result
}
