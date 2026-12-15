//! Core Timestamp and Duration implementation for `std.time` (`libraries/std/time/reference.md`).
//!
//! The `std.time` runtime provides time values, formatting, time zone conversion,
//! and runtime clock mode switching.
//! The main entry points are [`Timestamp`](crate::time::Timestamp), [`Duration`](crate::time::Duration),
//! [`now`](crate::time::now), [`instant_now`](crate::time::instant_now),
//! [`format`](fn@crate::time::format), [`parse`](fn@crate::time::parse),
//! [`timezone`](fn@crate::time::timezone), and [`convert_timezone`](crate::time::convert_timezone).

/// Converts normalized time values to owned Reml records.
#[path = "../../../../runtime/src/stdlib/time/carrier.rs"]
pub mod carrier;
mod diagnostics;
mod effects;
/// Time error types.
pub mod error;
mod format;
/// portable `std.time` arithmetic/deadline provider.
#[path = "../../../../runtime/src/stdlib/time/portable.rs"]
pub mod portable;
mod timezone;

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::env;
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::thread;
use std::time::{Duration as StdDuration, Instant as StdInstant, SystemTime, UNIX_EPOCH};

use crate::prelude::iter::EffectLabels;
use crate::run_config::{RunConfig, RunConfigExtensionValue};

impl From<Timestamp> for crate::capability::CapabilityTimestamp {
    fn from(value: Timestamp) -> Self {
        Self::new(value.seconds(), value.nanos())
    }
}

pub use diagnostics::{
    time_error_to_diagnostic, time_error_to_parse_error, time_result_to_diagnostic,
};
pub use effects::{TimeClockMode, TimeSyscallMetrics};
pub use error::{TimeError, TimeErrorKind, TimeResult};
pub use format::{format, format_with_locale, parse, parse_with_locale};
pub use timezone::Timezone;

const NANOS_PER_SECOND_I128: i128 = 1_000_000_000;
const MAX_TOTAL_NANOS: i128 =
    (i64::MAX as i128) * NANOS_PER_SECOND_I128 + (NANOS_PER_SECOND_I128 - 1);
const MIN_TOTAL_NANOS: i128 = (i64::MIN as i128) * NANOS_PER_SECOND_I128;

static CLOCK: Lazy<RwLock<ClockState>> = Lazy::new(|| RwLock::new(ClockState::system()));
static TIME_EXTENSION_INIT: OnceLock<Result<(), TimeError>> = OnceLock::new();

const ENV_E2E_TIME_MODE: &str = "REML_E2E_TIME_MODE";
const ENV_E2E_TIME_PROFILE: &str = "REML_E2E_TIME_PROFILE";
const ENV_E2E_TIME_AUTO_ADVANCE: &str = "REML_E2E_TIME_AUTO_ADVANCE";
const ENV_E2E_TIME_TICK_MS: &str = "REML_E2E_TIME_TICK_MS";
const ENV_E2E_TIME_START_EPOCH: &str = "REML_E2E_TIME_START_EPOCH";
const ENV_E2E_TIME_MONO_EPOCH: &str = "REML_E2E_TIME_MONOTONIC_EPOCH";

/// Clock domain of a timestamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClockDomain {
    /// Wall clock relative to the Unix epoch.
    Wall,
    /// Monotonic clock relative to a provider-specific origin.
    Monotonic,
}

/// Opaque value containing a normalized time and its clock domain.
///
/// The seconds and nanoseconds are normalized to fit the `std.time` range.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::{Duration, Timestamp};
/// let ts = Timestamp::from_parts(1, 500_000_000);
/// let next = ts.add_duration(Duration::from_parts(0, 500_000_000));
/// assert_eq!(next.seconds(), 2);
/// assert_eq!(next.nanos(), 0);
/// ```
///
/// # Notes
///
/// - Passed by value.
/// - Holds no references and can safely be shared between threads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Timestamp {
    seconds: i64,
    nanos: i32,
    domain: ClockDomain,
}

/// A time point in a monotonic clock provider's domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Instant {
    seconds: i64,
    nanos: i32,
}

impl Instant {
    /// Constructs a normalized time point relative to a provider's origin.
    pub fn try_from_parts(seconds: i64, nanos: i32) -> TimeResult<Self> {
        let (seconds, nanos) = normalize_parts(seconds, nanos)?;
        Ok(Self { seconds, nanos })
    }

    pub fn seconds(&self) -> i64 {
        self.seconds
    }

    pub fn nanos(&self) -> i32 {
        self.nanos
    }

    pub fn total_nanoseconds(&self) -> i128 {
        i128::from(self.seconds) * NANOS_PER_SECOND_I128 + i128::from(self.nanos)
    }

    pub fn checked_add_duration(self, duration: Duration) -> TimeResult<Self> {
        Self::from_total_nanoseconds(self.total_nanoseconds() + duration.total_nanoseconds())
    }

    pub fn duration_since(self, earlier: Self) -> TimeResult<Duration> {
        Duration::from_total_nanoseconds(self.total_nanoseconds() - earlier.total_nanoseconds())
    }

    fn from_total_nanoseconds(total: i128) -> TimeResult<Self> {
        let (seconds, nanos) = split_total_nanos(total)?;
        Ok(Self { seconds, nanos })
    }
}

impl Timestamp {
    /// Timestamp for the Unix epoch.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::Timestamp;
    /// let epoch = Timestamp::unix_epoch();
    /// assert_eq!(epoch.seconds(), 0);
    /// assert_eq!(epoch.nanos(), 0);
    /// ```
    pub const fn unix_epoch() -> Self {
        Self {
            seconds: 0,
            nanos: 0,
            domain: ClockDomain::Wall,
        }
    }

    /// Seconds component.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::Timestamp;
    /// let ts = Timestamp::from_parts(5, 0);
    /// assert_eq!(ts.seconds(), 5);
    /// ```
    pub fn seconds(&self) -> i64 {
        self.seconds
    }

    /// Nanoseconds component.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::Timestamp;
    /// let ts = Timestamp::from_parts(5, 12);
    /// assert_eq!(ts.nanos(), 12);
    /// ```
    pub fn nanos(&self) -> i32 {
        self.nanos
    }

    /// Returns the clock domain of this value.
    pub const fn clock_domain(&self) -> ClockDomain {
        self.domain
    }

    /// Creates a timestamp from `seconds` and `nanos`, panicking on overflow.
    ///
    /// # Panics
    ///
    /// - The value exceeds the range representable by `std.time`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::Timestamp;
    /// let ts = Timestamp::from_parts(3, 0);
    /// assert_eq!(ts.seconds(), 3);
    /// ```
    pub fn from_parts(seconds: i64, nanos: i32) -> Self {
        Self::try_from_parts(seconds, nanos).expect("timestamp components exceeded supported range")
    }

    /// Creates a timestamp from `seconds` and `nanos` with range checking.
    ///
    /// # Errors
    ///
    /// - The value exceeds the range representable by `std.time`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::Timestamp;
    /// let ts = Timestamp::try_from_parts(1, 1_500_000_000).expect("normalize");
    /// assert_eq!(ts.seconds(), 2);
    /// assert_eq!(ts.nanos(), 500_000_000);
    /// ```
    pub fn try_from_parts(seconds: i64, nanos: i32) -> TimeResult<Self> {
        Self::try_from_parts_in_domain(seconds, nanos, ClockDomain::Wall)
    }

    /// Creates a normalized timestamp for a monotonic clock provider.
    #[cfg(test)]
    pub(crate) fn try_from_monotonic_parts(seconds: i64, nanos: i32) -> TimeResult<Self> {
        Self::try_from_parts_in_domain(seconds, nanos, ClockDomain::Monotonic)
    }

    fn try_from_parts_in_domain(seconds: i64, nanos: i32, domain: ClockDomain) -> TimeResult<Self> {
        let (seconds, nanos) = normalize_parts(seconds, nanos)?;
        Ok(Self {
            seconds,
            nanos,
            domain,
        })
    }

    fn with_domain(self, domain: ClockDomain) -> Self {
        Self { domain, ..self }
    }

    fn require_domain(&self, expected: ClockDomain, operation: &str) -> TimeResult<()> {
        if self.domain == expected {
            Ok(())
        } else {
            Err(TimeError::invalid_format(format!(
                "{operation} requires {expected:?} timestamp, got {:?}",
                self.domain
            )))
        }
    }

