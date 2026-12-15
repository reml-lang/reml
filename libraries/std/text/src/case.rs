//! Unicode case conversion for the `std.text` facade.
//!
//! Handles default Unicode casing and locale-specific rules through
//! [`to_upper`](crate::text::to_upper) and [`to_lower`](crate::text::to_lower).

use super::{
    effects,
    locale::{ensure_locale_supported, LocaleId, LocaleScope},
    String as TextString, UnicodeResult,
};
use reml_text_core::unicode_case;

/// Converts the string to uppercase.
///
/// Applies Unicode casing with the Turkish locale's rules for `i` and `I`.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{to_upper, LocaleId, String};
///
/// let locale = LocaleId::und();
/// let input = String::from_slice("core πß");
/// let upper = to_upper(input, &locale).expect("upper");
/// assert_eq!(upper.as_str(), "CORE ΠSS");
/// ```
///
/// # Errors
///
/// Returns `Err` if the locale does not support case conversion.
///
/// # Notes
///
/// - Consumes the input [`String`] and reuses it when possible.
/// - The returned [`String`] owns its text.
/// - Concurrent reads through shared references are safe.
///
/// See also: [`to_lower`]
pub fn to_upper(string: TextString, locale: &LocaleId) -> UnicodeResult<TextString> {
    map_case(string, locale, CaseOperation::Upper)
}

/// Converts the string to lowercase.
///
/// Applies Unicode casing with the Turkish locale's rules for `i` and `I`.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{to_lower, LocaleId, String};
///
/// let locale = LocaleId::parse("tr-TR").expect("locale");
/// let input = String::from_slice("Iİ");
/// let lower = to_lower(input, &locale).expect("lower");
/// assert_eq!(lower.as_str(), "ıi");
/// ```
///
/// # Errors
///
/// Returns `Err` if the locale does not support case conversion.
///
/// # Notes
///
/// - Consumes the input [`String`] and reuses it when possible.
/// - The returned [`String`] owns its text.
/// - Concurrent reads through shared references are safe.
///
/// See also: [`to_upper`]
pub fn to_lower(string: TextString, locale: &LocaleId) -> UnicodeResult<TextString> {
    map_case(string, locale, CaseOperation::Lower)
}

/// Applies Unicode case folding to the string.
///
/// Unicodeの完全な既定のCase Foldingを適用する。
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{to_casefold, String};
///
/// let input = String::from_slice("Straße");
/// let folded = to_casefold(input).expect("casefold");
/// assert_eq!(folded.as_str(), "strasse");
/// ```
///
/// # Notes
///
/// - Consumes the input [`String`] and reuses it when possible.
/// - The returned [`String`] owns its text.
/// - Concurrent reads through shared references are safe.
pub fn to_casefold(string: TextString) -> UnicodeResult<TextString> {
    let owned = string.into_std();
    let folded = unicode_case::to_casefold(&owned);
    if folded == owned {
        return Ok(TextString::from_std(owned));
    }
    effects::record_mem_copy(folded.len());
    Ok(TextString::from_std(folded))
}

/// Internal case conversion operation.
enum CaseOperation {
    Upper,
    Lower,
}

/// Applies the requested case conversion operation.
fn map_case(
    string: TextString,
    locale: &LocaleId,
    operation: CaseOperation,
) -> UnicodeResult<TextString> {
    ensure_locale_supported(locale, LocaleScope::Case)?;
    let owned = string.into_std();
    let transformed = apply_case(owned.as_str(), locale, operation);
    if transformed == owned {
        return Ok(TextString::from_std(owned));
    }
    effects::record_mem_copy(transformed.len());
    Ok(TextString::from_std(transformed))
}

/// Applies case conversion with locale-specific adjustments.
fn apply_case(input: &str, locale: &LocaleId, operation: CaseOperation) -> String {
    if locale.canonical().starts_with("tr") {
        return match operation {
            CaseOperation::Upper => map_turkish_upper(input),
            CaseOperation::Lower => map_turkish_lower(input),
        };
    }
    default_case(input, operation)
}

/// Applies default Unicode case mappings in sequence.
fn default_case(input: &str, operation: CaseOperation) -> String {
    let mut buffer = String::with_capacity(input.len());
    for ch in input.chars() {
        match operation {
            CaseOperation::Upper => unicode_case::push_scalar_uppercase(&mut buffer, ch),
            CaseOperation::Lower => unicode_case::push_scalar_lowercase(&mut buffer, ch),
        }
    }
    buffer
}

/// Applies uppercase mapping for Turkish.
fn map_turkish_upper(input: &str) -> String {
    let mut buffer = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            'i' => buffer.push('İ'),
            'ı' => buffer.push('I'),
            _ => unicode_case::push_scalar_uppercase(&mut buffer, ch),
        }
    }
    buffer
}

/// Applies lowercase mapping for Turkish.
fn map_turkish_lower(input: &str) -> String {
    let mut buffer = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            'I' => buffer.push('ı'),
            'İ' => buffer.push('i'),
            _ => unicode_case::push_scalar_lowercase(&mut buffer, ch),
        }
    }
    buffer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_locale_uses_unicode_case_mapping() {
        let locale = LocaleId::und();
        let input = TextString::from_slice("core πß");
        let upper = to_upper(input.clone(), &locale).expect("upper");
        assert_eq!(upper.as_str(), "CORE ΠSS");
        let lower = to_lower(upper, &locale).expect("lower");
        assert_eq!(lower.as_str(), "core πss");
    }

    #[test]
    fn turkish_locale_handles_dotted_i() {
        let locale = LocaleId::parse("tr-TR").expect("locale");
        let mut input = TextString::from_slice("iıIİ");
        let upper = to_upper(input.clone(), &locale).expect("upper");
        assert_eq!(upper.as_str(), "İIIİ");
        input = TextString::from_slice("Iİ");
        let lower = to_lower(input, &locale).expect("lower");
        assert_eq!(lower.as_str(), "ıi");
    }

    #[test]
    fn unsupported_locale_errors() {
        let locale = LocaleId::parse("az-Latn").expect("locale");
        let err = to_upper(TextString::from_slice("test"), &locale).unwrap_err();
        assert_eq!(
            err.kind(),
            super::super::UnicodeErrorKind::UnsupportedLocale
        );
    }

    #[test]
    fn casefold_preserves_width_and_applies_full_mapping() {
        let input = TextString::from_slice("Straße Σς Ａ İ K ①");
        let folded = to_casefold(input).expect("casefold");
        assert_eq!(folded.as_str(), "strasse σσ ａ i\u{0307} k ①");
    }
}
