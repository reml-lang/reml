//! Locale IDs and support information for the `std.text` facade.
//!
//! Normalizes locale IDs for case mapping and width calculation and checks support.
//! IDs are limited to a small subset of BCP 47 and are associated
//! with the locale table supplied by this implementation.

use std::str::FromStr;

use super::{UnicodeError, UnicodeErrorKind, UnicodeResult};

/// Locale ID used by the text facade.
///
/// Normalizes the input string and stores its canonical representation.
///
/// # Examples
///
/// ```
/// use reml_text_core::locale::LocaleId;
///
/// let id = LocaleId::parse("  JA-jp ").expect("locale parse");
/// assert_eq!(id.canonical(), "ja-JP");
/// ```
///
/// # Notes
///
/// - The caller owns the [`LocaleId`].
/// - The ID owns its text independently of input lifetimes.
/// - Concurrent reads through shared references are safe.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocaleId {
    canonical: String,
}

impl LocaleId {
    /// Parses a locale ID.
    ///
    /// Lowercases the language subtag, uppercases the region, and
    /// title-cases the script subtag.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::locale::LocaleId;
    ///
    /// let id = LocaleId::parse("tr-tr").expect("locale parse");
    /// assert_eq!(id.canonical(), "tr-TR");
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` for an empty string or an invalid language subtag.
    ///
    /// # Notes
    ///
    /// - The caller owns the returned [`LocaleId`].
    /// - Borrows the input only for the duration of the call.
    /// - The result holds no mutable references and supports concurrent shared reads.
    pub fn parse(raw: impl AsRef<str>) -> UnicodeResult<Self> {
        let canonical = canonicalize_locale(raw.as_ref())
            .ok_or_else(|| unsupported_locale("locale id is empty or invalid", None))?;
        Ok(Self { canonical })
    }

    /// Returns the normalized locale ID.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::locale::LocaleId;
    ///
    /// let id = LocaleId::parse("ja-jp").expect("locale parse");
    /// assert_eq!(id.canonical(), "ja-JP");
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a borrowed string.
    /// - The returned `&str` borrows from `self`.
    /// - The immutable ID can safely be shared between threads.
    pub fn canonical(&self) -> &str {
        &self.canonical
    }

    /// Returns the undefined locale `und`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::locale::LocaleId;
    ///
    /// let id = LocaleId::und();
    /// assert_eq!(id.canonical(), "und");
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned [`LocaleId`].
    /// - The ID owns its text and holds no borrowed references.
    /// - Concurrent reads through shared references are safe.
    pub fn und() -> Self {
        Self {
            canonical: "und".to_string(),
        }
    }
}

impl Default for LocaleId {
    fn default() -> Self {
        LocaleId::und()
    }
}

impl FromStr for LocaleId {
    type Err = UnicodeError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        LocaleId::parse(s)
    }
}

impl AsRef<str> for LocaleId {
    fn as_ref(&self) -> &str {
        self.canonical()
    }
}

/// Checks whether the requested operation is supported for the locale.
pub fn ensure_locale_supported(locale: &LocaleId, scope: LocaleScope) -> UnicodeResult<()> {
    let Some(entry) = find_entry(locale.canonical()) else {
        return Err(unsupported_locale(
            &format!(
                "locale `{}` is not registered for {} operations",
                locale.canonical(),
                scope.as_str()
            ),
            None,
        ));
    };
    if !entry.scope.supports(scope) {
        return Err(unsupported_locale(
            &format!(
                "locale `{}` does not opt into {} operations",
                locale.canonical(),
                scope.as_str()
            ),
            entry.fallback,
        ));
    }
    if entry.status != LocaleSupportStatus::Supported {
        return Err(unsupported_locale(
            &format!(
                "locale `{}` is only {} for {} operations",
                locale.canonical(),
                entry.status,
                scope.as_str()
            ),
            entry.fallback,
        ));
    }
    Ok(())
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Operation that uses the locale.
pub enum LocaleScope {
    /// Case conversion, such as uppercasing and lowercasing.
    Case,
    /// Width operations, such as display width calculation.
    Width,
}

impl LocaleScope {
    /// Formats the scope for use in messages.
    fn as_str(&self) -> &'static str {
        match self {
            LocaleScope::Case => "case",
            LocaleScope::Width => "width",
        }
    }
}

/// Locale support status.
///
/// Describes support for the operations provided by `std.text`.
///
/// # Examples
///
/// ```
/// use reml_text_core::locale::LocaleSupportStatus;
///
/// let status = LocaleSupportStatus::Supported;
/// assert_eq!(status.to_string(), "supported");
/// ```
///
/// # Notes
///
/// - The returned value is `Copy`.
/// - The value has no mutable state and can safely be shared between threads.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocaleSupportStatus {
    /// Fully supported.
    Supported,
    /// Partially supported.
    Partial,
    /// Planned and currently unavailable.
    Planned,
}

