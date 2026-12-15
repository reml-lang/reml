//! Integrates byte sequences from I/O and compression boundaries with the text API.
//!
//! [`Bytes`] owns a `Vec<u8>` and provides UTF-8 decoding
//! and effect tracking for memory copies and transfers.

use std::ops::Range;

use super::{effects, Str, String as TextString, UnicodeError, UnicodeErrorKind, UnicodeResult};

/// Owned wrapper for bytes that can be decoded as UTF-8.
///
/// Passes bytes from I/O and compression to the text API, with optional
/// UTF-8 decoding and effect tracking.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::Bytes;
///
/// let bytes = Bytes::from_slice(b"hello");
/// assert_eq!(bytes.len(), 5);
/// ```
///
/// # Notes
///
/// - [`Bytes`] owns the byte sequence.
/// - Borrowed results are tied to the lifetime of the borrow of `Bytes`.
/// - The bytes can safely be read through shared references.
#[derive(Clone, Debug, Eq, PartialEq, Default)]
pub struct Bytes {
    /// Underlying bytes.
    data: Vec<u8>,
}

/// UTF-8 validation mode for `Bytes::from_vec`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Utf8ValidationMode {
    /// Validates UTF-8 and returns an error for malformed input.
    Strict,
    /// Accepts bytes without validating UTF-8.
    Lenient,
}

impl Bytes {
    /// Takes ownership of a `Vec<u8>` as `Bytes`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::Bytes;
    ///
    /// let bytes = Bytes::from_vec(vec![0x61, 0x62]).expect("bytes");
    /// assert_eq!(bytes.as_slice(), b"ab");
    /// ```
    ///
    /// # Errors
    ///
    /// The default lenient mode accepts malformed UTF-8.
    ///
    /// # Notes
    ///
    /// - Ownership of the input vector transfers to `Bytes`.
    /// - Records a transfer effect.
    /// - For strict validation, use [`Bytes::from_vec_with_mode`] with
    ///   [`Utf8ValidationMode::Strict`].
    pub fn from_vec(vec: Vec<u8>) -> UnicodeResult<Self> {
        Self::from_vec_with_mode(vec, Utf8ValidationMode::Lenient)
    }

    /// Takes ownership of a `Vec<u8>` using the selected UTF-8 validation mode.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::{Bytes, Utf8ValidationMode};
    ///
    /// let bytes = Bytes::from_vec_with_mode(vec![0x61, 0x62], Utf8ValidationMode::Strict)
    ///     .expect("bytes");
    /// assert_eq!(bytes.as_slice(), b"ab");
    /// ```
    ///
    /// # Errors
    ///
    /// - In [`Utf8ValidationMode::Strict`], returns
    ///   [`UnicodeErrorKind::InvalidUtf8`] for malformed UTF-8.
    ///
    /// # Notes
    ///
    /// - Ownership of the input vector transfers to `Bytes`.
    /// - Records a transfer effect.
    pub fn from_vec_with_mode(vec: Vec<u8>, mode: Utf8ValidationMode) -> UnicodeResult<Self> {
        if mode == Utf8ValidationMode::Strict {
            if let Err(error) = std::str::from_utf8(&vec) {
                return Err(UnicodeError::new(
                    UnicodeErrorKind::InvalidUtf8,
                    "byte sequence is not valid UTF-8",
                )
                .with_offset(error.valid_up_to())
                .with_phase("bytes.from_vec.strict"));
            }
        }
        effects::record_transfer();
        Ok(Self { data: vec })
    }

    /// Copies a byte slice into an owned `Bytes`.
    ///
    /// This constructor copies a slice from any source, including outside the I/O layer.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::Bytes;
    ///
    /// let bytes = Bytes::from_slice(b"hello");
    /// assert_eq!(bytes.as_slice(), b"hello");
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the result.
    /// - Records a memory copy effect.
    pub fn from_slice(slice: &[u8]) -> Self {
        Self::from_slice_internal(slice, true)
    }

    /// Internal version of `from_slice` that skips effect tracking.
    pub(crate) fn from_slice_untracked(slice: &[u8]) -> Self {
        Self::from_slice_internal(slice, false)
    }

    /// Takes the underlying vector by value.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::Bytes;
    ///
    /// let bytes = Bytes::from_slice(b"abc");
    /// let vec = bytes.into_vec();
    /// assert_eq!(vec, b"abc");
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned `Vec<u8>`.
    pub fn into_vec(self) -> Vec<u8> {
        self.data
    }

    /// Borrows the bytes immutably.
    ///
    /// Provides zero-copy access like `Str::as_bytes`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::Bytes;
    ///
    /// let bytes = Bytes::from_slice(b"abc");
    /// assert_eq!(bytes.as_slice(), b"abc");
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned slice borrows from `self`.
    /// - Shared reads are thread-safe.
    pub fn as_slice(&self) -> &[u8] {
        &self.data
    }

    /// Returns the byte length.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::Bytes;
    ///
    /// let bytes = Bytes::from_slice(b"abc");
    /// assert_eq!(bytes.len(), 3);
    /// ```
    pub fn len(&self) -> usize {
        self.data.len()
    }

