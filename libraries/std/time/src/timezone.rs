//! Time zone resolution and conversion for `std.time`.
//!
//! Handles UTC and explicit fixed offsets and provides
//! [`Timezone`], [`timezone()`], [`local()`], [`utc()`], and [`convert_timezone`] internally.
//!
//! # Notes
//!
//! - Examples in this module are marked `ignore`.

use super::{Duration, TimeError, TimeResult, Timestamp, NANOS_PER_SECOND_I128};
use crate::{
    io::time_env_snapshot,
    runtime::api::guard_time_capability,
    stage::{StageId, StageRequirement},
};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// Capability required for resolving a time zone name.
const LOOKUP_CAPABILITY: &str = "time.timezone.lookup";
/// Capability required for looking up the local time zone.
const LOCAL_CAPABILITY: &str = "time.timezone.local";
/// Largest supported offset in seconds, corresponding to 18 hours in either direction.
pub(super) const MAX_OFFSET_SECONDS: i64 = 18 * 60 * 60;
/// Scope for time capabilities.
const TIME_EFFECT_SCOPE: &[&str] = &["time"];
/// Time zone representation for `std.time`.
///
/// Holds a fixed offset and name for time zone resolution and conversion.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime::time::timezone::utc;
/// let tz = utc();
/// assert_eq!(tz.name(), "UTC");
/// ```
///
/// # Notes
///
/// - `Timezone` owns its name string.
/// - Returned references borrow from `self`.
/// - The immutable state can safely be shared between threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Timezone {
    /// Time zone name.
    name: String,
    /// Offset from UTC.
    offset: Duration,
}

impl<'de> Deserialize<'de> for Timezone {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Snapshot {
            name: String,
            offset: Duration,
        }
        let snapshot = Snapshot::deserialize(deserializer)?;
        let resolved = timezone(&snapshot.name).map_err(serde::de::Error::custom)?;
        if resolved.offset() != snapshot.offset {
            return Err(serde::de::Error::custom(
                "timezoneのoffsetがproviderの解決結果と一致しません",
            ));
        }
        Ok(resolved)
    }
}

impl Timezone {
    /// Returns the time zone name.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// # use reml_runtime::time::timezone::utc;
    /// let tz = utc();
    /// assert_eq!(tz.name(), "UTC");
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned string is borrowed.
    /// - Returned references borrow from `self`.
    /// - Access through shared references is thread-safe.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the offset from UTC.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// # use reml_runtime::time::timezone::utc;
    /// let tz = utc();
    /// assert_eq!(tz.offset().seconds(), 0);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned [`Duration`] is copied.
    /// - The copy can be used independently of `self`.
    /// - The immutable `Duration` can safely be shared between threads.
    pub fn offset(&self) -> Duration {
        self.offset
    }
}

/// Returns the UTC time zone.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime::time::timezone::utc;
/// let tz = utc();
/// assert_eq!(tz.name(), "UTC");
/// ```
///
/// # Notes
///
/// - The caller owns the returned `Timezone`.
/// - `Timezone` holds no borrowed references.
/// - `Timezone` can safely be shared between threads.
///
/// See also: [`timezone`], [`local`]
pub fn utc() -> Timezone {
    Timezone {
        name: "UTC".into(),
        offset: Duration::zero(),
    }
}

/// Resolves a time zone by name.
///
/// Accepts UTC aliases and explicit offset formats such as `UTC+09:00`.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime::time::timezone::timezone;
/// let tz = timezone("UTC+09:00").unwrap();
/// assert_eq!(tz.offset().seconds(), 9 * 3600);
/// ```
///
/// # Errors
///
/// - Returns `Err` if the capability is denied.
/// - Returns `Err` for an empty string or unsupported format.
/// - Returns `Err` for an offset beyond 18 hours in either direction.
///
/// # Notes
///
/// - The caller owns the returned `Timezone`.
/// - Borrows the input string for the call only.
/// - The immutable state can safely be shared between threads.
///
///
/// See also: [`local`], [`utc`], [`Timezone`]
pub fn timezone(name: impl AsRef<str>) -> TimeResult<Timezone> {
    verify_capability(LOOKUP_CAPABILITY)?;
    let raw = name.as_ref().trim();
    if raw.is_empty() {
        let snapshot = time_env_snapshot();
        return Err(TimeError::invalid_timezone("timezone name cannot be empty")
            .with_env_snapshot(&snapshot));
    }
    let offset_seconds = parse_timezone_offset(raw).ok_or_else(|| {
        let snapshot = time_env_snapshot();
        TimeError::invalid_timezone(format!("expected UTC or a fixed offset, got '{raw}'"))
            .with_timezone(raw)
            .with_env_snapshot(&snapshot)
    })?;
    build_timezone(offset_seconds)
}

