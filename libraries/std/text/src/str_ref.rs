use std::borrow::Cow;

use super::{effects, Bytes, GraphemeIter, UnicodeResult};

/// UTF-8 text view corresponding to the specification's `Str`.
///
/// Wraps a `Cow<'a, str>` that can hold a borrowed `&str` or an owned `String`.
/// A borrowed value is a text view, while a `'static` value can own its text.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::Str;
/// let borrowed = Str::from("reml");
/// assert_eq!(borrowed.as_str(), "reml");
/// ```
///
/// # Notes
///
/// - An owned value keeps the string internally and can have a `'static` lifetime.
/// - A borrowed value is tied to its input lifetime.
/// - Concurrent reads through shared references are safe.
///
/// See also: [`String`], [`Bytes`].
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct Str<'a> {
    /// Internal UTF-8 string representation.
    inner: Cow<'a, str>,
}

impl<'a> Str<'a> {
    /// Builds a `Str` from a `Cow<str>`.
    ///
    /// Accepts borrowed or owned input and keeps owned text without copying.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::borrow::Cow;
    /// use reml_runtime::text::Str;
    /// let borrowed = Str::from_cow(Cow::Borrowed("rem"));
    /// let owned = Str::from_cow(Cow::Owned("l".to_string()));
    /// assert_eq!(borrowed.as_str(), "rem");
    /// assert_eq!(owned.as_str(), "l");
    /// ```
    ///
    /// # Notes
    ///
    /// - Moves the string from `Cow::Owned` without copying it.
    /// - `Cow::Borrowed` remains tied to the input lifetime.
    pub fn from_cow(inner: Cow<'a, str>) -> Self {
        Self { inner }
    }

    /// Returns a string slice.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::Str;
    /// let text = Str::from("text");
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

    /// Returns the UTF-8 byte length.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::Str;
    /// let text = Str::from("hi");
    /// assert_eq!(text.len_bytes(), 2);
    /// ```
    ///
    /// # Notes
    ///
    /// - The result measures bytes independently of the scalar or grapheme count.
    pub fn len_bytes(&self) -> usize {
        self.inner.len()
    }

    /// Converts the text to bytes.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::Str;
    /// let text = Str::from("bytes");
    /// let bytes = text.to_bytes();
    /// assert_eq!(bytes.as_slice(), b"bytes");
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies the UTF-8 bytes into a new [`Bytes`].
    /// - Records the byte count as a copy effect.
    /// - Access through shared references is thread-safe.
    ///
    /// See also: [`Str::len_bytes`], [`Bytes`].
    pub fn to_bytes(&self) -> Bytes {
        effects::record_mem_copy(self.len_bytes());
        Bytes::from_slice_untracked(self.inner.as_bytes())
    }

    /// Converts to an owned string.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::Str;
    /// let text = Str::from("owned");
    /// let owned = text.into_owned();
    /// assert_eq!(owned.as_str(), "owned");
    /// ```
    ///
    /// # Notes
    ///
    /// - Consumes `self` and returns an owned string.
    /// - The result owns its data and supports concurrent shared reads.
    pub fn into_owned(self) -> super::String {
        super::String::from_std(self.inner.into_owned())
    }

    /// Iterates over Unicode extended grapheme clusters.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::Str;
    /// let text = Str::from("a\u{310}e\u{301}");
    /// let graphemes: Vec<&str> = text.iter_graphemes().collect();
    /// assert_eq!(graphemes.len(), 2);
    /// ```
    ///
    /// # Notes
    ///
    /// - The iterator borrows from `self`.
    /// - Access through shared references is thread-safe.
    pub fn iter_graphemes(&self) -> GraphemeIter<'_> {
        GraphemeIter::new(self.as_str())
    }

    /// Builds UTF-8 text from bytes.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::{Bytes, Str};
    /// let bytes = Bytes::from_slice(b"utf8");
    /// let text = Str::from_bytes(bytes).expect("valid utf8");
    /// assert_eq!(text.as_str(), "utf8");
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` if the byte sequence is not valid UTF-8.
    ///
    /// # Notes
    ///
    /// - Consumes `bytes`.
    /// - Returns an owned `Str<'static>` independent of the input lifetime.
    ///
    /// See also: [`Bytes::into_utf8`].
    pub fn from_bytes(bytes: Bytes) -> UnicodeResult<Str<'static>> {
        bytes.into_utf8()
    }
}

impl<'a> From<&'a str> for Str<'a> {
    /// Builds a borrowed `Str` from an `&str`.
    fn from(value: &'a str) -> Self {
        Self::from_cow(Cow::Borrowed(value))
    }
}

impl Str<'static> {
    /// Builds an owned `Str<'static>` from a string.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::Str;
    /// let text = Str::owned("reml".to_string());
    /// assert_eq!(text.as_str(), "reml");
    /// ```
    ///
    /// # Notes
    ///
    /// - Takes ownership of `value`.
    /// - Access through shared references is thread-safe.
    pub fn owned(value: std::string::String) -> Self {
        Str::from_cow(Cow::Owned(value))
    }
}

impl From<std::string::String> for Str<'static> {
    /// Builds an owned `Str<'static>` from a `String`.
    fn from(value: std::string::String) -> Self {
        Str::owned(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::effects;
    use std::{collections::HashMap, hash::BuildHasher};

    #[test]
    fn equality_order_and_hash_use_the_original_utf8() {
        let composed = Str::from("é\0");
        let owned = Str::owned(composed.as_str().to_owned());
        let decomposed = Str::from("e\u{0301}\0");
        let keys = HashMap::from([(composed.clone(), 1), (decomposed.clone(), 2)]);
        let hasher = keys.hasher();
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[&owned], 1);
        assert!(decomposed < composed);
        assert_eq!(hasher.hash_one(&composed), hasher.hash_one(&owned));
        assert_eq!(
            hasher.hash_one(&composed),
            hasher.hash_one(composed.as_str())
        );
        assert_eq!(
            hasher.hash_one(&decomposed),
            hasher.hash_one(decomposed.as_str())
        );
    }

    #[test]
    fn to_bytes_records_mem_effects_once() {
        effects::take_recorded_effects();
        let s = Str::from("abc");
        let _ = s.to_bytes();
        let effects = effects::take_recorded_effects();
        assert!(effects.contains_mem());
        assert_eq!(effects.mem_bytes(), 3);
    }
}
