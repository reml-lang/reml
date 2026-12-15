//! Reml's owned string wrapper.
//!
//! Wraps the standard `String` and tracks effects for the text API.

use super::{effects, Bytes, Str, UnicodeResult};

/// Owned Reml string corresponding to the specification's `String`.
///
/// Stores a Rust `std::string::String` and preserves valid UTF-8.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::String;
/// let text = String::from_slice("rem");
/// assert_eq!(text.as_str(), "rem");
/// ```
///
/// # Notes
///
/// - The wrapper owns the text and moves it during conversions to and from a standard string.
/// - A borrowed result is bound by the lifetime of `&self`.
/// - Access through shared references is thread-safe because there is no internal shared state.
///
/// See also: [`Str`], [`Bytes`].
#[derive(Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct String {
    /// Underlying UTF-8 string.
    inner: std::string::String,
}

impl String {
    /// Creates an empty string.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::String;
    /// let text = String::new();
    /// assert!(text.as_str().is_empty());
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the result.
    /// - Returned references borrow from `self`.
    /// - Access through shared references is thread-safe because there is no internal shared state.
    pub fn new() -> Self {
        Self {
            inner: std::string::String::new(),
        }
    }

    /// Builds from a standard string.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::String;
    /// let text = String::from_std("hello".to_string());
    /// assert_eq!(text.as_str(), "hello");
    /// ```
    ///
    /// # Notes
    ///
    /// - Takes ownership of the argument.
    /// - Returned references borrow from `self`.
    /// - Access through shared references is thread-safe because there is no internal shared state.
    ///
    /// See also: [`String::into_std`].
    pub fn from_std(inner: std::string::String) -> Self {
        Self { inner }
    }

    /// Returns a string slice.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::String;
    /// let text = String::from_slice("text");
    /// assert_eq!(text.as_str(), "text");
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned `&str` borrows from `self`.
    /// - Access through shared references is thread-safe.
    pub fn as_str(&self) -> &str {
        &self.inner
    }

    /// Copies an `&str` into an owned string and records memory effects.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::String;
    /// let text = String::from_slice("copy");
    /// assert_eq!(text.as_str(), "copy");
    /// ```
    ///
    /// # Notes
    ///
    /// - Records the number of bytes copied from the input.
    /// - The caller owns the result.
    /// - Access through shared references is thread-safe because there is no internal shared state.
    pub fn from_slice(value: &str) -> Self {
        effects::record_mem_copy(value.len());
        Self::from_std(value.to_owned())
    }

    /// Appends text.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::String;
    /// let mut text = String::from_slice("re");
    /// text.push_str("ml");
    /// assert_eq!(text.as_str(), "reml");
    /// ```
    ///
    /// # Notes
    ///
    /// - The internal buffer may reallocate.
    /// - Writing requires an exclusive borrow of the string.
    pub fn push_str(&mut self, value: &str) {
        self.inner.push_str(value);
    }

    /// Converts to a standard library string.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::String;
    /// let text = String::from_slice("std");
    /// let value = text.into_std();
    /// assert_eq!(value, "std");
    /// ```
    ///
    /// # Notes
    ///
    /// - Consumes `self` and gives the string to the caller.
    /// - Moves the string without copying it.
    ///
    /// See also: [`String::from_std`].
    pub fn into_std(self) -> std::string::String {
        self.inner
    }

    /// Converts the text to bytes.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::String;
    /// let text = String::from_slice("bytes");
    /// let bytes = text.to_bytes();
    /// assert_eq!(bytes.as_slice(), b"bytes");
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies the UTF-8 bytes into a new [`Bytes`].
    /// - Records the number of bytes copied.
    /// - Access through shared references is thread-safe.
    ///
    /// See also: [`String::into_bytes`].
    pub fn to_bytes(&self) -> Bytes {
        Bytes::from_slice(self.inner.as_bytes())
    }

    /// Converts the text to owned bytes.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::String;
    /// let text = String::from_slice("move");
    /// let bytes = text.into_bytes().expect("utf8");
    /// assert_eq!(bytes.as_slice(), b"move");
    /// ```
    ///
    /// # Errors
    ///
    /// The current implementation always succeeds.
    ///
    /// # Notes
    ///
    /// - Consumes `self` and returns its UTF-8 bytes.
    /// - Records the number of bytes transferred.
    ///
    /// See also: [`String::to_bytes`].
    pub fn into_bytes(self) -> UnicodeResult<Bytes> {
        effects::record_transfer();
        Bytes::from_vec(self.inner.into_bytes())
    }

    /// Builds a string from bytes.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::{Bytes, String};
    /// let bytes = Bytes::from_slice(b"utf8");
    /// let text = String::from_bytes(bytes).expect("valid utf8");
    /// assert_eq!(text.as_str(), "utf8");
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` if the bytes are invalid UTF-8.
    ///
    /// # Notes
    ///
    /// - Consumes `bytes`.
    /// - The result owns its data and supports concurrent shared reads.
    pub fn from_bytes(bytes: Bytes) -> UnicodeResult<Self> {
        bytes.into_utf8().map(|s| s.into_owned())
    }

    /// Applies a Unicode normalization form.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::{NormalizationForm, String};
    /// let text = String::from_slice("e\u{301}");
    /// let normalized = text.normalize(NormalizationForm::Nfc).expect("normalize");
    /// assert_eq!(normalized.as_str(), "\u{e9}");
    /// ```
    ///
    /// # Errors
    ///
    /// The current implementation always succeeds.
    ///
    /// # Notes
    ///
    /// - Consumes `self` and builds a new string if needed.
    /// - Records copied bytes when normalization is required.
    ///
    /// See also: [`super::normalize`], [`super::NormalizationForm`].
    pub fn normalize(self, form: super::NormalizationForm) -> UnicodeResult<Self> {
        super::normalize(self, form)
    }
}

impl From<std::string::String> for String {
    fn from(value: std::string::String) -> Self {
        Self::from_std(value)
    }
}

impl From<&str> for String {
    fn from(value: &str) -> Self {
        Self::from_slice(value)
    }
}

impl From<Str<'_>> for String {
    fn from(value: Str<'_>) -> Self {
        value.into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::effects;

    #[test]
    fn from_str_records_mem_effects() {
        effects::take_recorded_effects();
        let _ = String::from_slice("text");
        let effects = effects::take_recorded_effects();
        assert!(effects.contains_mem());
        assert_eq!(effects.mem_bytes(), 4);
    }

    #[test]
    fn into_bytes_records_transfer() {
        let string = String::from_slice("text");
        effects::take_recorded_effects();
        let _ = string.into_bytes().expect("into_bytes ok");
        let effects = effects::take_recorded_effects();
        assert!(effects.contains_transfer());
    }
}
