//! Unicode error details and diagnostic codes.
//!
//! The parser and diagnostic code share these Unicode error details so that
//! each error kind maps to a stable diagnostic code.
//! See [`UnicodeDetail`] and [`unicode_diagnostic_code`].

use reml_text_core::UnicodeError;
use reml_text_core::UnicodeErrorKind;

/// Unicode error details shared by the parser and diagnostics.
///
/// # Examples
///
/// ```
/// # use reml_syntax::unicode::UnicodeDetail;
/// # use reml_text_core::UnicodeErrorKind;
/// let detail = UnicodeDetail::new(UnicodeErrorKind::InvalidUtf8)
///     .with_phase("lex.identifier")
///     .with_offset(Some(12));
/// assert_eq!(detail.kind(), UnicodeErrorKind::InvalidUtf8);
/// ```
///
/// # Notes
///
/// - This value owns the error details shared by the parser and diagnostics.
/// - Returned references borrow from `self`.
/// - Shared references are safe to use across threads.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnicodeDetail {
    /// Unicode error kind.
    #[cfg_attr(feature = "schema", schemars(with = "String"))]
    kind: UnicodeErrorKind,
    /// Byte offset of the error.
    offset: Option<u32>,
    /// Phase in which the error occurred.
    phase: Option<String>,
    /// Fragment of the raw input.
    raw: Option<String>,
    /// Locale associated with the error.
    locale: Option<String>,
    /// Identifier profile associated with the error.
    profile: Option<String>,
}

impl UnicodeDetail {
    /// Extracts details from a `UnicodeError`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::unicode::UnicodeDetail;
    /// # use reml_text_core::{UnicodeError, UnicodeErrorKind};
    /// # let error = UnicodeError::invalid_utf8(0);
    /// let detail = UnicodeDetail::from_error(&error);
    /// assert_eq!(detail.kind(), UnicodeErrorKind::InvalidUtf8);
    /// ```
    ///
    /// # Notes
    ///
    /// The caller owns the returned copy of the details from `error`.
    pub fn from_error(error: &UnicodeError) -> Self {
        Self {
            kind: error.kind(),
            offset: error.offset().and_then(|value| u32::try_from(value).ok()),
            phase: Some(error.phase().to_string()),
            raw: None,
            locale: None,
            profile: None,
        }
    }

    /// Creates details with only the error kind set.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::unicode::UnicodeDetail;
    /// # use reml_text_core::UnicodeErrorKind;
    /// let detail = UnicodeDetail::new(UnicodeErrorKind::InvalidUtf8);
    /// assert_eq!(detail.kind(), UnicodeErrorKind::InvalidUtf8);
    /// ```
    ///
    /// # Notes
    ///
    /// The caller owns the result and can add details through the `with_*` methods.
    pub fn new(kind: UnicodeErrorKind) -> Self {
        Self {
            kind,
            offset: None,
            phase: None,
            raw: None,
            locale: None,
            profile: None,
        }
    }

    /// Sets the phase in which the error occurred.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::unicode::UnicodeDetail;
    /// # use reml_text_core::UnicodeErrorKind;
    /// let detail = UnicodeDetail::new(UnicodeErrorKind::InvalidUtf8)
    ///     .with_phase("lex.identifier");
    /// assert_eq!(detail.phase(), "lex.identifier");
    /// ```
    ///
    /// # Notes
    ///
    /// The result owns the phase as a `String`.
    pub fn with_phase(mut self, phase: impl Into<String>) -> Self {
        self.phase = Some(phase.into());
        self
    }

    /// Attaches a fragment of the raw input.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::unicode::UnicodeDetail;
    /// # use reml_text_core::UnicodeErrorKind;
    /// let detail = UnicodeDetail::new(UnicodeErrorKind::InvalidUtf8)
    ///     .with_raw("0xFF");
    /// assert_eq!(detail.raw(), Some("0xFF"));
    /// ```
    ///
    /// # Notes
    ///
    /// The result owns the fragment as a `String`.
    pub fn with_raw(mut self, raw: impl Into<String>) -> Self {
        self.raw = Some(raw.into());
        self
    }