    /// Converts a `std::time::SystemTime` to a timestamp.
    ///
    /// # Errors
    ///
    /// - The value exceeds the range representable by `std.time`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::Timestamp;
    /// # use std::time::SystemTime;
    /// let ts = Timestamp::from_system_time(SystemTime::UNIX_EPOCH).expect("from system time");
    /// assert_eq!(ts.seconds(), 0);
    /// ```
    pub fn from_system_time(time: SystemTime) -> TimeResult<Self> {
        match time.duration_since(UNIX_EPOCH) {
            Ok(duration) => timestamp_from_total_nanos(total_nanos_from_std_duration(duration)?),
            Err(error) => {
                let duration = error.duration();
                let total = total_nanos_from_std_duration(duration)?;
                timestamp_from_total_nanos(-total)
            }
        }
    }

    /// Adds a `Duration` to this timestamp, panicking on overflow.
    ///
    /// # Panics
    ///
    /// - The sum exceeds the range representable by `std.time`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::{Duration, Timestamp};
    /// let ts = Timestamp::from_parts(0, 0);
    /// let next = ts.add_duration(Duration::from_parts(1, 0));
    /// assert_eq!(next.seconds(), 1);
    /// ```
    pub fn add_duration(self, delta: Duration) -> Self {
        self.checked_add_duration(delta)
            .expect("timestamp addition exceeded supported range")
    }

    /// Adds a `Duration` and returns a `TimeError` if the result is out of range.
    ///
    /// # Errors
    ///
    /// - The sum exceeds the range representable by `std.time`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::{Duration, Timestamp};
    /// let ts = Timestamp::from_parts(5, 0);
    /// let next = ts.checked_add_duration(Duration::from_parts(-1, 0)).expect("add");
    /// assert_eq!(next.seconds(), 4);
    /// ```
    pub fn checked_add_duration(self, delta: Duration) -> TimeResult<Self> {
        let total = self
            .total_nanoseconds()
            .checked_add(delta.total_nanoseconds())
            .ok_or_else(|| {
                TimeError::time_overflow("timestamp addition overflowed supported range")
            })?;
        timestamp_from_total_nanos_in_domain(total, self.domain)
    }

    pub(crate) fn total_nanoseconds(&self) -> i128 {
        (self.seconds as i128) * NANOS_PER_SECOND_I128 + self.nanos as i128
    }

    pub(crate) fn require_wall(&self, operation: &str) -> TimeResult<()> {
        self.require_domain(ClockDomain::Wall, operation)
    }
}

/// Value type for a `std.time` duration.
///
/// The seconds and nanoseconds are normalized to fit the `std.time` range.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::Duration;
/// let duration = Duration::from_parts(1, 500_000_000);
/// assert_eq!(duration.seconds(), 1);
/// assert_eq!(duration.nanos(), 500_000_000);
/// ```
///
/// # Notes
///
/// - Passed by value.
/// - Holds no references and can safely be shared between threads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Duration {
    seconds: i64,
    nanos: i32,
}

impl<'de> Deserialize<'de> for Duration {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Parts {
            seconds: i64,
            nanos: i32,
        }
        let parts = Parts::deserialize(deserializer)?;
        Self::try_from_parts(parts.seconds, parts.nanos).map_err(serde::de::Error::custom)
    }
}

/// Runtime clock mode for `std.time`.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::ClockMode;
/// let mode = ClockMode::System;
/// assert!(matches!(mode, ClockMode::System));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClockMode {
    /// System mode returns the current system time.
    System,
    /// Virtual mode uses a virtual clock.
    Virtual,
    /// Manual mode advances in manual ticks.
    Manual,
}

/// Configuration for `RunConfig.extensions["time"]`.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::TimeExtensionConfig;
/// let config = TimeExtensionConfig::default();
/// assert!(config.mode.is_none());
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub struct TimeExtensionConfig {
    /// Clock mode.
    pub mode: Option<ClockMode>,
    /// Profile name for logging and metrics.
    pub profile: Option<String>,
    /// Initial time for the virtual or manual clock.
    pub start_timestamp: Option<Timestamp>,
    /// Origin of the monotonic clock.
    pub monotonic_origin: Option<Timestamp>,
    /// Whether the manual clock advances automatically.
    pub auto_advance: Option<bool>,
    /// Duration of one manual clock tick.
    pub tick_quantum: Option<Duration>,
}

/// Format selection for `std.time`.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::TimeFormat;
/// let fmt = TimeFormat::Rfc3339;
/// assert!(!fmt.is_custom());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "pattern", rename_all = "snake_case")]
pub enum TimeFormat {
    /// RFC 3339 format.
    Rfc3339,
    /// Unix epoch seconds.
    Unix,
    /// Custom pattern.
    Custom(String),
}

impl TimeFormat {
    /// Builds a custom time format.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::TimeFormat;
    /// let fmt = TimeFormat::custom("yyyy-MM");
    /// assert!(fmt.is_custom());
    /// ```
    pub fn custom(pattern: impl Into<String>) -> Self {
        TimeFormat::Custom(pattern.into())
    }

    /// Returns whether the format uses a custom pattern.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::TimeFormat;
    /// assert!(TimeFormat::custom("dd").is_custom());
    /// assert!(!TimeFormat::Rfc3339.is_custom());
    /// ```
    pub fn is_custom(&self) -> bool {
        matches!(self, TimeFormat::Custom(_))
    }
}

impl Duration {
    /// Returns a zero duration.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::Duration;
    /// let zero = Duration::zero();
    /// assert!(zero.is_zero());
    /// ```
    pub const fn zero() -> Self {
        Self {
            seconds: 0,
            nanos: 0,
        }
    }

    /// Returns the seconds component.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::Duration;
    /// let duration = Duration::from_parts(3, 0);
    /// assert_eq!(duration.seconds(), 3);
    /// ```
    pub fn seconds(&self) -> i64 {
        self.seconds
    }

    /// Returns the nanoseconds component.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::Duration;
    /// let duration = Duration::from_parts(0, 12);
    /// assert_eq!(duration.nanos(), 12);
    /// ```
    pub fn nanos(&self) -> i32 {
        self.nanos
    }

    /// Returns whether this duration is negative.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::Duration;
    /// let duration = Duration::from_parts(-1, 0);
    /// assert!(duration.is_negative());
    /// ```
    pub fn is_negative(&self) -> bool {
        self.seconds < 0
    }

    /// Returns whether this duration is zero.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::Duration;
    /// let duration = Duration::zero();
    /// assert!(duration.is_zero());
    /// ```
    pub fn is_zero(&self) -> bool {
        self.seconds == 0 && self.nanos == 0
    }

    /// Builds a duration from seconds and nanoseconds, panicking on overflow.
    ///
    /// # Panics
    ///
    /// - The value exceeds the range representable by `std.time`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::Duration;
    /// let duration = Duration::from_parts(2, 0);
    /// assert_eq!(duration.seconds(), 2);
    /// ```
    pub fn from_parts(seconds: i64, nanos: i32) -> Self {
        Self::try_from_parts(seconds, nanos).expect("duration components exceeded supported range")
    }

    /// Builds a duration from seconds and nanoseconds.
    ///
    /// # Errors
    ///
    /// - The value exceeds the range representable by `std.time`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::Duration;
    /// let duration = Duration::try_from_parts(1, 1_500_000_000).expect("normalize");
    /// assert_eq!(duration.seconds(), 2);
    /// assert_eq!(duration.nanos(), 500_000_000);
    /// ```
    pub fn try_from_parts(seconds: i64, nanos: i32) -> TimeResult<Self> {
        let (seconds, nanos) = normalize_parts(seconds, nanos)?;
        Ok(Self { seconds, nanos })
    }

    /// Builds a duration from whole seconds.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::Duration;
    /// let duration = Duration::from_seconds(3);
    /// assert_eq!(duration.seconds(), 3);
    /// ```
    pub fn from_seconds(seconds: i64) -> Self {
        Self { seconds, nanos: 0 }
    }

    /// Builds a duration from milliseconds.
    ///
    /// # Panics
    ///
    /// - The value exceeds the range representable by `std.time`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::Duration;
    /// let duration = Duration::from_millis(25);
    /// assert_eq!(duration.nanos(), 25_000_000);
    /// ```
    pub fn from_millis(milliseconds: i64) -> Self {
        duration_from_total_nanos((milliseconds as i128) * 1_000_000)
            .expect("duration milliseconds exceeded supported range")
    }

    /// Converts from a standard library duration.
    ///
    /// # Errors
    ///
    /// - The value exceeds the range representable by `std.time`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::Duration;
    /// # use std::time::Duration as StdDuration;
    /// let duration = Duration::from_std(StdDuration::from_secs(1)).expect("from std");
    /// assert_eq!(duration.seconds(), 1);
    /// ```
    pub fn from_std(duration: StdDuration) -> TimeResult<Self> {
        duration_from_total_nanos(total_nanos_from_std_duration(duration)?)
    }

