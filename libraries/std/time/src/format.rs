//! Timestamp formatting and parsing for the `std.time` facade.
//!
//! Validates locales, checks support for RFC 3339, Unix, and custom formats,
//! and records the runtime's text effects.

mod icu;

use super::{
    timestamp_from_total_nanos, TimeError, TimeFormat, TimeResult, Timestamp, NANOS_PER_SECOND_I128,
};
use crate::text::{self, LocaleId, Str, String as TextString};
use icu::resolve_custom_pattern;
use time::format_description::{well_known::Rfc3339, OwnedFormatItem};
use time::parsing::Parsed;
use time::{Date, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};

const RFC3339_LABEL: &str = "rfc3339";
const UNIX_LABEL: &str = "unix";

/// Locale availability for the `std.time` facade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LocaleStatus {
    /// Implemented and available.
    Supported,
    /// Planned and unavailable.
    Planned,
    /// Deprecated and scheduled for removal.
    #[allow(dead_code)]
    Deprecated,
}

impl LocaleStatus {
    /// Returns whether the locale is available.
    fn is_supported(&self) -> bool {
        matches!(self, LocaleStatus::Supported)
    }

    /// Returns a display name for the status.
    fn as_str(&self) -> &'static str {
        match self {
            LocaleStatus::Supported => "supported",
            LocaleStatus::Planned => "planned",
            LocaleStatus::Deprecated => "deprecated",
        }
    }
}

/// Entry in the time facade's locale support table.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TimeLocaleEntry {
    /// Normalized locale ID.
    pub id: &'static str,
    /// Whether RFC 3339 formatting is supported.
    pub supports_rfc3339: bool,
    /// Whether Unix formatting is supported.
    pub supports_unix: bool,
    /// Whether custom formatting is supported.
    pub supports_custom: bool,
    /// Locale availability.
    pub status: LocaleStatus,
    /// Fallback locale ID.
    pub fallback: Option<&'static str>,
    /// Specification notes.
    #[allow(dead_code)]
    pub notes: &'static str,
}

impl TimeLocaleEntry {
    /// Checks whether the specified format is supported.
    fn supports_format(&self, fmt: &TimeFormat) -> bool {
        match fmt {
            TimeFormat::Rfc3339 => self.supports_rfc3339,
            TimeFormat::Unix => self.supports_unix,
            TimeFormat::Custom(_) => self.supports_custom,
        }
    }
}

include!("locale_table_data.rs");

/// Formats a timestamp.
///
/// When `locale` is omitted, uses the undefined locale (`und`).
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::{format, TimeFormat, Timestamp};
/// let ts = Timestamp::from_parts(1, 500_000_000);
/// let text = format(ts, &TimeFormat::Unix).expect("format");
/// assert_eq!(text.as_str(), "1.5");
/// ```
///
/// # Errors
///
/// - The locale is unregistered or does not support the format.
/// - The timestamp is outside the representable range.
///
/// # Notes
///
/// - The caller owns the returned `TextString`.
/// - Input references are only used during the call and are absent from the result.
/// - Access through shared references is thread-safe because all internal state can be shared.
pub fn format(ts: Timestamp, fmt: &TimeFormat) -> TimeResult<TextString> {
    format_with_locale(ts, fmt, None)
}

/// Formats a timestamp using the specified locale.
///
/// # Examples
///
/// ```
/// # use reml_runtime::text::LocaleId;
/// # use reml_runtime::time::{format_with_locale, TimeFormat, Timestamp};
/// let ts = Timestamp::from_parts(1, 0);
/// let locale = LocaleId::und();
/// let text = format_with_locale(ts, &TimeFormat::Unix, Some(&locale)).expect("format");
/// assert_eq!(text.as_str(), "1");
/// ```
///
/// # Errors
///
/// - The locale is unregistered or does not support the format.
/// - The timestamp is outside the representable range.
///
/// # Notes
///
/// - The caller owns the returned `TextString`.
/// - Input references are only used during the call and are absent from the result.
/// - Access through shared references is thread-safe because all internal state can be shared.
pub fn format_with_locale(
    ts: Timestamp,
    fmt: &TimeFormat,
    locale: Option<&LocaleId>,
) -> TimeResult<TextString> {
    ts.require_wall("time format")?;
    let locale = validate_locale(locale.cloned().unwrap_or_else(LocaleId::und), fmt)?;
    match fmt {
        TimeFormat::Rfc3339 => format_rfc3339(ts, &locale),
        TimeFormat::Unix => format_unix(ts, &locale),
        TimeFormat::Custom(pattern) => format_custom(ts, pattern, &locale),
    }
}