    /// Attaches the locale.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::unicode::UnicodeDetail;
    /// # use reml_text_core::UnicodeErrorKind;
    /// let detail = UnicodeDetail::new(UnicodeErrorKind::UnsupportedLocale)
    ///     .with_locale("ja-JP");
    /// assert_eq!(detail.locale(), Some("ja-JP"));
    /// ```
    ///
    /// # Notes
    ///
    /// The result owns the locale as a `String`.
    pub fn with_locale(mut self, locale: impl Into<String>) -> Self {
        self.locale = Some(locale.into());
        self
    }

    /// Attaches the identifier profile.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::unicode::UnicodeDetail;
    /// # use reml_text_core::UnicodeErrorKind;
    /// let detail = UnicodeDetail::new(UnicodeErrorKind::InvalidIdentifier)
    ///     .with_profile("reml.identifier");
    /// assert_eq!(detail.profile(), Some("reml.identifier"));
    /// ```
    ///
    /// # Notes
    ///
    /// The result owns the profile as a `String`.
    pub fn with_profile(mut self, profile: impl Into<String>) -> Self {
        self.profile = Some(profile.into());
        self
    }

    /// Sets the byte offset of the error.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::unicode::UnicodeDetail;
    /// # use reml_text_core::UnicodeErrorKind;
    /// let detail = UnicodeDetail::new(UnicodeErrorKind::InvalidUtf8)
    ///     .with_offset(Some(4));
    /// assert_eq!(detail.offset(), Some(4));
    /// ```
    ///
    /// # Notes
    ///
    /// The caller owns the updated value. The offset is measured in bytes.
    pub fn with_offset(mut self, offset: Option<u32>) -> Self {
        self.offset = offset;
        self
    }

    /// Returns the error kind.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::unicode::UnicodeDetail;
    /// # use reml_text_core::UnicodeErrorKind;
    /// let detail = UnicodeDetail::new(UnicodeErrorKind::InvalidUtf8);
    /// assert_eq!(detail.kind(), UnicodeErrorKind::InvalidUtf8);
    /// ```
    ///
    /// # Notes
    ///
    /// Copies the error kind from `self`.
    pub fn kind(&self) -> UnicodeErrorKind {
        self.kind
    }