    /// Converts to a standard library duration.
    ///
    /// # Errors
    ///
    /// - The duration is negative.
    /// - The value exceeds the range representable by `std.time`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::Duration;
    /// let duration = Duration::from_parts(1, 0);
    /// let std_duration = duration.to_std().expect("to std");
    /// assert_eq!(std_duration.as_secs(), 1);
    /// ```
    pub fn to_std(&self) -> TimeResult<StdDuration> {
        if self.is_negative() {
            return Err(TimeError::time_overflow(
                "negative Duration cannot be converted into std::time::Duration",
            ));
        }
        Ok(StdDuration::new(self.seconds as u64, self.nanos as u32))
    }

    /// Returns the total number of nanoseconds.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::Duration;
    /// let duration = Duration::from_parts(1, 10);
    /// assert_eq!(duration.total_nanoseconds(), 1_000_000_010);
    /// ```
    pub fn total_nanoseconds(&self) -> i128 {
        (self.seconds as i128) * NANOS_PER_SECOND_I128 + self.nanos as i128
    }

    pub(crate) fn from_total_nanoseconds(total: i128) -> TimeResult<Self> {
        duration_from_total_nanos(total)
    }
}

/// Final outcome of a cancellable clock wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitOutcome {
    Completed,
    Cancelled,
}

/// Abstraction over clock providers for `std.time`.
///
/// The interface covers system time, virtual time, and manual ticks.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::{ClockProvider, Timestamp, VirtualClock};
/// let clock = VirtualClock::with_start(Timestamp::unix_epoch());
/// let _ = ClockProvider::now(&clock).expect("now");
/// ```
pub trait ClockProvider: Send + Sync {
    /// Returns the current wall-clock time.
    ///
    /// # Errors
    ///
    /// - The clock is unavailable.
    fn now(&self) -> TimeResult<Timestamp>;
    /// Returns a time point from the monotonic clock.
    ///
    /// # Errors
    ///
    /// - The clock is unavailable.
    fn instant_now(&self) -> TimeResult<Instant>;
    /// Advances or sleeps until the given monotonic time point.
    ///
    /// # Errors
    ///
    /// - The clock is unavailable.
    fn sleep_until(&self, deadline: Instant) -> TimeResult<()>;

    /// Waits until the monotonic deadline or until cancellation is observed.
    ///
    /// Once the deadline has been reached, a later cancellation cannot change
    /// the result. Providers that advance time synchronously can commit the
    /// whole wait in one step instead of using the default bounded waits.
    fn wait_until(
        &self,
        deadline: Instant,
        is_cancelled: &dyn Fn() -> bool,
    ) -> TimeResult<WaitOutcome> {
        let interval = Duration::from_millis(2);
        loop {
            let now = self.instant_now()?;
            if now >= deadline {
                return Ok(WaitOutcome::Completed);
            }
            if is_cancelled() {
                return Ok(WaitOutcome::Cancelled);
            }
            let wake = now
                .checked_add_duration(interval)
                .unwrap_or(deadline)
                .min(deadline);
            self.sleep_until(wake)?;
        }
    }
}

#[derive(Debug, Clone, Copy)]
/// Internal state holding the current virtual time.
struct VirtualClockState {
    wall_now: Timestamp,
    monotonic_now: Instant,
}

/// Clock provider for virtual time.
///
/// Tests and simulations can advance the clock explicitly.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::{Timestamp, VirtualClock};
/// let clock = VirtualClock::with_start(Timestamp::unix_epoch());
/// let _ = clock;
/// ```
#[derive(Debug)]
pub struct VirtualClock {
    state: Mutex<VirtualClockState>,
}

impl VirtualClock {
    /// Creates a virtual clock with the specified wall-clock and monotonic origins.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::{Instant, Timestamp, VirtualClock};
    /// let start = Timestamp::from_parts(0, 0);
    /// let clock = VirtualClock::new(start, Instant::try_from_parts(0, 0).unwrap());
    /// let _ = clock;
    /// ```
    pub fn new(start_timestamp: Timestamp, monotonic_origin: Instant) -> Self {
        Self {
            state: Mutex::new(VirtualClockState {
                wall_now: start_timestamp.with_domain(ClockDomain::Wall),
                monotonic_now: monotonic_origin,
            }),
        }
    }

    /// Creates a virtual clock with the same initial time for both domains.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::{Timestamp, VirtualClock};
    /// let clock = VirtualClock::with_start(Timestamp::unix_epoch());
    /// let _ = clock;
    /// ```
    pub fn with_start(start_timestamp: Timestamp) -> Self {
        let origin = Instant {
            seconds: start_timestamp.seconds(),
            nanos: start_timestamp.nanos(),
        };
        Self::new(start_timestamp, origin)
    }

    /// Advances virtual time.
    ///
    /// # Errors
    ///
    /// - `delta` is negative.
    /// - The state lock is poisoned.
    /// - The sum exceeds the range representable by `std.time`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::{Duration, Timestamp, VirtualClock, ClockProvider};
    /// let clock = VirtualClock::with_start(Timestamp::unix_epoch());
    /// clock.advance(Duration::from_seconds(1)).expect("advance");
    /// let now = clock.now().expect("now");
    /// assert_eq!(now.seconds(), 1);
    /// ```
    pub fn advance(&self, delta: Duration) -> TimeResult<()> {
        if delta.is_negative() {
            return Err(TimeError::time_overflow(
                "virtual clock cannot advance by a negative duration",
            ));
        }
        let mut state = self.state.lock().map_err(|_| {
            TimeError::system_clock_unavailable("virtual clock state lock is poisoned")
        })?;
        let wall = state.wall_now.checked_add_duration(delta)?;
        let monotonic = state.monotonic_now.checked_add_duration(delta)?;
        *state = VirtualClockState {
            wall_now: wall,
            monotonic_now: monotonic,
        };
        Ok(())
    }

    /// Alias for `advance` for compatibility with manual ticks.
    ///
    /// # Errors
    ///
    /// - Any condition that causes `advance` to fail.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::{Duration, Timestamp, VirtualClock};
    /// let clock = VirtualClock::with_start(Timestamp::unix_epoch());
    /// clock.tick(Duration::from_millis(10)).expect("tick");
    /// ```
    pub fn tick(&self, delta: Duration) -> TimeResult<()> {
        self.advance(delta)
    }
}

impl ClockProvider for VirtualClock {
    fn now(&self) -> TimeResult<Timestamp> {
        let state = self.state.lock().map_err(|_| {
            TimeError::system_clock_unavailable("virtual clock state lock is poisoned")
        })?;
        effects::record_time_call(StdDuration::ZERO);
        Ok(state.wall_now)
    }

    fn instant_now(&self) -> TimeResult<Instant> {
        let state = self.state.lock().map_err(|_| {
            TimeError::system_clock_unavailable("virtual clock state lock is poisoned")
        })?;
        effects::record_time_call(StdDuration::ZERO);
        Ok(state.monotonic_now)
    }

    fn sleep_until(&self, deadline: Instant) -> TimeResult<()> {
        self.wait_until(deadline, &|| false).map(|_| ())
    }

    fn wait_until(
        &self,
        deadline: Instant,
        is_cancelled: &dyn Fn() -> bool,
    ) -> TimeResult<WaitOutcome> {
        let mut state = self.state.lock().map_err(|_| {
            TimeError::system_clock_unavailable("virtual clock state lock is poisoned")
        })?;
        if deadline <= state.monotonic_now {
            effects::record_time_call(StdDuration::ZERO);
            return Ok(WaitOutcome::Completed);
        }

        let delta = deadline.duration_since(state.monotonic_now)?;
        let wall_now = state.wall_now.checked_add_duration(delta)?;
        if is_cancelled() {
            return Ok(WaitOutcome::Cancelled);
        }
        state.wall_now = wall_now;
        state.monotonic_now = deadline;
        effects::record_time_call(StdDuration::ZERO);
        Ok(WaitOutcome::Completed)
    }
}

/// Clock provider driven by manual ticks.
///
/// `sleep_until` advances the clock only when automatic advancement is enabled.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::{Duration, Instant, ManualClock, Timestamp};
/// let clock = ManualClock::new(
///     Timestamp::unix_epoch(),
///     Instant::try_from_parts(0, 0).unwrap(),
///     Duration::from_millis(1),
///     true,
/// )
/// .expect("manual clock");
/// let _ = clock;
/// ```
#[derive(Debug)]
pub struct ManualClock {
    state: Mutex<VirtualClockState>,
    tick_quantum: Duration,
    auto_advance: bool,
}