    /// Checks whether the sequence is empty.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::Bytes;
    ///
    /// let bytes = Bytes::from_slice(b"");
    /// assert!(bytes.is_empty());
    /// ```
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// Copies the specified range into a new `Bytes`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::Bytes;
    ///
    /// let bytes = Bytes::from_slice(b"abcdef");
    /// let part = bytes.slice(1..4).expect("slice");
    /// assert_eq!(part.as_slice(), b"bcd");
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`UnicodeErrorKind::InvalidRange`] if the range is out of bounds
    /// or `start > end`.
    ///
    /// # Notes
    ///
    /// - The caller owns the result.
    /// - Copies the bytes in the selected range.
    pub fn slice(&self, range: Range<usize>) -> UnicodeResult<Self> {
        if range.end > self.data.len() || range.start > range.end {
            return Err(UnicodeError::new(
                UnicodeErrorKind::InvalidRange,
                "bytes slice out of bounds",
            ));
        }
        let view = &self.data[range.start..range.end];
        Ok(Self::from_slice_internal(view, true))
    }

    /// Interprets the bytes as UTF-8 and returns a [`Str`].
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::Bytes;
    ///
    /// let bytes = Bytes::from_slice(b"hello");
    /// let text = bytes.decode_utf8().expect("utf8");
    /// assert_eq!(text.as_str(), "hello");
    /// ```
    ///
    /// # Errors
    ///
    /// For malformed UTF-8, returns [`UnicodeErrorKind::InvalidUtf8`]
    /// with the `valid_up_to` offset.
    ///
    /// # Notes
    ///
    /// - The returned [`Str`] borrows from `self`.
    /// - On failure, `self` retains the bytes.
    pub fn decode_utf8(&self) -> UnicodeResult<Str<'_>> {
        match std::str::from_utf8(&self.data) {
            Ok(s) => Ok(Str::from(s)),
            Err(error) => Err(UnicodeError::invalid_utf8(error.valid_up_to())),
        }
    }

    /// Consumes the bytes and converts them to an owned `Str<'static>`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::Bytes;
    ///
    /// let bytes = Bytes::from_slice(b"hello");
    /// let text = bytes.into_utf8().expect("utf8");
    /// assert_eq!(text.as_str(), "hello");
    /// ```
    ///
    /// # Errors
    ///
    /// For malformed UTF-8, returns [`UnicodeErrorKind::InvalidUtf8`]
    /// with the `valid_up_to` offset.
    ///
    /// # Notes
    ///
    /// - The caller owns the returned [`Str`].
    /// - The owned `'static` result can be stored independently of the input.
    pub fn into_utf8(self) -> UnicodeResult<Str<'static>> {
        match std::string::String::from_utf8(self.data) {
            Ok(string) => Ok(Str::owned(string)),
            Err(error) => Err(UnicodeError::invalid_utf8(error.utf8_error().valid_up_to())),
        }
    }

    /// Convenience conversion to an owned [`String`].
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::Bytes;
    ///
    /// let bytes = Bytes::from_slice(b"hello");
    /// let text = bytes.into_string().expect("utf8");
    /// assert_eq!(text.as_str(), "hello");
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`UnicodeErrorKind::InvalidUtf8`] for malformed UTF-8.
    ///
    /// # Notes
    ///
    /// - The caller owns the returned [`String`].
    pub fn into_string(self) -> UnicodeResult<TextString> {
        self.into_utf8().map(|s| s.into_owned())
    }

    /// Copies bytes with optional effect tracking.
    fn from_slice_internal(slice: &[u8], track_effects: bool) -> Self {
        if track_effects {
            effects::record_mem_copy(slice.len());
        }
        Self {
            data: slice.to_vec(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::effects;

    #[test]
    fn from_slice_records_mem_effects() {
        effects::take_recorded_effects();
        let _ = Bytes::from_slice(b"hello");
        let effects = effects::take_recorded_effects();
        assert!(effects.contains_mem());
        assert_eq!(effects.mem_bytes(), 5);
    }

    #[test]
    fn slice_records_mem_effects() {
        effects::take_recorded_effects();
        let bytes = Bytes::from_slice(b"abcdef");
        effects::take_recorded_effects();
        let _ = bytes.slice(1..4).expect("slice ok");
        let effects = effects::take_recorded_effects();
        assert!(effects.contains_mem());
        assert_eq!(effects.mem_bytes(), 3);
    }

    #[test]
    fn from_vec_records_transfer_effect() {
        effects::take_recorded_effects();
        let _ = Bytes::from_vec(vec![1, 2, 3]).expect("from_vec ok");
        let effects = effects::take_recorded_effects();
        assert!(effects.contains_transfer());
    }

    #[test]
    fn from_vec_with_strict_rejects_invalid_utf8() {
        let err = Bytes::from_vec_with_mode(vec![0xff], Utf8ValidationMode::Strict)
            .expect_err("strict should reject invalid utf8");
        assert_eq!(err.kind(), UnicodeErrorKind::InvalidUtf8);
        assert_eq!(err.offset(), Some(0));
    }

    #[test]
    fn from_vec_with_lenient_accepts_invalid_utf8() {
        let bytes = Bytes::from_vec_with_mode(vec![0xff], Utf8ValidationMode::Lenient)
            .expect("lenient should accept raw bytes");
        assert_eq!(bytes.as_slice(), &[0xff]);
    }
}
