//! Converts Unicode normalization forms and tests whether strings are normalized.
//!
//! Normalizes a Reml [`TextString`](crate::text::String) to NFC, NFD, NFKC, or NFKD
//! and checks whether a string already matches the requested form.
//! Entry points are [`normalize`](fn@crate::text::normalize) and [`is_normalized`](crate::text::is_normalized).

use unicode_normalization::{is_nfc, is_nfd, is_nfkc, is_nfkd, UnicodeNormalization};

use super::{effects, Str, String as TextString, UnicodeResult};

/// Unicode normalization form.
///
/// Distinguishes canonical and compatibility composition and decomposition.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::NormalizationForm;
/// let form = NormalizationForm::Nfc;
/// assert!(matches!(form, NormalizationForm::Nfc));
/// ```
///
/// # Notes
///
/// - The value is `Copy`.
/// - Holds no borrowed references.
/// - Shared reads are thread-safe.
///
/// See also: [`normalize`], [`is_normalized`].
#[derive(Debug, Clone, Copy)]
pub enum NormalizationForm {
    /// Canonical composition (NFC).
    Nfc,
    /// Canonical decomposition (NFD).
    Nfd,
    /// Compatibility composition (NFKC).
    Nfkc,
    /// Compatibility decomposition (NFKD).
    Nfkd,
}

/// Converts the string to the requested normalization form.
///
/// Reuses the input without copying when it is already normalized.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{normalize, NormalizationForm, String};
/// let text = String::from_slice("e\u{301}");
/// let normalized = normalize(text, NormalizationForm::Nfc).expect("normalize");
/// assert_eq!(normalized.as_str(), "\u{e9}");
/// ```
///
/// # Errors
///
/// The current implementation always succeeds.
///
/// # Notes
///
/// - Consumes the string and builds a new one only if needed.
/// - The result owns its contents.
/// - Access through shared references is thread-safe because there is no internal shared state.
/// - Records copy effects only when normalization changes the string.
///
/// See also: [`NormalizationForm`], [`is_normalized`].
pub fn normalize(string: TextString, form: NormalizationForm) -> UnicodeResult<TextString> {
    let owned = string.into_std();
    if is_normalized_str(owned.as_str(), form) {
        return Ok(TextString::from_std(owned));
    }
    let normalized = match form {
        NormalizationForm::Nfc => owned.nfc().collect::<std::string::String>(),
        NormalizationForm::Nfd => owned.nfd().collect::<std::string::String>(),
        NormalizationForm::Nfkc => owned.nfkc().collect::<std::string::String>(),
        NormalizationForm::Nfkd => owned.nfkd().collect::<std::string::String>(),
    };
    effects::record_mem_copy(normalized.len());
    Ok(TextString::from_std(normalized))
}

/// Checks whether the string is already normalized.
///
/// Tests the text against the specified normalization form.
///
/// # Examples
///
/// ```
/// use reml_runtime::text::{is_normalized, NormalizationForm, Str};
/// let text = Str::from("reml");
/// assert!(is_normalized(&text, NormalizationForm::Nfc));
/// ```
///
/// # Notes
///
/// - Borrows the input.
/// - The borrow is tied to `str_ref`.
/// - Shared reads are thread-safe.
///
/// See also: [`NormalizationForm`], [`normalize`].
pub fn is_normalized(str_ref: &Str<'_>, form: NormalizationForm) -> bool {
    is_normalized_str(str_ref.as_str(), form)
}

/// Tests a standard library string against the requested normalization form.
fn is_normalized_str(value: &str, form: NormalizationForm) -> bool {
    match form {
        NormalizationForm::Nfc => is_nfc(value),
        NormalizationForm::Nfd => is_nfd(value),
        NormalizationForm::Nfkc => is_nfkc(value),
        NormalizationForm::Nfkd => is_nfkd(value),
    }
}