/// Parses a timestamp from a string.
///
/// When `locale` is omitted, uses the undefined locale (`und`).
///
/// # Examples
///
/// ```
/// # use reml_runtime::text::Str;
/// # use reml_runtime::time::{parse, TimeFormat};
/// let input = Str::from("1.5");
/// let ts = parse(&input, &TimeFormat::Unix).expect("parse");
/// assert_eq!(ts.seconds(), 1);
/// assert_eq!(ts.nanos(), 500_000_000);
/// ```
///
/// # Errors
///
/// - The string does not match the format.
/// - The locale is unregistered or does not support the format.
///
/// # Notes
///
/// - The caller owns the returned `Timestamp`.
/// - Input references are only used during the call and are absent from the result.
/// - Access through shared references is thread-safe because all internal state can be shared.
pub fn parse(input: &Str<'_>, fmt: &TimeFormat) -> TimeResult<Timestamp> {
    parse_with_locale(input, fmt, None)
}

/// Parses a timestamp from a string using the specified locale.
///
/// # Examples
///
/// ```
/// # use reml_runtime::text::{LocaleId, Str};
/// # use reml_runtime::time::{parse_with_locale, TimeFormat};
/// let input = Str::from("1");
/// let locale = LocaleId::und();
/// let ts = parse_with_locale(&input, &TimeFormat::Unix, Some(&locale)).expect("parse");
/// assert_eq!(ts.seconds(), 1);
/// assert_eq!(ts.nanos(), 0);
/// ```
///
/// # Errors
///
/// - The string does not match the format.
/// - The locale is unregistered or does not support the format.
///
/// # Notes
///
/// - The caller owns the returned `Timestamp`.
/// - Input references are only used during the call and are absent from the result.
/// - Access through shared references is thread-safe because all internal state can be shared.
pub fn parse_with_locale(
    input: &Str<'_>,
    fmt: &TimeFormat,
    locale: Option<&LocaleId>,
) -> TimeResult<Timestamp> {
    let locale = validate_locale(locale.cloned().unwrap_or_else(LocaleId::und), fmt)?;
    text::record_text_unicode_event(input.len_bytes());
    match fmt {
        TimeFormat::Rfc3339 => parse_rfc3339(input, &locale),
        TimeFormat::Unix => parse_unix(input, &locale),
        TimeFormat::Custom(pattern) => parse_custom(input, pattern, &locale),
    }
}

/// Formats a timestamp as RFC 3339.
fn format_rfc3339(ts: Timestamp, locale: &LocaleId) -> TimeResult<TextString> {
    let datetime = timestamp_to_offset_datetime(ts)?;
    let formatted = datetime
        .format(&Rfc3339)
        .map_err(|err| invalid_format_error(err, RFC3339_LABEL, locale))?;
    text::record_text_unicode_event(formatted.len());
    Ok(TextString::from_std(formatted))
}

/// Formats a timestamp as Unix epoch seconds.
fn format_unix(ts: Timestamp, _locale: &LocaleId) -> TimeResult<TextString> {
    let total = ts.total_nanoseconds();
    let sign = if total < 0 { "-" } else { "" };
    let abs_total = total.abs();
    let seconds = abs_total / NANOS_PER_SECOND_I128;
    let nanos = (abs_total % NANOS_PER_SECOND_I128) as i64;
    let mut output = format!("{sign}{seconds}");
    if nanos != 0 {
        let mut frac = format!("{nanos:09}");
        while frac.ends_with('0') {
            frac.pop();
        }
        output.push('.');
        output.push_str(&frac);
    }
    text::record_text_unicode_event(output.len());
    Ok(TextString::from_std(output))
}

/// Formats a timestamp using a custom pattern.
fn format_custom(ts: Timestamp, pattern: &str, locale: &LocaleId) -> TimeResult<TextString> {
    let description = custom_description(pattern, locale)?;
    let datetime = timestamp_to_offset_datetime(ts)?;
    let formatted = datetime
        .format(description.as_slice())
        .map_err(|err| invalid_format_error(err, pattern, locale))?;
    text::record_text_unicode_event(formatted.len());
    Ok(TextString::from_std(formatted))
}

/// Parses an RFC 3339 timestamp.
fn parse_rfc3339(input: &Str<'_>, locale: &LocaleId) -> TimeResult<Timestamp> {
    OffsetDateTime::parse(input.as_str(), &Rfc3339)
        .map_err(|err| invalid_format_error(err, RFC3339_LABEL, locale))
        .and_then(timestamp_from_datetime)
}