    /// Returns the label for the error kind.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::unicode::UnicodeDetail;
    /// # use reml_text_core::UnicodeErrorKind;
    /// let detail = UnicodeDetail::new(UnicodeErrorKind::InvalidUtf8);
    /// assert_eq!(detail.kind_label(), "invalid_utf8");
    /// ```
    ///
    /// # Notes
    ///
    /// Returns a reference to a static string.
    pub fn kind_label(&self) -> &'static str {
        unicode_kind_label(self.kind)
    }

    /// Returns the byte offset of the error, if set.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::unicode::UnicodeDetail;
    /// # use reml_text_core::UnicodeErrorKind;
    /// let detail = UnicodeDetail::new(UnicodeErrorKind::InvalidUtf8)
    ///     .with_offset(Some(8));
    /// assert_eq!(detail.offset(), Some(8));
    /// ```
    ///
    /// # Notes
    ///
    /// Copies the offset from `self`.
    pub fn offset(&self) -> Option<u32> {
        self.offset
    }

    /// Returns the phase label, using the default for the error kind if unset.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::unicode::UnicodeDetail;
    /// # use reml_text_core::UnicodeErrorKind;
    /// let detail = UnicodeDetail::new(UnicodeErrorKind::InvalidIdentifier);
    /// assert_eq!(detail.phase(), "lex.identifier");
    /// ```
    ///
    /// # Notes
    ///
    /// Borrows the stored phase or a static default.
    pub fn phase(&self) -> &str {
        self.phase
            .as_deref()
            .unwrap_or_else(|| default_unicode_phase(self.kind))
    }

    /// Returns the raw input fragment, if set.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::unicode::UnicodeDetail;
    /// # use reml_text_core::UnicodeErrorKind;
    /// let detail = UnicodeDetail::new(UnicodeErrorKind::InvalidUtf8)
    ///     .with_raw("0xEF");
    /// assert_eq!(detail.raw(), Some("0xEF"));
    /// ```
    ///
    /// # Notes
    ///
    /// Borrows the stored fragment from `self`.
    pub fn raw(&self) -> Option<&str> {
        self.raw.as_deref()
    }

    /// Returns the locale, if set.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::unicode::UnicodeDetail;
    /// # use reml_text_core::UnicodeErrorKind;
    /// let detail = UnicodeDetail::new(UnicodeErrorKind::UnsupportedLocale)
    ///     .with_locale("en-US");
    /// assert_eq!(detail.locale(), Some("en-US"));
    /// ```
    ///
    /// # Notes
    ///
    /// Borrows the stored locale from `self`.
    pub fn locale(&self) -> Option<&str> {
        self.locale.as_deref()
    }

    /// Returns the identifier profile, if set.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_syntax::unicode::UnicodeDetail;
    /// # use reml_text_core::UnicodeErrorKind;
    /// let detail = UnicodeDetail::new(UnicodeErrorKind::InvalidIdentifier)
    ///     .with_profile("reml.identifier");
    /// assert_eq!(detail.profile(), Some("reml.identifier"));
    /// ```
    ///
    /// # Notes
    ///
    /// Borrows the stored profile from `self`.
    pub fn profile(&self) -> Option<&str> {
        self.profile.as_deref()
    }
}

/// Returns the default phase name for a Unicode error kind.
fn default_unicode_phase(kind: UnicodeErrorKind) -> &'static str {
    match kind {
        UnicodeErrorKind::InvalidIdentifier => "lex.identifier",
        UnicodeErrorKind::UnsupportedLocale => "lex.locale",
        _ => "unicode",
    }
}

/// Returns the label for a Unicode error kind.
fn unicode_kind_label(kind: UnicodeErrorKind) -> &'static str {
    match kind {
        UnicodeErrorKind::InvalidUtf8 => "invalid_utf8",
        UnicodeErrorKind::UnsupportedScalar => "unsupported_scalar",
        UnicodeErrorKind::UnsupportedLocale => "unsupported_locale",
        UnicodeErrorKind::InvalidIdentifier => "invalid_identifier",
        UnicodeErrorKind::InvalidRange => "invalid_range",
        UnicodeErrorKind::DecodeFailure => "decode_failure",
        UnicodeErrorKind::EncodeFailure => "encode_failure",
    }
}

/// Returns the diagnostic code for a Unicode error kind.
///
/// # Examples
///
/// ```
/// # use reml_syntax::unicode::unicode_diagnostic_code;
/// # use reml_text_core::UnicodeErrorKind;
/// assert_eq!(
///     unicode_diagnostic_code(UnicodeErrorKind::InvalidUtf8),
///     "unicode.invalid_utf8"
/// );
/// ```
///
/// # Notes
///
/// Returns a reference to a static string.
pub fn unicode_diagnostic_code(kind: UnicodeErrorKind) -> &'static str {
    match kind {
        UnicodeErrorKind::InvalidUtf8 => "unicode.invalid_utf8",
        UnicodeErrorKind::UnsupportedScalar => "unicode.unsupported_scalar",
        UnicodeErrorKind::UnsupportedLocale => "unicode.unsupported_locale",
        UnicodeErrorKind::InvalidIdentifier => "unicode.invalid_identifier",
        UnicodeErrorKind::InvalidRange => "unicode.invalid_range",
        UnicodeErrorKind::DecodeFailure => "unicode.decode_failure",
        UnicodeErrorKind::EncodeFailure => "unicode.encode_failure",
    }
}
