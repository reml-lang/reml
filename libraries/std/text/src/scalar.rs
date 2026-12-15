//! Provides the `Scalar` type for Unicode scalar values.
//!
//! Wraps a Rust `char` and provides checked conversion from `u32`
//! and string conversion.

use super::{String as TextString, UnicodeError, UnicodeErrorKind, UnicodeResult};

/// Public Unicode scalar value.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::Scalar;
///
/// let scalar = Scalar::from_u32(0x1F642).expect("scalar");
/// assert_eq!(scalar.as_u32(), 0x1F642);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Scalar(char);

impl Scalar {
    /// Creates a `Scalar` from a `u32`.
    ///
    /// # Errors
    ///
    /// Returns `Err` for an invalid Unicode scalar value, such as a surrogate.
    pub fn from_u32(value: u32) -> UnicodeResult<Self> {
        char::from_u32(value).map(Self).ok_or_else(|| {
            UnicodeError::new(
                UnicodeErrorKind::UnsupportedScalar,
                format!("invalid Unicode scalar value: U+{value:04X}"),
            )
            .with_phase("scalar.from_u32")
        })
    }

    /// Returns the value as a `u32`.
    pub fn as_u32(self) -> u32 {
        self.0 as u32
    }

    /// Returns the value as a `char`.
    pub fn as_char(self) -> char {
        self.0
    }

    /// Converts the scalar to a single-character `String`.
    pub fn to_string(self) -> TextString {
        TextString::from_std(self.0.to_string())
    }
}

impl From<Scalar> for char {
    fn from(value: Scalar) -> Self {
        value.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_u32_accepts_valid_scalar() {
        let scalar = Scalar::from_u32(0x0041).expect("scalar");
        assert_eq!(scalar.as_char(), 'A');
        assert_eq!(scalar.to_string().as_str(), "A");
    }

    #[test]
    fn from_u32_rejects_surrogate() {
        let err = Scalar::from_u32(0xD800).expect_err("surrogate must fail");
        assert_eq!(err.kind(), UnicodeErrorKind::UnsupportedScalar);
    }
}