impl ManualClock {
    /// Creates a manual clock.
    ///
    /// # Errors
    ///
    /// - `tick_quantum` is zero or negative.
    /// - The internal state could not be initialized.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::{Duration, Instant, ManualClock, Timestamp};
    /// let clock = ManualClock::new(
    ///     Timestamp::unix_epoch(),
    ///     Instant::try_from_parts(0, 0).unwrap(),
    ///     Duration::from_millis(1),
    ///     true,
    /// )
    /// .expect("manual clock");
    /// let _ = clock;
    /// ```
    pub fn new(
        start_timestamp: Timestamp,
        monotonic_origin: Instant,
        tick_quantum: Duration,
        auto_advance: bool,
    ) -> TimeResult<Self> {
        if tick_quantum.is_negative() || tick_quantum.is_zero() {
            return Err(TimeError::invalid_format(
                "manual clock tick_quantum must be a positive duration",
            ));
        }
        Ok(Self {
            state: Mutex::new(VirtualClockState {
                wall_now: start_timestamp.with_domain(ClockDomain::Wall),
                monotonic_now: monotonic_origin,
            }),
            tick_quantum,
            auto_advance,
        })
    }
}

impl ClockProvider for ManualClock {
    fn now(&self) -> TimeResult<Timestamp> {
        let state = self.state.lock().map_err(|_| {
            TimeError::system_clock_unavailable("manual clock state lock is poisoned")
        })?;
        effects::record_time_call(StdDuration::ZERO);
        Ok(state.wall_now)
    }

    fn instant_now(&self) -> TimeResult<Instant> {
        let state = self.state.lock().map_err(|_| {
            TimeError::system_clock_unavailable("manual clock state lock is poisoned")
        })?;
        effects::record_time_call(StdDuration::ZERO);
        Ok(state.monotonic_now)
    }

    fn sleep_until(&self, deadline: Instant) -> TimeResult<()> {
        self.wait_until(deadline, &|| false).map(|_| ())
    }

    fn wait_until(
        &self,
        deadline: Instant,
        is_cancelled: &dyn Fn() -> bool,
    ) -> TimeResult<WaitOutcome> {
        let mut state = self.state.lock().map_err(|_| {
            TimeError::system_clock_unavailable("manual clock state lock is poisoned")
        })?;
        if deadline <= state.monotonic_now {
            effects::record_time_call(StdDuration::ZERO);
            return Ok(WaitOutcome::Completed);
        }
        if !self.auto_advance {
            return Err(TimeError::system_clock_unavailable(
                "manual clock sleep requires auto_advance or external tick",
            ));
        }
        let delta = deadline.duration_since(state.monotonic_now)?;
        let tick_ns = self.tick_quantum.total_nanoseconds();
        if tick_ns <= 0 {
            return Err(TimeError::invalid_format(
                "manual clock tick_quantum must be a positive duration",
            ));
        }
        let delta_ns = delta.total_nanoseconds().max(0);
        let steps = (delta_ns + tick_ns - 1) / tick_ns;
        let advance_ns = steps.saturating_mul(tick_ns);
        let advance = Duration::from_total_nanoseconds(advance_ns)?;
        let monotonic = state.monotonic_now.checked_add_duration(advance)?;
        let wall = state.wall_now.checked_add_duration(advance)?;
        if is_cancelled() {
            return Ok(WaitOutcome::Cancelled);
        }
        *state = VirtualClockState {
            wall_now: wall,
            monotonic_now: monotonic,
        };
        effects::record_time_call(StdDuration::ZERO);
        Ok(WaitOutcome::Completed)
    }
}

struct ClockState {
    provider: Arc<dyn ClockProvider>,
    mode: ClockMode,
    profile: Option<String>,
}

impl ClockState {
    /// Creates clock state initialized in system mode.
    fn system() -> Self {
        Self {
            provider: Arc::new(SystemClockAdapter::new()),
            mode: ClockMode::System,
            profile: None,
        }
    }
}

/// Returns the current system time.
///
/// # Errors
///
/// - The clock provider could not be acquired.
/// - System time is unavailable in the execution environment.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::now;
/// let _ = now().expect("now");
/// ```
pub fn now() -> TimeResult<Timestamp> {
    ensure_time_extension_initialized()?;
    record_current_clock_mode();
    with_clock_provider(|provider| {
        let timestamp = provider.now()?;
        timestamp.require_wall("now provider")?;
        Ok(timestamp)
    })
}

/// Returns a time point from the monotonic clock.
///
/// # Errors
///
/// - The clock provider could not be acquired.
/// - The monotonic clock is unavailable in the execution environment.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::instant_now;
/// let _ = instant_now().expect("monotonic now");
/// ```
pub fn instant_now() -> TimeResult<Instant> {
    monotonic_clock_snapshot().map(|(_, instant)| instant)
}

/// Reads the monotonic timestamp and the exact provider that produced it.
pub(crate) fn monotonic_clock_snapshot() -> TimeResult<(Arc<dyn ClockProvider>, Instant)> {
    ensure_time_extension_initialized()?;
    record_current_clock_mode();
    with_clock_provider(|provider| {
        let instant = provider.instant_now()?;
        Ok((provider, instant))
    })
}

/// Returns the duration between two timestamps in the same clock domain.
///
/// # Errors
///
/// - The timestamps use different clock domains, or the difference is out of range.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::{duration_between, Timestamp};
/// let start = Timestamp::from_parts(1, 0);
/// let end = Timestamp::from_parts(2, 0);
/// let diff = duration_between(start, end).expect("same clock domain");
/// assert_eq!(diff.seconds(), 1);
/// ```
pub fn duration_between(start: Timestamp, end: Timestamp) -> TimeResult<Duration> {
    if start.clock_domain() != end.clock_domain() {
        return Err(TimeError::invalid_format(
            "duration_between requires timestamps from the same clock domain",
        ));
    }
    duration_from_total_nanos(end.total_nanoseconds() - start.total_nanoseconds())
}

/// Adds a duration to a timestamp.
///
/// # Panics
///
/// - The sum exceeds the range representable by `std.time`.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::{add_duration, Duration, Timestamp};
/// let ts = Timestamp::from_parts(1, 0);
/// let next = add_duration(ts, Duration::from_seconds(1));
/// assert_eq!(next.seconds(), 2);
/// ```
pub fn add_duration(ts: Timestamp, delta: Duration) -> Timestamp {
    ts.add_duration(delta)
}

/// Sleeps for the given duration.
///
/// # Errors
///
/// - `duration` is negative.
/// - The clock provider could not be acquired.
/// - The sleep operation failed.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::{sleep, Duration};
/// sleep(Duration::from_millis(0)).expect("sleep");
/// ```
pub fn sleep(duration: Duration) -> TimeResult<()> {
    let (provider, deadline) = sleep_deadline(duration)?;
    provider.sleep_until(deadline)
}

fn sleep_deadline(duration: Duration) -> TimeResult<(Arc<dyn ClockProvider>, Instant)> {
    if duration.is_negative() {
        return Err(TimeError::time_overflow(
            "negative Duration cannot be used for sleep",
        ));
    }
    let (provider, now) = monotonic_clock_snapshot()?;
    Ok((provider, now.checked_add_duration(duration)?))
}

/// Returns the current clock mode.
///
/// # Errors
///
/// - Initialization failed.
/// - The clock state lock could not be acquired.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::clock_mode;
/// let _ = clock_mode().expect("clock mode");
/// ```
pub fn clock_mode() -> TimeResult<ClockMode> {
    ensure_time_extension_initialized()?;
    CLOCK
        .read()
        .map(|state| state.mode)
        .map_err(|_| TimeError::system_clock_unavailable("clock state lock is poisoned"))
}

/// Returns the current clock profile.
///
/// # Errors
///
/// - Initialization failed.
/// - The clock state lock could not be acquired.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::clock_profile;
/// let _ = clock_profile().expect("clock profile");
/// ```
pub fn clock_profile() -> TimeResult<Option<String>> {
    ensure_time_extension_initialized()?;
    CLOCK
        .read()
        .map(|state| state.profile.clone())
        .map_err(|_| TimeError::system_clock_unavailable("clock state lock is poisoned"))
}

/// Replaces the clock provider and mode.
///
/// # Errors
///
/// - The clock state lock could not be acquired.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::{install_clock_provider, ClockMode, Timestamp, VirtualClock};
/// # use std::sync::Arc;
/// let clock = Arc::new(VirtualClock::with_start(Timestamp::unix_epoch()));
/// install_clock_provider(clock, ClockMode::Virtual).expect("install");
/// ```
pub fn install_clock_provider(provider: Arc<dyn ClockProvider>, mode: ClockMode) -> TimeResult<()> {
    install_clock_provider_with_profile(provider, mode, None)
}

