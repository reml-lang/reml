//! Validates Unicode normalization and control characters in identifiers.
//!
//! Requires XID and NFC, rejects emoji and bidirectional controls, and checks joiner context.
//! When a locale is supplied, checks that it supports case conversion.

use super::{LocaleId, Str, String as TextString, UnicodeResult};
#[cfg(test)]
use super::UnicodeErrorKind;
#[cfg(test)]
const ZWJ: char = '\u{200D}';

/// Validates an identifier as an NFC string.
///
/// Uses `und` when no locale is supplied and checks bidirectional controls and joiners.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{prepare_identifier, Str};
///
/// let raw = Str::from("reml");
/// let prepared = prepare_identifier(&raw).expect("identifier");
/// assert_eq!(prepared.as_str(), "reml");
/// ```
///
/// # Errors
///
/// - Returns [`UnicodeErrorKind::InvalidIdentifier`] if the input is not in NFC.
/// - Returns [`UnicodeErrorKind::InvalidIdentifier`] for invalid characters or isolated joiners.
///
/// # Notes
///
/// - The caller owns the returned [`String`](super::String).
/// - The result owns its text independently of the input.
/// - Concurrent calls require no extra synchronization because they share no state.
///
/// See also: [`prepare_identifier_with_locale`], [`LocaleId`].
pub fn prepare_identifier(str_ref: &Str<'_>) -> UnicodeResult<TextString> {
    prepare_identifier_with_locale(str_ref, None)
}

/// Validates an identifier with a locale and returns its NFC string.
///
/// Checks that the locale supports case conversion before validating NFC
/// and rejecting invalid characters and isolated joiners.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{prepare_identifier_with_locale, LocaleId, Str};
///
/// let locale = LocaleId::parse("tr-TR").expect("locale");
/// let raw = Str::from("Reml");
/// let prepared = prepare_identifier_with_locale(&raw, Some(&locale)).expect("identifier");
/// assert_eq!(prepared.as_str(), "Reml");
/// ```
///
/// # Errors
///
/// - Returns [`UnicodeErrorKind::UnsupportedLocale`] if the locale is unsupported.
/// - Returns [`UnicodeErrorKind::InvalidIdentifier`] if the input is not in NFC.
/// - Returns [`UnicodeErrorKind::InvalidIdentifier`] for invalid characters or isolated joiners.
///
/// # Notes
///
/// - The caller owns the returned [`String`](super::String).
/// - Borrows `str_ref` only for the duration of the call.
/// - Concurrent calls require no extra synchronization because they share no state.
///
/// See also: [`prepare_identifier`], [`LocaleId`].
pub fn prepare_identifier_with_locale(
    str_ref: &Str<'_>,
    locale: Option<&LocaleId>,
) -> UnicodeResult<TextString> {
    let value = str_ref.as_str();
    reml_text_core::identifier::validate_identifier(value, locale)
        .map_err(|error| error.with_source_type())?;
    Ok(TextString::from_slice(value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use unicode_normalization::UnicodeNormalization;

    #[test]
    fn rejects_non_nfc_identifiers() {
        let raw = "cafe\u{0301}";
        let str_ref = Str::from(raw);
        let err = prepare_identifier(&str_ref).unwrap_err();
        assert_eq!(err.kind(), UnicodeErrorKind::InvalidIdentifier);
    }

    #[test]
    fn rejects_bidi_controls() {
        for control in ['\u{061C}', '\u{202E}', '\u{2067}'] {
            let raw = format!("foo{control}bar");
            let err = prepare_identifier(&Str::from(raw.as_str())).unwrap_err();
            assert_eq!(err.kind(), UnicodeErrorKind::InvalidIdentifier);
            assert_eq!(err.offset(), Some(3));
        }
    }

    #[test]
    fn checks_joiner_context_at_its_byte_offset() {
        for raw in ["س\u{200D}ل", "क्\u{200D}ष"] {
            assert!(prepare_identifier(&Str::from(raw)).is_ok(), "{raw}");
        }
        for raw in [
            "a\u{200D}",
            "a\u{200D}b",
            "日\u{200D}本",
            "س\u{200D}\u{200D}ل",
        ] {
            let err = prepare_identifier(&Str::from(raw)).unwrap_err();
            assert_eq!(err.kind(), UnicodeErrorKind::InvalidIdentifier);
            assert_eq!(err.offset(), raw.find(ZWJ));
        }
    }

    #[test]
    fn rejects_emoji_and_checks_xid_positions() {
        for (raw, offset) in [
            ("emoji👩🏽\u{200D}💻", 5),
            ("flag🇯🇵", 4),
            ("key1\u{FE0F}\u{20E3}", 4),
            ("", 0),
            ("1個", 0),
            ("count*", 5),
        ] {
            let error = prepare_identifier(&Str::from(raw)).unwrap_err();
            assert_eq!(error.kind(), UnicodeErrorKind::InvalidIdentifier);
            assert_eq!(error.offset(), Some(offset));
        }
        assert!(prepare_identifier(&Str::from("_個数1")).is_ok());
    }

    #[test]
    fn accepts_normalized_identifier() {
        let raw = "ユニコード";
        let str_ref = Str::from(raw);
        let prepared = prepare_identifier(&str_ref).expect("identifier");
        assert_eq!(prepared.as_str(), raw.nfc().collect::<String>());
    }

    #[test]
    fn locale_check_runs_before_conversion() {
        let raw = "foo";
        let str_ref = Str::from(raw);
        let locale = LocaleId::parse("az-Latn").expect("locale");
        let err = prepare_identifier_with_locale(&str_ref, Some(&locale)).unwrap_err();
        assert_eq!(err.kind(), UnicodeErrorKind::UnsupportedLocale);
    }
}
