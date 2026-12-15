//! Error types and metadata for Unicode operations.
//!
//! Text and Unicode APIs share [`UnicodeError`](crate::text::UnicodeError) for classifying failures
//! and carrying additional context.

use crate::io::IoError;
pub use reml_text_core::UnicodeErrorKind;
pub use reml_text_core::error::UnicodeErrorRecord;

pub type UnicodeError = reml_text_core::error::UnicodeFailure<IoError>;

/// Unicode error kind.
///
/// Classifies Unicode failures for diagnostics and recovery decisions.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::UnicodeErrorKind;
///
/// let kind = UnicodeErrorKind::InvalidIdentifier;
/// assert_eq!(kind, UnicodeErrorKind::InvalidIdentifier);
/// ```
#[cfg(test)]
mod projection_tests {
    use super::*;
    use crate::io::{IoError, IoErrorKind};

    #[test]
    fn public_unicode_error_record_has_four_fields_and_hides_internal_source() {
        let error = UnicodeError::new(UnicodeErrorKind::DecodeFailure, "decode failed")
            .with_offset(7)
            .with_phase("decode")
            .with_source(IoError::new(IoErrorKind::UnexpectedEof, "truncated input"));
        let public = error.to_public_record();
        assert_eq!(public.kind, UnicodeErrorKind::DecodeFailure);
        assert_eq!(public.message, "decode failed");
        assert_eq!(public.offset, Some(7));
        assert_eq!(public.phase, "decode");
        assert_eq!(
            error.source().expect("internal source").message(),
            "truncated input"
        );
    }

    #[test]
    fn seven_unicode_error_kind_tags_follow_declaration_order() {
        let kinds = [
            UnicodeErrorKind::InvalidUtf8,
            UnicodeErrorKind::UnsupportedScalar,
            UnicodeErrorKind::UnsupportedLocale,
            UnicodeErrorKind::InvalidIdentifier,
            UnicodeErrorKind::InvalidRange,
            UnicodeErrorKind::DecodeFailure,
            UnicodeErrorKind::EncodeFailure,
        ];
        assert_eq!(kinds.map(UnicodeErrorKind::tag), [0, 1, 2, 3, 4, 5, 6]);
    }
}

/// Unicode effect flags.
///
/// Indicates which effects Unicode APIs recorded.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::UnicodeEffectInfo;
///
/// let info = UnicodeEffectInfo {
///     effect_mem: true,
///     effect_unicode: false,
/// };
/// assert!(info.effect_mem);
/// ```
#[derive(Debug, Clone, Copy)]
pub struct UnicodeEffectInfo {
    /// Whether a memory copy effect was recorded.
    pub effect_mem: bool,
    /// Whether a Unicode conversion effect was recorded.
    pub effect_unicode: bool,
}

/// Result type for Unicode operations.
///
/// Standard `Result` type used by Unicode APIs.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{UnicodeResult, UnicodeError, UnicodeErrorKind};
///
/// fn example() -> UnicodeResult<()> {
///     Err(UnicodeError::new(UnicodeErrorKind::InvalidRange, "invalid range"))
/// }
/// let _ = example();
/// ```
pub type UnicodeResult<T> = Result<T, UnicodeError>;