/// Replaces the clock provider, mode, and profile.
///
/// # Errors
///
/// - The clock state lock could not be acquired.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::{install_clock_provider_with_profile, ClockMode, Timestamp, VirtualClock};
/// # use std::sync::Arc;
/// let clock = Arc::new(VirtualClock::with_start(Timestamp::unix_epoch()));
/// install_clock_provider_with_profile(clock, ClockMode::Virtual, Some("e2e".into()))
///     .expect("install");
/// ```
pub fn install_clock_provider_with_profile(
    provider: Arc<dyn ClockProvider>,
    mode: ClockMode,
    profile: Option<String>,
) -> TimeResult<()> {
    let mut state = CLOCK
        .write()
        .map_err(|_| TimeError::system_clock_unavailable("clock state lock is poisoned"))?;
    state.provider = provider;
    state.mode = mode;
    state.profile = profile;
    Ok(())
}

/// Restores the default system clock provider.
///
/// # Errors
///
/// - The clock state lock could not be acquired.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::install_system_clock;
/// install_system_clock().expect("install system clock");
/// ```
pub fn install_system_clock() -> TimeResult<()> {
    install_clock_provider_with_profile(
        Arc::new(SystemClockAdapter::new()),
        ClockMode::System,
        None,
    )
}

/// Snapshot of effect and KPI metrics.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::take_time_effects_snapshot;
/// let _ = take_time_effects_snapshot();
/// ```
pub fn take_time_effects_snapshot() -> EffectLabels {
    effects::take_recorded_effects().to_labels()
}

/// Snapshot of system call latency metrics.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::take_time_syscall_metrics;
/// let _ = take_time_syscall_metrics();
/// ```
pub fn take_time_syscall_metrics() -> TimeSyscallMetrics {
    let _ = ensure_time_extension_initialized();
    record_current_clock_mode();
    effects::take_syscall_metrics()
}

/// Returns the UTC time zone.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::utc;
/// let tz = utc();
/// assert_eq!(tz.offset().seconds(), 0);
/// ```
pub fn utc() -> Timezone {
    timezone::utc()
}

/// Resolves a time zone by name.
///
/// # Errors
///
/// - The `time.timezone.lookup` capability is denied.
/// - The name cannot be resolved.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::timezone;
/// let tz = timezone("UTC").expect("timezone");
/// assert_eq!(tz.offset().seconds(), 0);
/// ```
pub fn timezone(name: impl AsRef<str>) -> TimeResult<Timezone> {
    timezone::timezone(name)
}

/// Returns the local time zone.
///
/// # Errors
///
/// - The `time.timezone.local` capability is denied.
/// - The local time zone cannot be determined.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::local;
/// let _ = local();
/// ```
pub fn local() -> TimeResult<Timezone> {
    timezone::local()
}

/// Converts a timestamp between time zones.
///
/// # Errors
///
/// - The conversion failed.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::{convert_timezone, timezone, Timestamp};
/// let ts = Timestamp::from_parts(0, 0);
/// let utc = timezone("UTC").expect("utc");
/// let converted = convert_timezone(ts, utc.clone(), utc).expect("convert");
/// assert_eq!(converted, ts);
/// ```
pub fn convert_timezone(ts: Timestamp, from: Timezone, to: Timezone) -> TimeResult<Timestamp> {
    timezone::convert_timezone(ts, from, to)
}

/// Adapts the system clock to the `std.time` provider interface.
pub(super) struct SystemClockAdapter {
    base_instant: StdInstant,
}

impl SystemClockAdapter {
    /// Initializes the adapter using the current time as its origin.
    pub(super) fn new() -> Self {
        Self {
            base_instant: StdInstant::now(),
        }
    }
}

impl ClockProvider for SystemClockAdapter {
    fn now(&self) -> TimeResult<Timestamp> {
        let call_started = StdInstant::now();
        let result = Timestamp::from_system_time(SystemTime::now());
        effects::record_time_call(call_started.elapsed());
        result
    }

    fn instant_now(&self) -> TimeResult<Instant> {
        let call_started = StdInstant::now();
        let elapsed = call_started.duration_since(self.base_instant);
        let result =
            total_nanos_from_std_duration(elapsed).and_then(Instant::from_total_nanoseconds);
        effects::record_time_call(call_started.elapsed());
        result
    }

    fn sleep_until(&self, deadline: Instant) -> TimeResult<()> {
        let current = self.instant_now()?;
        if deadline <= current {
            return Ok(());
        }
        let wait = deadline.duration_since(current)?;
        let std_duration = wait.to_std()?;
        let call_started = StdInstant::now();
        thread::sleep(std_duration);
        effects::record_time_call(call_started.elapsed());
        Ok(())
    }
}

fn with_clock_provider<T>(
    f: impl FnOnce(Arc<dyn ClockProvider>) -> TimeResult<T>,
) -> TimeResult<T> {
    let provider = CLOCK
        .read()
        .map(|state| Arc::clone(&state.provider))
        .map_err(|_| TimeError::system_clock_unavailable("clock state lock is poisoned"))?;
    f(provider)
}

/// Records the current clock mode in the effect metrics.
fn record_current_clock_mode() {
    let mode = CLOCK
        .read()
        .map(|state| state.mode)
        .unwrap_or(ClockMode::System);
    let metric_mode = match mode {
        ClockMode::System => TimeClockMode::System,
        ClockMode::Virtual => TimeClockMode::Virtual,
        ClockMode::Manual => TimeClockMode::Manual,
    };
    effects::record_clock_mode(metric_mode);
}

/// Initializes the time extension from environment variables once.
fn ensure_time_extension_initialized() -> TimeResult<()> {
    let result = TIME_EXTENSION_INIT.get_or_init(init_time_extension_from_env);
    result.clone()
}

/// Reads and applies the time extension from environment variables.
fn init_time_extension_from_env() -> Result<(), TimeError> {
    let Some(config) = time_extension_from_env()? else {
        return Ok(());
    };
    apply_time_extension_config(&config)?;
    Ok(())
}

/// Builds time extension settings from environment variables.
fn time_extension_from_env() -> Result<Option<TimeExtensionConfig>, TimeError> {
    let mode = match env::var(ENV_E2E_TIME_MODE) {
        Ok(value) => Some(parse_clock_mode(&value).ok_or_else(|| {
            TimeError::invalid_format(format!("invalid {} value: {}", ENV_E2E_TIME_MODE, value))
        })?),
        Err(env::VarError::NotPresent) => None,
        Err(_) => {
            return Err(TimeError::invalid_format(format!(
                "{} is not valid UTF-8",
                ENV_E2E_TIME_MODE
            )))
        }
    };
    if mode.is_none() {
        return Ok(None);
    }
    let profile = env::var(ENV_E2E_TIME_PROFILE).ok().and_then(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    });
    let auto_advance = env::var(ENV_E2E_TIME_AUTO_ADVANCE)
        .ok()
        .and_then(parse_env_bool);
    let tick_quantum = env::var(ENV_E2E_TIME_TICK_MS)
        .ok()
        .and_then(|value| value.trim().parse::<i64>().ok())
        .map(Duration::from_millis);
    let start_timestamp = env::var(ENV_E2E_TIME_START_EPOCH)
        .ok()
        .and_then(|value| value.trim().parse::<i64>().ok())
        .map(|secs| Timestamp::from_parts(secs, 0));
    let monotonic_origin = env::var(ENV_E2E_TIME_MONO_EPOCH)
        .ok()
        .and_then(|value| value.trim().parse::<i64>().ok())
        .map(|secs| Timestamp::from_parts(secs, 0));

    Ok(Some(TimeExtensionConfig {
        mode,
        profile,
        start_timestamp,
        monotonic_origin,
        auto_advance,
        tick_quantum,
    }))
}

/// Parses a string equivalent to `true` or `false` as a boolean.
fn parse_env_bool(value: String) -> Option<bool> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else if trimmed == "1" || trimmed.eq_ignore_ascii_case("true") {
        Some(true)
    } else if trimmed == "0" || trimmed.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

/// Parses a clock mode string.
fn parse_clock_mode(value: &str) -> Option<ClockMode> {
    match value.trim().to_ascii_lowercase().as_str() {
        "system" => Some(ClockMode::System),
        "virtual" => Some(ClockMode::Virtual),
        "manual" => Some(ClockMode::Manual),
        _ => None,
    }
}

