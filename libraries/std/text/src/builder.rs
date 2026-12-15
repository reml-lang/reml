//! Internal buffer for incremental text construction and effect tracking.
//!
//! `TextBuilder` accumulates UTF-8 bytes, converts them to `TextString`,
//! and tracks memory and transfer effects.

use super::{Bytes, Str, String as TextString, UnicodeResult};
use crate::prelude::iter::EffectSet;

/// Mutable buffer for incrementally building UTF-8 text.
///
/// Appends `Bytes`, `Str`, and grapheme text and converts the result to [`TextString`].
/// Accumulates memory effects during construction for later retrieval.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{Str, TextBuilder};
///
/// let mut builder = TextBuilder::new();
/// builder.push_str(&Str::from("Reml"));
/// let text = builder.finish().expect("utf8");
/// assert_eq!(text.as_str(), "Reml");
/// ```
///
/// # Notes
///
/// - The caller owns the [`TextBuilder`].
/// - The internal buffer lives as long as the builder.
/// - Concurrent reads through shared references are safe.
pub struct TextBuilder {
    /// Working buffer for UTF-8 bytes.
    buffer: Vec<u8>,
    /// Snapshot of effects recorded during construction.
    effects: EffectSet,
}

impl TextBuilder {
    /// Creates an empty builder.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::TextBuilder;
    ///
    /// let builder = TextBuilder::new();
    /// let _ = builder;
    /// ```
    pub fn new() -> Self {
        Self {
            buffer: Vec::new(),
            effects: EffectSet::PURE,
        }
    }