/// Parses a timestamp from Unix epoch seconds.
fn parse_unix(input: &Str<'_>, locale: &LocaleId) -> TimeResult<Timestamp> {
    let text = input.as_str().trim();
    if text.is_empty() {
        return Err(
            TimeError::invalid_format("unix timestamp string cannot be empty")
                .with_format_pattern(UNIX_LABEL.to_string())
                .with_locale(locale.canonical().to_string()),
        );
    }
    let (sign, digits) = parse_sign(text)?;
    let (seconds_part, frac_part) = split_fraction(digits);
    let seconds = if seconds_part.is_empty() {
        0
    } else {
        seconds_part
            .parse::<i128>()
            .map_err(|_| invalid_unix_number(text, locale))?
    };
    let nanos = frac_part
        .map(|part| parse_fractional_nanos(part, locale))
        .transpose()?
        .unwrap_or(0);
    let total = seconds
        .checked_mul(NANOS_PER_SECOND_I128)
        .and_then(|whole| whole.checked_add(nanos))
        .and_then(|absolute| absolute.checked_mul(sign))
        .ok_or_else(|| TimeError::time_overflow("Unix timestamp is out of range"))?;
    timestamp_from_total_nanos(total)
}

/// Parses a timestamp using a custom pattern.
fn parse_custom(input: &Str<'_>, pattern: &str, locale: &LocaleId) -> TimeResult<Timestamp> {
    let description = custom_description(pattern, locale)?;
    let mut parsed = Parsed::new();
    let rest = parsed
        .parse_items(input.as_str().as_bytes(), &description)
        .map_err(|err| invalid_format_error(err, pattern, locale))?;
    if !rest.is_empty() {
        return Err(invalid_format_error(
            "unexpected trailing input",
            pattern,
            locale,
        ));
    }
    let date = Date::try_from(parsed).map_err(|err| invalid_format_error(err, pattern, locale))?;
    let time = if parsed.hour_24().is_none()
        && parsed.minute().is_none()
        && parsed.second().is_none()
        && parsed.subsecond().is_none()
    {
        Time::MIDNIGHT
    } else {
        Time::try_from(parsed).map_err(|err| invalid_format_error(err, pattern, locale))?
    };
    let offset = if parsed.offset_hour().is_some() {
        let offset = UtcOffset::try_from(parsed)
            .map_err(|err| invalid_format_error(err, pattern, locale))?;
        if i64::from(offset.whole_seconds()).abs() > super::timezone::MAX_OFFSET_SECONDS {
            return Err(invalid_format_error(
                "offset exceeds 18 hours",
                pattern,
                locale,
            ));
        }
        offset
    } else {
        UtcOffset::UTC
    };
    timestamp_from_datetime(PrimitiveDateTime::new(date, time).assume_offset(offset))
}

/// Converts a timestamp to `OffsetDateTime`.
fn timestamp_to_offset_datetime(ts: Timestamp) -> TimeResult<OffsetDateTime> {
    let total = ts.total_nanoseconds();
    OffsetDateTime::from_unix_timestamp_nanos(total).map_err(|err| {
        TimeError::time_overflow(format!(
            "timestamp could not be represented as OffsetDateTime: {err}"
        ))
    })
}

/// Builds a timestamp from an `OffsetDateTime`.
fn timestamp_from_datetime(datetime: OffsetDateTime) -> TimeResult<Timestamp> {
    timestamp_from_total_nanos(datetime.unix_timestamp_nanos())
}

fn custom_description(pattern: &str, locale: &LocaleId) -> TimeResult<Vec<OwnedFormatItem>> {
    if pattern.trim().is_empty() {
        return Err(
            TimeError::invalid_format("custom time format pattern cannot be empty")
                .with_locale(locale.canonical().to_string())
                .with_format_pattern(pattern.to_string()),
        );
    }
    resolve_custom_pattern(pattern).map_err(|error| {
        error
            .with_locale(locale.canonical())
            .with_format_pattern(pattern)
    })
}