/// Applies the time extension from the run configuration.
///
/// # Errors
///
/// - The run configuration could not be parsed.
/// - The clock provider could not be replaced.
///
/// # Examples
///
/// ```
/// # use reml_runtime::run_config::RunConfig;
/// # use reml_runtime::time::apply_time_extension_from_run_config;
/// let config = RunConfig::default();
/// let _ = apply_time_extension_from_run_config(&config).expect("apply");
/// ```
pub fn apply_time_extension_from_run_config(run_config: &RunConfig) -> TimeResult<ClockMode> {
    let extension = run_config.extension("time");
    let mode = apply_time_extension_from_extension(extension)?;
    mark_time_extension_initialized();
    Ok(mode)
}

/// Replaces the clock provider using `RunConfig.extensions["time"]`.
///
/// # Errors
///
/// - The extension settings could not be decoded.
/// - The clock provider could not be replaced.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::apply_time_extension_from_extension;
/// let _ = apply_time_extension_from_extension(None).expect("apply");
/// ```
pub fn apply_time_extension_from_extension(
    extension: Option<&RunConfigExtensionValue>,
) -> TimeResult<ClockMode> {
    if let Some(extension) = extension {
        let config = decode_time_extension(extension)?;
        apply_time_extension_config(&config)
    } else {
        install_system_clock()?;
        Ok(ClockMode::System)
    }
}

/// Decodes a run configuration extension value as a `TimeExtensionConfig`.
fn decode_time_extension(extension: &RunConfigExtensionValue) -> TimeResult<TimeExtensionConfig> {
    let value = Value::Object(extension.clone());
    serde_json::from_value(value)
        .map_err(|err| TimeError::invalid_format(format!("time extension decode failed: {err}")))
}

/// Replaces the clock provider according to the `TimeExtensionConfig`.
fn apply_time_extension_config(config: &TimeExtensionConfig) -> TimeResult<ClockMode> {
    let mode = config.mode.unwrap_or(ClockMode::System);
    let profile = config.profile.clone();
    match mode {
        ClockMode::System => {
            install_clock_provider_with_profile(
                Arc::new(SystemClockAdapter::new()),
                mode,
                profile,
            )?;
            Ok(ClockMode::System)
        }
        ClockMode::Virtual => {
            let start =
                normalize_timestamp(config.start_timestamp.unwrap_or_else(Timestamp::unix_epoch))?;
            let origin = config.monotonic_origin.unwrap_or(start);
            let monotonic = Instant::try_from_parts(origin.seconds(), origin.nanos())?;
            let clock = Arc::new(VirtualClock::new(start, monotonic));
            install_clock_provider_with_profile(clock, mode, profile)?;
            Ok(ClockMode::Virtual)
        }
        ClockMode::Manual => {
            let start =
                normalize_timestamp(config.start_timestamp.unwrap_or_else(Timestamp::unix_epoch))?;
            let origin = config.monotonic_origin.unwrap_or(start);
            let monotonic = Instant::try_from_parts(origin.seconds(), origin.nanos())?;
            let tick_quantum = normalize_duration(
                config
                    .tick_quantum
                    .unwrap_or_else(|| Duration::from_millis(1)),
            )?;
            let auto_advance = config.auto_advance.unwrap_or(false);
            let clock = Arc::new(ManualClock::new(
                start,
                monotonic,
                tick_quantum,
                auto_advance,
            )?);
            install_clock_provider_with_profile(clock, mode, profile)?;
            Ok(ClockMode::Manual)
        }
    }
}

/// Marks time extension initialization as complete.
fn mark_time_extension_initialized() {
    let _ = TIME_EXTENSION_INIT.set(Ok(()));
}

/// Normalizes a timestamp.
fn normalize_timestamp(ts: Timestamp) -> TimeResult<Timestamp> {
    Timestamp::try_from_parts_in_domain(ts.seconds(), ts.nanos(), ts.clock_domain())
}

/// Normalizes a duration.
fn normalize_duration(duration: Duration) -> TimeResult<Duration> {
    Duration::try_from_parts(duration.seconds(), duration.nanos())
}

/// Normalizes and splits the sum of the seconds and nanoseconds.
fn normalize_parts(seconds: i64, nanos: i32) -> TimeResult<(i64, i32)> {
    let total = (seconds as i128) * NANOS_PER_SECOND_I128 + nanos as i128;
    split_total_nanos(total)
}

/// Builds a timestamp from the total number of nanoseconds.
fn timestamp_from_total_nanos(total: i128) -> TimeResult<Timestamp> {
    timestamp_from_total_nanos_in_domain(total, ClockDomain::Wall)
}

fn timestamp_from_total_nanos_in_domain(total: i128, domain: ClockDomain) -> TimeResult<Timestamp> {
    let (seconds, nanos) = split_total_nanos(total)?;
    Ok(Timestamp {
        seconds,
        nanos,
        domain,
    })
}

/// Builds a duration from the total number of nanoseconds.
fn duration_from_total_nanos(total: i128) -> TimeResult<Duration> {
    let (seconds, nanos) = split_total_nanos(total)?;
    Ok(Duration { seconds, nanos })
}

/// Splits the total number of nanoseconds into seconds and nanoseconds.
fn split_total_nanos(total: i128) -> TimeResult<(i64, i32)> {
    if !(MIN_TOTAL_NANOS..=MAX_TOTAL_NANOS).contains(&total) {
        return Err(TimeError::time_overflow(
            "value exceeded std.time representable range",
        ));
    }
    let seconds = total.div_euclid(NANOS_PER_SECOND_I128);
    let nanos = total.rem_euclid(NANOS_PER_SECOND_I128);
    Ok((seconds as i64, nanos as i32))
}

/// Computes total nanoseconds for a standard duration within the `std.time` range.
fn total_nanos_from_std_duration(duration: StdDuration) -> TimeResult<i128> {
    if duration.as_secs() > i64::MAX as u64 {
        return Err(TimeError::time_overflow(
            "std::time::Duration is larger than std.time range",
        ));
    }
    let secs = duration.as_secs() as i128;
    let nanos = duration.subsec_nanos() as i128;
    let total = secs * NANOS_PER_SECOND_I128 + nanos;
    if total > MAX_TOTAL_NANOS {
        return Err(TimeError::time_overflow(
            "std::time::Duration is larger than std.time range",
        ));
    }
    Ok(total)
}

#[cfg(test)]
mod provider_tests {
    use super::*;

    #[test]
    fn virtual_clock_advance_updates_wall_and_monotonic() {
        let start = Timestamp::from_parts(100, 0);
        let clock = VirtualClock::with_start(start);
        let step = Duration::from_millis(25);

        clock.advance(step).expect("advance");

        let wall = ClockProvider::now(&clock).expect("now");
        let mono = ClockProvider::instant_now(&clock).expect("monotonic now");
        assert_eq!(wall, Timestamp::from_parts(100, 25_000_000));
        assert_eq!(
            mono,
            Instant::try_from_parts(100, 25_000_000).expect("monotonic")
        );
    }

    #[test]
    fn virtual_clock_sleep_until_advances_when_deadline_is_future() {
        let start = Timestamp::from_parts(10, 0);
        let clock = VirtualClock::with_start(start);
        let deadline = Instant::try_from_parts(11, 500_000_000).expect("monotonic deadline");

        ClockProvider::sleep_until(&clock, deadline).expect("sleep_until");

        let wall = ClockProvider::now(&clock).expect("now");
        let mono = ClockProvider::instant_now(&clock).expect("monotonic now");
        assert_eq!(wall, Timestamp::from_parts(11, 500_000_000));
        assert_eq!(mono, deadline);
    }
}

#[cfg(all(test, feature = "time"))]
mod tests {
    use super::*;
    use crate::io::time_env_snapshot;
    use crate::prelude::ensure::IntoDiagnostic;
    use crate::text::{self, LocaleId, Str};
    use serde_json::Value;
    use std::sync::Arc;
    use std::time::Duration as StdDuration;