impl std::fmt::Display for LocaleSupportStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LocaleSupportStatus::Supported => write!(f, "supported"),
            LocaleSupportStatus::Partial => write!(f, "partial"),
            LocaleSupportStatus::Planned => write!(f, "planned"),
        }
    }
}

/// Locale table entry.
struct LocaleEntry {
    /// Canonical locale ID.
    id: &'static str,
    /// Supported operations.
    scope: LocaleScopeSet,
    /// Support status.
    status: LocaleSupportStatus,
    /// Suggested fallback when unsupported.
    fallback: Option<&'static str>,
}

#[derive(Clone, Copy)]
/// Bit set of supported operations.
struct LocaleScopeSet {
    /// Enables case conversion.
    case: bool,
    /// Enables width conversion.
    width: bool,
}

impl LocaleScopeSet {
    /// Enables only case conversion.
    const fn case() -> Self {
        Self {
            case: true,
            width: false,
        }
    }

    /// Enables only width conversion.
    const fn width() -> Self {
        Self {
            case: false,
            width: true,
        }
    }

    /// Enables both case conversion and width conversion.
    const fn both() -> Self {
        Self {
            case: true,
            width: true,
        }
    }

    /// Checks whether the specified scope is enabled.
    fn supports(&self, scope: LocaleScope) -> bool {
        match scope {
            LocaleScope::Case => self.case,
            LocaleScope::Width => self.width,
        }
    }
}

/// Support table for known locales.
const LOCALE_TABLE: &[LocaleEntry] = &[
    LocaleEntry {
        id: "und",
        scope: LocaleScopeSet::both(),
        status: LocaleSupportStatus::Supported,
        fallback: None,
    },
    LocaleEntry {
        id: "ja-JP",
        scope: LocaleScopeSet::both(),
        status: LocaleSupportStatus::Supported,
        fallback: Some("und"),
    },
    LocaleEntry {
        id: "tr-TR",
        scope: LocaleScopeSet::case(),
        status: LocaleSupportStatus::Supported,
        fallback: Some("und"),
    },
    LocaleEntry {
        id: "az-Latn",
        scope: LocaleScopeSet::case(),
        status: LocaleSupportStatus::Planned,
        fallback: Some("tr-TR"),
    },
    LocaleEntry {
        id: "zh-TW",
        scope: LocaleScopeSet::width(),
        status: LocaleSupportStatus::Planned,
        fallback: Some("ja-JP"),
    },
];

/// Looks up an entry by canonical ID.
fn find_entry(id: &str) -> Option<&'static LocaleEntry> {
    LOCALE_TABLE
        .iter()
        .find(|entry| entry.id.eq_ignore_ascii_case(id))
}

/// Normalizes a locale ID to the supported subset of BCP 47.
fn canonicalize_locale(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    for (index, part) in trimmed.split('-').filter(|seg| !seg.is_empty()).enumerate() {
        let canonical = if index == 0 {
            let lower = part.to_ascii_lowercase();
            if !(2..=8).contains(&lower.len()) || !lower.chars().all(|c| c.is_ascii_alphabetic()) {
                return None;
            }
            lower
        } else if part.len() == 2 && part.chars().all(|c| c.is_ascii_alphabetic()) {
            part.to_ascii_uppercase()
        } else if part.len() == 4 && part.chars().all(|c| c.is_ascii_alphabetic()) {
            let mut chars = part.chars();
            let mut script = String::new();
            if let Some(first) = chars.next() {
                script.push(first.to_ascii_uppercase());
            }
            script.extend(chars.map(|ch| ch.to_ascii_lowercase()));
            script
        } else if part.chars().all(|c| c.is_ascii_digit()) {
            part.to_string()
        } else {
            part.to_ascii_lowercase()
        };
        parts.push(canonical);
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("-"))
    }
}

/// Creates an error for an unsupported locale.
fn unsupported_locale(message: &str, fallback: Option<&'static str>) -> UnicodeError {
    let mut full_message = String::from(message);
    if let Some(fallback) = fallback {
        full_message.push_str(&format!(" (try `{fallback}` instead)"));
    }
    UnicodeError::new(UnicodeErrorKind::UnsupportedLocale, full_message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonicalizes_basic_ids() {
        let id = LocaleId::parse("  JA-jp ").expect("locale parse");
        assert_eq!(id.canonical(), "ja-JP");
    }

    #[test]
    fn rejects_invalid_ids() {
        assert!(LocaleId::parse("").is_err());
        assert!(LocaleId::parse("1").is_err());
    }

    #[test]
    fn errors_for_planned_locale() {
        let id = LocaleId::parse("az-Latn").expect("locale parse");
        let err = ensure_locale_supported(&id, LocaleScope::Case).unwrap_err();
        assert_eq!(err.kind(), UnicodeErrorKind::UnsupportedLocale);
        assert!(err.message().contains("partial") || err.message().contains("planned"));
    }
}