/// Validates the locale's existence, availability, and format support.
fn validate_locale(locale: LocaleId, fmt: &TimeFormat) -> TimeResult<LocaleId> {
    let canonical = locale.canonical().to_string();
    let pattern = pattern_label(fmt);
    let Some(entry) = TIME_LOCALE_TABLE
        .iter()
        .find(|entry| entry.id.eq_ignore_ascii_case(&canonical))
    else {
        return Err(unknown_locale_error(&canonical, &pattern));
    };
    if !entry.status.is_supported() {
        return Err(locale_status_error(&canonical, entry, &pattern));
    }
    if !entry.supports_format(fmt) {
        return Err(locale_format_error(&canonical, fmt, entry, &pattern));
    }
    Ok(locale)
}

/// Returns the display label for the format.
fn pattern_label(fmt: &TimeFormat) -> String {
    match fmt {
        TimeFormat::Rfc3339 => RFC3339_LABEL.to_string(),
        TimeFormat::Unix => UNIX_LABEL.to_string(),
        TimeFormat::Custom(pattern) => pattern.clone(),
    }
}

/// Splits a signed number into its sign and magnitude.
fn parse_sign(input: &str) -> TimeResult<(i128, &str)> {
    if let Some(rest) = input.strip_prefix('-') {
        Ok((-1, rest))
    } else if let Some(rest) = input.strip_prefix('+') {
        Ok((1, rest))
    } else {
        Ok((1, input))
    }
}

/// Splits at the decimal point into integer and fractional parts.
fn split_fraction(input: &str) -> (&str, Option<&str>) {
    if let Some((int_part, frac_part)) = input.split_once('.') {
        (int_part, Some(frac_part))
    } else {
        (input, None)
    }
}

/// Normalizes the fractional part to nine digits and reads it as nanoseconds.
fn parse_fractional_nanos(frac: &str, locale: &LocaleId) -> TimeResult<i128> {
    if frac.is_empty() {
        return Ok(0);
    }
    let mut digits = String::with_capacity(9);
    for ch in frac.chars() {
        if !ch.is_ascii_digit() {
            return Err(invalid_unix_number(frac, locale));
        }
        if digits.len() < 9 {
            digits.push(ch);
        }
    }
    while digits.len() < 9 {
        digits.push('0');
    }
    digits
        .parse::<i128>()
        .map_err(|_| invalid_unix_number(frac, locale))
}

/// Creates an error for an invalid Unix timestamp number.
fn invalid_unix_number(input: &str, locale: &LocaleId) -> TimeError {
    TimeError::invalid_format(format!("`{input}` is not a valid unix timestamp"))
        .with_format_pattern(UNIX_LABEL.to_string())
        .with_locale(locale.canonical().to_string())
}

/// Converts a formatting error to a `TimeError`.
fn invalid_format_error(
    err: impl std::fmt::Display,
    pattern: &str,
    locale: &LocaleId,
) -> TimeError {
    TimeError::invalid_format(format!("{err}"))
        .with_format_pattern(pattern.to_string())
        .with_locale(locale.canonical().to_string())
}

/// Creates an error for an unregistered locale.
fn unknown_locale_error(canonical: &str, pattern: &str) -> TimeError {
    TimeError::invalid_format(format!(
        "locale `{canonical}` is not registered for std.time formatting"
    ))
    .with_locale(canonical.to_string())
    .with_format_pattern(pattern.to_string())
}

/// Creates an error for an unavailable locale.
fn locale_status_error(canonical: &str, entry: &TimeLocaleEntry, pattern: &str) -> TimeError {
    let mut message = format!(
        "locale `{canonical}` is not available (status: {})",
        entry.status.as_str()
    );
    if let Some(fallback) = entry.fallback {
        message.push_str(&format!(" (try `{fallback}`)"));
    }
    TimeError::invalid_format(message)
        .with_locale(canonical.to_string())
        .with_format_pattern(pattern.to_string())
}

/// Creates an error for a format unavailable in the locale.
fn locale_format_error(
    canonical: &str,
    fmt: &TimeFormat,
    entry: &TimeLocaleEntry,
    pattern: &str,
) -> TimeError {
    let mut message = format!(
        "locale `{canonical}` does not support {} formats",
        format_kind(fmt)
    );
    if let Some(fallback) = entry.fallback {
        message.push_str(&format!(" (try `{fallback}`)"));
    }
    TimeError::invalid_format(message)
        .with_locale(canonical.to_string())
        .with_format_pattern(pattern.to_string())
}

/// Returns the display name of the format kind.
fn format_kind(fmt: &TimeFormat) -> &'static str {
    match fmt {
        TimeFormat::Rfc3339 => "RFC3339",
        TimeFormat::Unix => "Unix",
        TimeFormat::Custom(_) => "custom",
    }
}