/// Resolves the local time zone.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime::time::timezone::local;
/// let tz = local().unwrap();
/// let _ = tz;
/// ```
///
/// # Errors
///
/// - Returns `Err` if the capability is denied.
/// - Returns `Err` if the local time zone is unavailable.
///
/// # Notes
///
/// - The caller owns the returned `Timezone`.
/// - The immutable state can safely be shared between threads.
///
/// The offset depends on the system settings at the time of the call.
///
/// See also: [`timezone`], [`utc`]
pub fn local() -> TimeResult<Timezone> {
    verify_capability(LOCAL_CAPABILITY)?;
    let now = OffsetDateTime::now_local().map_err(|err| {
        let snapshot = time_env_snapshot();
        TimeError::system_clock_unavailable(format!("failed to resolve local timezone: {err}"))
            .with_env_snapshot(&snapshot)
    })?;
    let offset_seconds = now.offset().whole_seconds();
    build_timezone(i64::from(offset_seconds))
}

/// Converts a timestamp between time zones.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime::time::timezone::{convert_timezone, utc, timezone};
/// # use reml_runtime::time::Timestamp;
/// let ts = Timestamp::unix_epoch();
/// let from = utc();
/// let to = timezone("UTC+09:00").unwrap();
/// let _ = convert_timezone(ts, from, to).unwrap();
/// ```
///
/// # Errors
///
/// - Returns `Err` if the result is out of range.
///
/// # Notes
///
/// - The caller owns the returned `Timestamp`.
/// - Consumes `from` and `to`, and the result borrows neither value.
/// - The immutable `Timezone` can safely be shared between threads.
///
/// Applies only the difference between the two fixed offsets. It ignores rules such as daylight saving time.
///
/// See also: [`timezone`], [`local`], [`utc`]
pub fn convert_timezone(ts: Timestamp, from: Timezone, to: Timezone) -> TimeResult<Timestamp> {
    ts.require_wall("timezone conversion")?;
    let delta = to.offset().total_nanoseconds() - from.offset().total_nanoseconds();
    let duration = Duration::from_total_nanoseconds(delta)?;
    ts.checked_add_duration(duration)
}

/// Builds a time zone from an offset in seconds.
fn build_timezone(offset_seconds: i64) -> TimeResult<Timezone> {
    let offset = Duration::from_parts(offset_seconds, 0);
    let name = canonical_name(offset);
    build_timezone_with_label(name, offset_seconds)
}

/// Builds a time zone with the specified display name.
fn build_timezone_with_label(name: String, offset_seconds: i64) -> TimeResult<Timezone> {
    ensure_offset_range(offset_seconds)?;
    let offset = Duration::from_parts(offset_seconds, 0);
    Ok(Timezone { name, offset })
}

/// Checks whether the offset in seconds is in range.
fn ensure_offset_range(offset_seconds: i64) -> TimeResult<()> {
    if !(-MAX_OFFSET_SECONDS..=MAX_OFFSET_SECONDS).contains(&offset_seconds) {
        let snapshot = time_env_snapshot();
        return Err(TimeError::invalid_timezone(format!(
            "offset {offset_seconds} is out of range"
        ))
        .with_timezone(format!("offset:{offset_seconds}"))
        .with_env_snapshot(&snapshot));
    }
    Ok(())
}

/// Generates a normalized UTC offset name, such as `UTC+09:00` or `UTC-09:00`.
fn canonical_name(offset: Duration) -> String {
    if offset.is_zero() {
        return "UTC".into();
    }
    let mut seconds = offset.total_nanoseconds() / NANOS_PER_SECOND_I128;
    let sign = if seconds >= 0 { '+' } else { '-' };
    if seconds < 0 {
        seconds = -seconds;
    }
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    format!("UTC{sign}{hours:02}:{minutes:02}")
}