    const TIMEZONE_CASES_JSON: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/..",
        "/tests/data/time/timezone_cases.json"
    ));
    const TIMEZONE_IANA_JSON: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/..",
        "/tests/data/time/timezone_iana.json"
    ));
    const TIME_FORMAT_CASES_JSON: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/..",
        "/tests/data/time/format/format_cases.json"
    ));
    const TIME_FORMAT_PARSE_JSON: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/..",
        "/tests/data/time/format/parse_cases.json"
    ));
    const TIME_ICU_FORMAT_JSON: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/..",
        "/tests/data/time/format/icu_cases.json"
    ));

    #[test]
    fn timestamp_from_parts_normalizes() {
        let ts = Timestamp::from_parts(10, 1_500_000_000);
        assert_eq!(ts.seconds(), 11);
        assert_eq!(ts.nanos(), 500_000_000);
    }

    #[test]
    fn duration_between_matches_manual_diff() {
        let start = Timestamp::from_parts(5, 250_000_000);
        let end = Timestamp::from_parts(8, 750_000_000);
        let diff = duration_between(start, end).expect("same clock domain");
        assert_eq!(diff.seconds(), 3);
        assert_eq!(diff.nanos(), 500_000_000);
    }

    #[test]
    fn timestamp_domain_is_preserved_and_mixed_difference_is_rejected() {
        let wall = Timestamp::from_parts(5, 0);
        let monotonic = Timestamp::try_from_monotonic_parts(5, 0).expect("monotonic");
        assert_eq!(wall.clock_domain(), ClockDomain::Wall);
        assert_eq!(monotonic.clock_domain(), ClockDomain::Monotonic);
        assert!(duration_between(wall, monotonic).is_err());
        assert_eq!(
            monotonic
                .checked_add_duration(Duration::from_seconds(1))
                .expect("add")
                .clock_domain(),
            ClockDomain::Monotonic
        );
    }

    #[test]
    fn monotonic_timestamp_cannot_cross_wall_clock_boundaries() {
        let monotonic = Timestamp::try_from_monotonic_parts(5, 0).expect("monotonic");
        assert!(format(monotonic, &TimeFormat::Unix).is_err());
        assert!(convert_timezone(monotonic, utc(), utc()).is_err());
    }

    #[test]
    fn duration_deserialization_matches_constructor_normalization() {
        for (seconds, nanos) in [(1_i64, 1_500_000_000_i32), (0, -1), (-2, 500_000_000)] {
            let value = serde_json::json!({"seconds": seconds, "nanos": nanos});
            let restored: Duration = serde_json::from_value(value).expect("正規化可能");
            assert_eq!(restored, Duration::try_from_parts(seconds, nanos).unwrap());
            assert!((0..1_000_000_000).contains(&restored.nanos()));
            let roundtrip: Duration =
                serde_json::from_value(serde_json::to_value(restored).unwrap()).unwrap();
            assert_eq!(restored, roundtrip);
        }
    }

    #[test]
    fn duration_deserialization_rejects_seconds_overflow() {
        for value in [
            serde_json::json!({"seconds": i64::MAX, "nanos": 1_000_000_000}),
            serde_json::json!({"seconds": i64::MIN, "nanos": -1}),
            serde_json::json!({"seconds": 0, "nanos": 3_000_000_000_i64}),
        ] {
            assert!(serde_json::from_value::<Duration>(value).is_err());
        }
    }

    #[test]
    fn add_duration_respects_sign() {
        let ts = Timestamp::from_parts(10, 0);
        let delta = Duration::from_parts(-2, 500_000_000);
        let result = add_duration(ts, delta);
        assert_eq!(result.seconds(), 8);
        assert_eq!(result.nanos(), 500_000_000);
    }

    #[test]
    fn monotonic_now_is_non_decreasing() {
        let first = instant_now().expect("monotonic clock should be available");
        thread::sleep(StdDuration::from_millis(1));
        let second = instant_now().expect("monotonic clock should be available");
        assert!(second >= first, "monotonic clock regressed");
    }

    #[test]
    fn sleep_rejects_negative_duration() {
        let err = sleep(Duration::from_parts(-1, 0)).expect_err("negative sleep should fail");
        assert_eq!(err.kind(), TimeErrorKind::TimeOverflow);
    }

    #[test]
    fn time_effects_and_metrics_are_recorded() {
        let _ = take_time_effects_snapshot();
        let _ = take_time_syscall_metrics();
        now().expect("now");
        let zero = Duration::from_millis(0);
        sleep(zero).expect("sleep");
        let labels = take_time_effects_snapshot();
        assert!(
            labels.time,
            "time effect bit should be set after calling now/sleep"
        );
        assert!(
            labels.time_calls >= 2,
            "time_calls should record per-call count"
        );
        let metrics = take_time_syscall_metrics();
        assert!(metrics.calls >= 2);
        assert_eq!(metrics.clock_mode, Some(TimeClockMode::System));
    }

    #[test]
    fn system_and_virtual_metrics_include_clock_mode() {
        install_system_clock().expect("install system clock");
        let _ = take_time_syscall_metrics();
        sleep(Duration::from_millis(1)).expect("system sleep");
        let system_metrics = take_time_syscall_metrics();
        assert_eq!(system_metrics.clock_mode, Some(TimeClockMode::System));
        assert!(system_metrics.calls >= 1);

        let virtual_clock = Arc::new(VirtualClock::with_start(Timestamp::from_parts(20, 0)));
        install_clock_provider(virtual_clock, ClockMode::Virtual).expect("install virtual clock");
        let _ = take_time_syscall_metrics();
        sleep(Duration::from_millis(1)).expect("virtual sleep");
        let virtual_metrics = take_time_syscall_metrics();
        assert_eq!(virtual_metrics.clock_mode, Some(TimeClockMode::Virtual));
        assert!(virtual_metrics.calls >= 1);

        install_system_clock().expect("restore system clock");
    }

    #[test]
    fn timezone_cases_from_dataset() {
        let dataset: Value =
            serde_json::from_str(TIMEZONE_CASES_JSON).expect("timezone dataset json");
        let cases = dataset["cases"].as_array().expect("cases array must exist");
        for case in cases {
            let expected = case["offset_seconds"]
                .as_i64()
                .expect("offset seconds as i64");
            let aliases = case["aliases"]
                .as_array()
                .expect("aliases array must exist");
            for alias in aliases {
                let alias = alias.as_str().expect("alias as string");
                let tz = timezone(alias).expect("timezone lookup should succeed");
                assert_eq!(tz.offset().seconds(), expected);
            }
        }
        let convert_cases = dataset["convert_cases"].as_array().expect("convert cases");
        for case in convert_cases {
            let ts_obj = case["timestamp"].as_object().expect("timestamp object");
            let seconds = ts_obj["seconds"].as_i64().expect("seconds field");
            let nanos = ts_obj["nanos"].as_i64().unwrap_or(0) as i32;
            let ts = Timestamp::from_parts(seconds, nanos);
            let from = case["from"].as_str().expect("from timezone");
            let to = case["to"].as_str().expect("to timezone");
            let converted = convert_timezone(
                ts,
                timezone(from).expect("source tz"),
                timezone(to).expect("target tz"),
            )
            .expect("conversion");
            assert_eq!(
                converted.seconds(),
                case["expected_seconds"].as_i64().expect("expected seconds")
            );
            assert_eq!(
                converted.nanos(),
                case["expected_nanos"].as_i64().unwrap_or(0) as i32
            );
        }
        let bounds = dataset["local_timezone_expectations"]
            .as_object()
            .expect("local bounds");
        if let Ok(local_zone) = local() {
            let min = bounds["allowed_min_offset_seconds"]
                .as_i64()
                .unwrap_or(-50400);
            let max = bounds["allowed_max_offset_seconds"]
                .as_i64()
                .unwrap_or(50400);
            let actual = local_zone.offset().seconds();
            assert!(
                actual >= min && actual <= max,
                "local offset {actual} is outside {min}..={max}"
            );
        } else {
            // `time::OffsetDateTime::now_local()` may fail inside hermetic CI environments.
        }

        let iana_dataset: Value =
            serde_json::from_str(TIMEZONE_IANA_JSON).expect("iana dataset json");
        let iana_cases = iana_dataset["cases"].as_array().expect("iana cases array");
        for case in iana_cases {
            let name = case["name"].as_str().expect("iana name");
            let error = timezone(name).expect_err("regional names belong to official.time.civil");
            assert_eq!(error.kind(), TimeErrorKind::InvalidTimezone);
            assert_eq!(error.into_diagnostic().extensions["time"]["timezone"], name);
        }
    }

    #[test]
    fn time_error_into_diagnostic_includes_metadata() {
        let ts = Timestamp::from_parts(42, 100);
        let diag = TimeError::invalid_timezone("invalid tz")
            .with_timezone("UTC+99:99")
            .with_timestamp(ts)
            .into_diagnostic();
        assert_eq!(diag.code, "time.invalid_timezone");
        let time_extension = diag
            .extensions
            .get("time")
            .and_then(|value| value.as_object())
            .expect("time extension");
        assert_eq!(
            time_extension.get("timezone"),
            Some(&Value::String("UTC+99:99".into()))
        );
        assert_eq!(
            diag.audit_metadata.get("time.platform"),
            Some(&Value::String(std::env::consts::OS.into()))
        );
    }

    #[test]
    fn time_error_includes_format_metadata() {
        let diag = TimeError::invalid_format("bad pattern")
            .with_format_pattern("custom")
            .with_locale("und")
            .into_diagnostic();
        assert_eq!(
            diag.audit_metadata.get("time.format.pattern"),
            Some(&Value::String("custom".into()))
        );
        assert_eq!(
            diag.audit_metadata.get("time.locale"),
            Some(&Value::String("und".into()))
        );
    }

    #[test]
    fn time_error_includes_env_snapshot_metadata() {
        std::env::set_var("TZ", "UTC");
        std::env::set_var("LC_TIME", "ja_JP");
        let snapshot = time_env_snapshot();
        let diag = TimeError::system_clock_unavailable("env metadata")
            .with_env_snapshot(&snapshot)
            .into_diagnostic();
        assert_eq!(
            diag.audit_metadata.get("time.env.timezone"),
            Some(&Value::String("UTC".into()))
        );
        assert_eq!(
            diag.audit_metadata.get("time.env.locale"),
            Some(&Value::String("ja_JP".into()))
        );
        std::env::remove_var("TZ");
        std::env::remove_var("LC_TIME");
    }

    #[test]
    fn time_format_cases_from_dataset() {
        let dataset: Value =
            serde_json::from_str(TIME_FORMAT_CASES_JSON).expect("format dataset json");
        let cases = dataset["cases"].as_array().expect("format cases array");
        for case in cases {
            let ts = parse_timestamp_from_value(&case["timestamp"]);
            let fmt_spec = parse_format_case(case);
            let locale = parse_locale(case);
            let result = if let Some(locale) = locale.as_ref() {
                format_with_locale(ts, &fmt_spec, Some(locale))
            } else {
                format(ts, &fmt_spec)
            }
            .expect("format success");
            assert_eq!(
                result.as_str(),
                case["expected"].as_str().expect("expected str")
            );
        }
    }

    #[test]
    fn time_parse_cases_from_dataset() {
        let dataset: Value =
            serde_json::from_str(TIME_FORMAT_PARSE_JSON).expect("parse dataset json");
        let cases = dataset["cases"].as_array().expect("parse cases array");
        for case in cases {
            let input_value = case["input"].as_str().expect("input string");
            let str_ref = Str::from(input_value);
            let fmt_spec = parse_format_case(case);
            let locale = parse_locale(case);
            let parsed = if let Some(locale) = locale.as_ref() {
                parse_with_locale(&str_ref, &fmt_spec, Some(locale))
            } else {
                parse(&str_ref, &fmt_spec)
            }
            .expect("parse success");
            let expected = parse_timestamp_from_value(&case["timestamp"]);
            assert_eq!(parsed.seconds(), expected.seconds());
            assert_eq!(parsed.nanos(), expected.nanos());
        }
    }

    #[test]
    fn custom_format_accepts_supported_locale() {
        let locale = LocaleId::parse("ja-JP").expect("locale parse");
        let formatted = format_with_locale(
            Timestamp::unix_epoch(),
            &TimeFormat::custom("yyyy"),
            Some(&locale),
        )
        .expect("ja-JP custom format should be supported");
        assert_eq!(formatted.as_str(), "1970");
    }

    #[test]
    fn custom_format_requires_quoted_literals_and_reports_pattern_byte() {
        let timestamp = Timestamp::unix_epoch();
        let pattern = TimeFormat::custom("yyyy-MM-dd'T'HH:mm:ss '[年]' ''");
        let output = format(timestamp, &pattern).expect("quoted literals");
        assert_eq!(output.as_str(), "1970-01-01T00:00:00 [年] '");
        assert_eq!(
            parse(&Str::from(output.as_str()), &pattern).unwrap(),
            timestamp
        );

        for (pattern, position) in [
            ("yyyy-MMMM-dd", 5),
            ("yyyy '[年]", 5),
            ("年yyyy 'x", 8),
            ("[month repr:long]", 0),
            ("yyyy-MM-dd.SSSSSSSSSS", 11),
        ] {
            let error = format(timestamp, &TimeFormat::custom(pattern)).unwrap_err();
            assert_eq!(error.kind(), TimeErrorKind::InvalidFormat);
            assert!(error
                .message()
                .contains(&format!("pattern byte {position}")));
        }
    }

    #[test]
    fn custom_parse_uses_utc_by_default_and_respects_explicit_offsets() {
        let plain = TimeFormat::custom("yyyy-MM-dd'T'HH:mm:ss");
        let with_offset = TimeFormat::custom("yyyy-MM-dd'T'HH:mm:ssXXX");
        let epoch = Timestamp::unix_epoch();
        assert_eq!(
            format(epoch, &with_offset).unwrap().as_str(),
            "1970-01-01T00:00:00Z"
        );
        assert_eq!(
            parse(&Str::from("1970-01-01T00:00:00"), &plain).unwrap(),
            epoch
        );
        for text in [
            "1970-01-01T00:00:00Z",
            "1970-01-01T09:00:00+09:00",
            "1969-12-31T23:30:00-00:30",
        ] {
            assert_eq!(parse(&Str::from(text), &with_offset).unwrap(), epoch);
        }
        for text in [
            "1970-01-01T00:00:00",
            "1970-01-01T00:00:00+18:01",
            "1970-01-01T00:00:00+00:60",
            "1970-01-01T00:00:00Zjunk",
        ] {
            assert_eq!(
                parse(&Str::from(text), &with_offset).unwrap_err().kind(),
                TimeErrorKind::InvalidFormat
            );
        }
    }

    #[test]
    fn format_records_unicode_effects() {
        text::take_text_effects_snapshot();
        let ts = Timestamp::from_parts(0, 0);
        let _ = format(ts, &TimeFormat::Rfc3339).expect("format");
        let labels = text::take_text_effects_snapshot();
        assert!(labels.unicode, "format should record unicode effect");
    }

    #[test]
    fn time_format_icu_cases_from_dataset() {
        let dataset: Value = serde_json::from_str(TIME_ICU_FORMAT_JSON).expect("icu dataset json");
        let cases = dataset["cases"].as_array().expect("icu cases array");
        for case in cases {
            let ts = parse_timestamp_from_value(&case["timestamp"]);
            let pattern = case["pattern"].as_str().expect("icu pattern");
            let locale = parse_locale(case);
            let fmt = TimeFormat::custom(pattern);
            let formatted = if let Some(locale) = locale.as_ref() {
                format_with_locale(ts, &fmt, Some(locale))
            } else {
                format(ts, &fmt)
            }
            .expect("icu format success");
            assert_eq!(
                formatted.as_str(),
                case["expected"].as_str().expect("icu expected")
            );
        }
    }

    #[test]
    fn time_parse_icu_cases_from_dataset() {
        let dataset: Value = serde_json::from_str(TIME_ICU_FORMAT_JSON).expect("icu dataset json");
        let cases = dataset["cases"].as_array().expect("icu cases array");
        for case in cases {
            let input = case["input"].as_str().expect("icu input");
            let str_ref = Str::from(input);
            let pattern = case["pattern"].as_str().expect("icu pattern");
            let locale = parse_locale(case);
            let fmt = TimeFormat::custom(pattern);
            let parsed = if let Some(locale) = locale.as_ref() {
                parse_with_locale(&str_ref, &fmt, Some(locale))
            } else {
                parse(&str_ref, &fmt)
            }
            .expect("icu parse success");
            let expected = parse_timestamp_from_value(&case["timestamp"]);
            assert_eq!(parsed.seconds(), expected.seconds());
            assert_eq!(parsed.nanos(), expected.nanos());
        }
    }

    #[test]
    fn planned_locale_is_rejected() {
        let locale = LocaleId::parse("az-Latn").expect("locale parse");
        let err = format_with_locale(Timestamp::unix_epoch(), &TimeFormat::Rfc3339, Some(&locale))
            .expect_err("planned locale should fail");
        assert_eq!(err.kind(), TimeErrorKind::InvalidFormat);
        assert!(
            err.message().contains("status"),
            "error message should reference status for planned locale"
        );
    }

    fn parse_timestamp_from_value(value: &Value) -> Timestamp {
        let seconds = value["seconds"].as_i64().expect("seconds");
        let nanos = value["nanos"].as_i64().unwrap_or(0) as i32;
        Timestamp::from_parts(seconds, nanos)
    }

    fn parse_format_case(case: &Value) -> TimeFormat {
        match case["format"].as_str().expect("format name") {
            "rfc3339" => TimeFormat::Rfc3339,
            "unix" => TimeFormat::Unix,
            "custom" => {
                let pattern = case["pattern"].as_str().expect("custom pattern");
                TimeFormat::custom(pattern)
            }
            other => panic!("unsupported format {other}"),
        }
    }

    fn parse_locale(case: &Value) -> Option<LocaleId> {
        case.get("locale")
            .and_then(|value| value.as_str())
            .map(|raw| LocaleId::parse(raw).expect("locale parse"))
    }
}
