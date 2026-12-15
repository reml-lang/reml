use crate::UnicodeErrorKind;

/// 入出力を伴わない検査で用いるエラー。
pub type UnicodeError = UnicodeFailure<std::convert::Infallible>;
pub type UnicodeResult<T> = Result<T, UnicodeError>;

impl UnicodeError {
    /// ランタイム側でのみ入出力エラーを付与できるようにする。
    pub fn with_source_type<E>(self) -> UnicodeFailure<E> {
        UnicodeFailure {
            kind: self.kind,
            message: self.message,
            offset: self.offset,
            phase: self.phase,
            source: None,
        }
    }
}

/// Unicode error corresponding to the specification's `UnicodeError`.
///
/// Classifies failures with [`UnicodeErrorKind`] and can carry a byte offset,
/// a phase label, and an underlying I/O error.
///
/// # Examples
///
/// ```
/// use reml_text_core::{UnicodeError, UnicodeErrorKind};
///
/// let err = UnicodeError::new(UnicodeErrorKind::InvalidUtf8, "invalid UTF-8");
/// assert_eq!(err.kind(), UnicodeErrorKind::InvalidUtf8);
/// ```
///
/// # Notes
///
/// - The caller owns the created [`UnicodeError`].
/// - `offset` is measured in bytes.
///
/// See also: [`UnicodeErrorKind`], [`UnicodeResult`].
#[derive(Debug, Clone)]
pub struct UnicodeFailure<E> {
    /// Failure kind.
    kind: UnicodeErrorKind,
    /// Short human-readable message.
    message: String,
    /// Byte offset in the input.
    offset: Option<usize>,
    /// Static label identifying the phase.
    phase: &'static str,
    /// Underlying I/O error.
    source: Option<Box<E>>,
}

/// Stable four-field representation for the public read-only Reml `UnicodeError` record.
///
/// The original [`UnicodeError`] retains the internal I/O cause for diagnostic conversion.
/// The public record contains only the exposed fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnicodeErrorRecord {
    pub kind: UnicodeErrorKind,
    pub message: String,
    pub offset: Option<usize>,
    pub phase: String,
}

impl<E> UnicodeFailure<E> {
    /// Creates a Unicode error from a kind and message.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::{UnicodeError, UnicodeErrorKind};
    ///
    /// let err = UnicodeError::new(UnicodeErrorKind::InvalidRange, "range error");
    /// assert_eq!(err.message(), "range error");
    /// ```
    ///
    /// # Notes
    ///
    /// - `phase` defaults to `"unicode"`.
    /// - `offset` and `source` are initially absent.
    pub fn new(kind: UnicodeErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            offset: None,
            phase: "unicode",
            source: None,
        }
    }

    /// Attaches an offset.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::{UnicodeError, UnicodeErrorKind};
    ///
    /// let err = UnicodeError::new(UnicodeErrorKind::DecodeFailure, "decode failed")
    ///     .with_offset(12);
    /// assert_eq!(err.offset(), Some(12));
    /// ```
    ///
    /// # Notes
    ///
    /// - `offset` is measured in bytes.
    pub fn with_offset(mut self, offset: usize) -> Self {
        self.offset = Some(offset);
        self
    }

    /// Creates a malformed UTF-8 error.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::{UnicodeError, UnicodeErrorKind};
    ///
    /// let err = UnicodeError::invalid_utf8(3);
    /// assert_eq!(err.kind(), UnicodeErrorKind::InvalidUtf8);
    /// assert_eq!(err.offset(), Some(3));
    /// ```
    ///
    /// # Notes
    ///
    /// - Uses the fixed message `"byte sequence is not valid UTF-8"`.
    pub fn invalid_utf8(offset: usize) -> Self {
        Self::new(
            UnicodeErrorKind::InvalidUtf8,
            "byte sequence is not valid UTF-8",
        )
        .with_offset(offset)
    }

    /// Attaches a phase label.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::{UnicodeError, UnicodeErrorKind};
    ///
    /// let err = UnicodeError::new(UnicodeErrorKind::EncodeFailure, "encode failed")
    ///     .with_phase("emit");
    /// assert_eq!(err.phase(), "emit");
    /// ```
    ///
    /// # Notes
    ///
    /// - Uses `phase` as a static identifier.
    pub fn with_phase(mut self, phase: &'static str) -> Self {
        self.phase = phase;
        self
    }

    /// Attaches an underlying I/O error.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::{error::UnicodeFailure, UnicodeErrorKind};
    ///
    /// let io_err = std::io::Error::other("io failed");
    /// let err = UnicodeFailure::new(UnicodeErrorKind::DecodeFailure, "decode failed")
    ///     .with_source(io_err);
    /// assert!(err.source().is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - Takes ownership of the supplied `E`.
    pub fn with_source(mut self, source: E) -> Self {
        self.source = Some(Box::new(source));
        self
    }

    /// Returns the error kind.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::{UnicodeError, UnicodeErrorKind};
    ///
    /// let err = UnicodeError::new(UnicodeErrorKind::InvalidIdentifier, "invalid");
    /// assert_eq!(err.kind(), UnicodeErrorKind::InvalidIdentifier);
    /// ```
    pub fn kind(&self) -> UnicodeErrorKind {
        self.kind
    }

    /// Returns the error message.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::{UnicodeError, UnicodeErrorKind};
    ///
    /// let err = UnicodeError::new(UnicodeErrorKind::InvalidRange, "range error");
    /// assert_eq!(err.message(), "range error");
    /// ```
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Returns the error offset.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::{UnicodeError, UnicodeErrorKind};
    ///
    /// let err = UnicodeError::new(UnicodeErrorKind::InvalidUtf8, "invalid")
    ///     .with_offset(5);
    /// assert_eq!(err.offset(), Some(5));
    /// ```
    pub fn offset(&self) -> Option<usize> {
        self.offset
    }

    /// Returns the phase.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::{UnicodeError, UnicodeErrorKind};
    ///
    /// let err = UnicodeError::new(UnicodeErrorKind::DecodeFailure, "decode failed")
    ///     .with_phase("decode");
    /// assert_eq!(err.phase(), "decode");
    /// ```
    pub fn phase(&self) -> &'static str {
        self.phase
    }

    /// Returns the underlying I/O error.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::{error::UnicodeFailure, UnicodeErrorKind};
    ///
    /// let io_err = std::io::Error::other("io failed");
    /// let err = UnicodeFailure::new(UnicodeErrorKind::EncodeFailure, "encode failed")
    ///     .with_source(io_err);
    /// assert!(err.source().is_some());
    /// ```
    pub fn source(&self) -> Option<&E> {
        self.source.as_deref()
    }

    /// Projects the four public fields into the read-only record without losing information.
    pub fn to_public_record(&self) -> UnicodeErrorRecord {
        UnicodeErrorRecord {
            kind: self.kind,
            message: self.message.clone(),
            offset: self.offset,
            phase: self.phase.to_string(),
        }
    }
}