/// Parses the UTC offset from a string.
fn parse_timezone_offset(input: &str) -> Option<i64> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    let upper = trimmed.to_ascii_uppercase();
    if matches!(upper.as_str(), "UTC" | "GMT" | "Z" | "ETC/UTC") {
        return Some(0);
    }
    let spec = if let Some(rest) = upper.strip_prefix("UTC") {
        rest
    } else if let Some(rest) = upper.strip_prefix("GMT") {
        rest
    } else if trimmed.starts_with('+') || trimmed.starts_with('-') {
        trimmed
    } else {
        return None;
    };
    parse_offset_components(spec)
}

/// Computes the number of seconds from the numeric offset.
fn parse_offset_components(spec: &str) -> Option<i64> {
    let sign = match spec.as_bytes().first()? {
        b'+' => 1_i64,
        b'-' => -1_i64,
        _ => return None,
    };
    let body = &spec[1..];
    let (hours_part, minutes_part) = if let Some((hours, minutes)) = body.split_once(':') {
        if minutes.len() != 2 {
            return None;
        }
        (hours, minutes)
    } else {
        if !body.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        match body.len() {
            1 | 2 => (body, "0"),
            3 | 4 => body.split_at(body.len() - 2),
            _ => return None,
        }
    };
    if !(1..=2).contains(&hours_part.len())
        || !hours_part
            .bytes()
            .chain(minutes_part.bytes())
            .all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let hours: i64 = hours_part.parse().ok()?;
    let minutes: i64 = minutes_part.parse().ok()?;
    if minutes >= 60 {
        return None;
    }
    Some(sign * (hours * 60 + minutes) * 60)
}

/// Checks the capability and returns a `TimeError` if it is denied.
fn verify_capability(capability: &'static str) -> TimeResult<()> {
    let requirement = StageRequirement::AtLeast(StageId::Beta);
    let snapshot = time_env_snapshot();
    guard_time_capability(capability, requirement, TIME_EFFECT_SCOPE)
        .map(|_| ())
        .map_err(|err| {
            TimeError::system_clock_unavailable(err.detail().to_string())
                .with_capability_context(capability.to_string(), Some(requirement), None)
                .with_env_snapshot(&snapshot)
        })
}

#[cfg(test)]
mod snapshot_tests {
    use super::*;

    #[test]
    fn timezone_reconstruction_preserves_the_providers_canonical_name_and_offset() {
        for name in ["UTC", "UTC+09:00", "UTC-05:30"] {
            let original = timezone(name).expect("providerが対応するzone");
            let snapshot = serde_json::to_value(&original).unwrap();
            let restored: Timezone = serde_json::from_value(snapshot).unwrap();
            assert_eq!(original, restored);
        }
        let normalized: Timezone = serde_json::from_value(serde_json::json!({
            "name": " UTC ", "offset": {"seconds": 0, "nanos": 0}
        }))
        .unwrap();
        assert_eq!(normalized.name(), "UTC");
    }

    #[test]
    fn timezone_reconstruction_rejects_mismatched_names_and_offsets() {
        for (name, seconds, nanos) in [
            ("unknown-zone", 0_i64, 0_i32),
            ("UTC", 3600, 0),
            ("UTC+09:00", 0, 0),
            ("UTC", 0, 1),
            ("UTC", i64::MAX, 0),
        ] {
            let snapshot = serde_json::json!({
                "name": name, "offset": {"seconds": seconds, "nanos": nanos}
            });
            assert!(
                serde_json::from_value::<Timezone>(snapshot).is_err(),
                "{name}"
            );
        }
    }

    #[test]
    fn cloned_timezone_outlives_the_input_string_and_original_owner() {
        let input = String::from("UTC+09:00");
        let original = timezone(&input).unwrap();
        let copied = original.clone();
        drop(input);
        drop(original);
        assert_eq!(copied.name(), "UTC+09:00");
        assert_eq!(copied.offset(), Duration::from_parts(32400, 0));
    }
}