    /// Creates a builder with the given capacity.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::TextBuilder;
    ///
    /// let builder = TextBuilder::with_capacity(16);
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - Records a memory effect for the reserved capacity.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            buffer: Vec::with_capacity(capacity),
            effects: EffectSet::PURE.with_mem().with_mem_bytes(capacity),
        }
    }

    /// Reserves additional capacity.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::TextBuilder;
    ///
    /// let mut builder = TextBuilder::new();
    /// builder.reserve(32);
    /// ```
    ///
    /// # Notes
    ///
    /// - Records a memory increase of `additional` bytes.
    /// - Records the effect even if the buffer does not reallocate.
    pub fn reserve(&mut self, additional: usize) {
        if additional > 0 {
            self.record_allocation(additional);
        }
        self.buffer.reserve(additional);
    }

    /// Appends bytes.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::{Bytes, TextBuilder};
    ///
    /// let mut builder = TextBuilder::new();
    /// builder.push_bytes(&Bytes::from_slice(b"ab"));
    /// let text = builder.finish().expect("utf8");
    /// assert_eq!(text.as_str(), "ab");
    /// ```
    ///
    /// # Notes
    ///
    /// - Records the number of appended bytes in the effect metrics.
    pub fn push_bytes(&mut self, bytes: &Bytes) {
        let len = bytes.len();
        self.record_write(len);
        self.buffer.extend_from_slice(bytes.as_slice());
    }

    /// Appends a string.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::{Str, TextBuilder};
    ///
    /// let mut builder = TextBuilder::new();
    /// builder.push_str(&Str::from("cd"));
    /// let text = builder.finish().expect("utf8");
    /// assert_eq!(text.as_str(), "cd");
    /// ```
    ///
    /// # Notes
    ///
    /// - Records the number of appended bytes in the effect metrics.
    pub fn push_str(&mut self, value: &Str<'_>) {
        let len = value.len_bytes();
        self.record_write(len);
        self.buffer.extend_from_slice(value.as_str().as_bytes());
    }

    /// Appends grapheme text.
    ///
    /// `cluster` is expected to be a UTF-8 string containing one grapheme.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::TextBuilder;
    ///
    /// let mut builder = TextBuilder::new();
    /// builder.push_grapheme("🙂");
    /// let text = builder.finish().expect("utf8");
    /// assert_eq!(text.as_str(), "🙂");
    /// ```
    ///
    /// # Notes
    ///
    /// - Records the number of appended bytes in the effect metrics.
    pub fn push_grapheme(&mut self, cluster: &str) {
        let len = cluster.len();
        self.record_write(len);
        self.buffer.extend_from_slice(cluster.as_bytes());
    }

    /// Returns the current effect metrics.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::TextBuilder;
    ///
    /// let builder = TextBuilder::new();
    /// let effects = builder.effects();
    /// let _ = effects;
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies the lightweight [`EffectSet`].
    pub fn effects(&self) -> EffectSet {
        self.effects
    }

    /// Finishes construction and returns the `TextString` and recorded effects.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::{Str, TextBuilder};
    ///
    /// let mut builder = TextBuilder::new();
    /// builder.push_str(&Str::from("ok"));
    /// let (text, effects) = builder.finish_with_effects().expect("utf8");
    /// assert_eq!(text.as_str(), "ok");
    /// let _ = effects;
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`super::UnicodeErrorKind::InvalidUtf8`]
    /// if the accumulated bytes are invalid UTF-8.
    ///
    /// # Notes
    ///
    /// - The caller owns the returned [`TextString`] and [`EffectSet`].
    /// - Moves the buffer without copying it.
    pub fn finish_with_effects(self) -> UnicodeResult<(TextString, EffectSet)> {
        #[cfg(debug_assertions)]
        let ptr = self.buffer.as_ptr();
        let mut effects = self.effects;
        effects.mark_transfer();
        let string = Bytes::from_vec(self.buffer)?.into_string()?;
        #[cfg(debug_assertions)]
        {
            debug_assert_eq!(
                string.as_str().as_ptr(),
                ptr,
                "TextBuilder::finish は Vec<u8> のアロケーションを再利用する必要があります"
            );
        }
        Ok((string, effects))
    }

    /// Finishes construction and returns only the string.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::text::{Str, TextBuilder};
    ///
    /// let mut builder = TextBuilder::new();
    /// builder.push_str(&Str::from("hello"));
    /// let text = builder.finish().expect("utf8");
    /// assert_eq!(text.as_str(), "hello");
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`super::UnicodeErrorKind::InvalidUtf8`]
    /// if the accumulated bytes are invalid UTF-8.
    ///
    /// # Notes
    ///
    /// - The caller owns the returned [`TextString`].
    pub fn finish(self) -> UnicodeResult<TextString> {
        self.finish_with_effects().map(|(string, _)| string)
    }

    /// Adds the appended byte count to the effect metrics.
    fn record_write(&mut self, bytes: usize) {
        self.record_allocation(bytes);
        if bytes > 0 {
            self.effects.mark_mut();
        }
    }

    /// Records added capacity in the memory effects.
    fn record_allocation(&mut self, bytes: usize) {
        if bytes == 0 {
            return;
        }
        self.effects.mark_mem();
        self.effects.record_mem_bytes(bytes);
    }
}

/// Convenience constructor for `TextBuilder`.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::builder;
///
/// let builder = builder();
/// let _ = builder;
/// ```
pub fn builder() -> TextBuilder {
    TextBuilder::new()
}

impl Default for TextBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_mem_bytes_on_pushes() {
        let mut builder = TextBuilder::new();
        builder.push_bytes(&Bytes::from_slice(b"ab"));
        builder.push_str(&Str::from("cd"));
        builder.push_grapheme("ef");
        let effects = builder.effects();
        assert_eq!(effects.mem_bytes(), 6);
    }

    #[test]
    fn finish_reuses_allocation() {
        let mut builder = TextBuilder::with_capacity(4);
        builder.push_str(&Str::from("test"));
        let ptr = builder.buffer.as_ptr();
        let len = builder.buffer.len();
        let (string, effects) = builder.finish_with_effects().expect("finish ok");
        assert_eq!(string.as_str(), "test");
        assert!(effects.mem_bytes() >= len);
        assert_eq!(string.as_str().as_ptr(), ptr);
        assert!(effects.contains_transfer());
    }
}
