//! Utilities for representing locations in source code.
//!
//! Defines a common byte offset convention for lexing and diagnostics.
//! `Span` and `SpanTagged` associate byte ranges with source values.

use serde::{Deserialize, Serialize};
use std::fmt;

/// A half-open source range.
///
/// `start` and `end` are byte offsets defining the range `[start, end)`.
/// The constructor clamps an end before the start to the start, yielding an empty range.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Span {
    /// The starting byte offset.
    pub start: u32,
    /// The exclusive ending byte offset.
    pub end: u32,
}

impl Span {
    /// Creates a span, clamping an end before the start to the start.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::span::Span;
    ///
    /// let span = Span::new(3, 8);
    /// assert_eq!(span.start, 3);
    /// assert_eq!(span.end, 8);
    /// ```
    pub fn new(start: u32, end: u32) -> Self {
        if end < start {
            Self { start, end: start }
        } else {
            Self { start, end }
        }
    }

    /// Returns the span's length in bytes.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::span::Span;
    ///
    /// let span = Span::new(2, 5);
    /// assert_eq!(span.len(), 3);
    /// ```
    pub fn len(&self) -> u32 {
        self.end.saturating_sub(self.start)
    }

    /// Returns whether the span is empty.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::span::Span;
    ///
    /// let span = Span::new(4, 4);
    /// assert!(span.is_empty());
    /// ```
    pub fn is_empty(&self) -> bool {
        self.start >= self.end
    }
}

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}..{})", self.start, self.end)
    }
}

/// A value paired with its `Span`.
///
/// Preserves the source location associated with a diagnostic, AST node, or other value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpanTagged<T> {
    /// The associated source location.
    pub span: Span,
    /// The associated value.
    pub value: T,
}

impl<T> SpanTagged<T> {
    /// Pairs a value with a span.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::span::{Span, SpanTagged};
    ///
    /// let tagged = SpanTagged::new("name", Span::new(1, 5));
    /// assert_eq!(tagged.value, "name");
    /// ```
    pub fn new(value: T, span: Span) -> Self {
        Self { span, value }
    }

    /// Maps the associated value while preserving the span.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::span::{Span, SpanTagged};
    ///
    /// let tagged = SpanTagged::new(10, Span::new(0, 2));
    /// let mapped = tagged.map(|value| value.to_string());
    /// assert_eq!(mapped.value, "10");
    /// ```
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> SpanTagged<U> {
        SpanTagged {
            span: self.span,
            value: f(self.value),
        }
    }
}

impl From<Span> for reml_mir::MirSpan {
    fn from(span: Span) -> Self {
        Self {
            start: span.start,
            end: span.end,
        }
    }
}
