//! Internal tracking for time effects and system call metrics.
//!
//! Effects from `std.time` calls and clock access statistics are collected
//! in thread-local storage and can be retrieved as snapshots.

use std::cell::Cell;
use std::time::Duration as StdDuration;

use crate::prelude::iter::EffectSet;
use serde::{Deserialize, Serialize};

thread_local! {
    /// Thread-local time effect counters.
    static TIME_EFFECTS: Cell<EffectSet> = const { Cell::new(EffectSet::PURE) };
    /// Thread-local system call metrics.
    static TIME_METRICS: Cell<TimeSyscallMetrics> = Cell::new(TimeSyscallMetrics::default());
    /// Most recently observed clock mode for this thread.
    static TIME_CLOCK_MODE: Cell<TimeClockMode> = const { Cell::new(TimeClockMode::System) };
}

/// Clock mode observed by the time API.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::TimeClockMode;
/// let mode = TimeClockMode::System;
/// assert!(matches!(mode, TimeClockMode::System));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeClockMode {
    /// System mode returns the current system time.
    System,
    /// Virtual mode uses a virtual clock.
    Virtual,
    /// Manual mode advances in manual ticks.
    Manual,
}

/// System call statistics observed by the time API.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::TimeSyscallMetrics;
/// let metrics = TimeSyscallMetrics::default();
/// assert_eq!(metrics.calls, 0);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TimeSyscallMetrics {
    /// Number of recorded calls.
    pub calls: u64,
    /// Total latency in nanoseconds.
    pub total_latency_ns: u128,
    /// Maximum latency in nanoseconds.
    pub max_latency_ns: u128,
    /// Clock mode at the time of recording.
    pub clock_mode: Option<TimeClockMode>,
}

impl TimeSyscallMetrics {
    /// Returns the average latency, or `None` if no calls were recorded.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::TimeSyscallMetrics;
    /// let metrics = TimeSyscallMetrics::default();
    /// assert_eq!(metrics.average_latency_ns(), None);
    /// ```
    pub fn average_latency_ns(&self) -> Option<u128> {
        if self.calls == 0 {
            return None;
        }
        Some(self.total_latency_ns / self.calls as u128)
    }
}

/// Records `effect {time}` and updates system call metrics.
pub(crate) fn record_time_call(latency: StdDuration) {
    TIME_EFFECTS.with(|slot| {
        let mut current = slot.get();
        current.record_time_call();
        slot.set(current);
    });

    let latency_ns = latency.as_nanos();
    TIME_METRICS.with(|slot| {
        let mut metrics = slot.get();
        metrics.calls = metrics.calls.saturating_add(1);
        metrics.total_latency_ns = metrics.total_latency_ns.saturating_add(latency_ns);
        metrics.max_latency_ns = metrics.max_latency_ns.max(latency_ns);
        slot.set(metrics);
    });
}

/// Records the current clock mode in thread-local storage.
pub(crate) fn record_clock_mode(mode: TimeClockMode) {
    TIME_CLOCK_MODE.with(|slot| slot.set(mode));
}

/// Returns the recorded effects and resets the thread-local value.
pub(crate) fn take_recorded_effects() -> EffectSet {
    TIME_EFFECTS.with(|slot| {
        let effects = slot.get();
        slot.set(EffectSet::PURE);
        effects
    })
}

/// Returns the recorded system call metrics and resets the thread-local value.
pub(crate) fn take_syscall_metrics() -> TimeSyscallMetrics {
    let mode = TIME_CLOCK_MODE.with(|slot| slot.get());
    TIME_METRICS.with(|slot| {
        let mut snapshot = slot.get();
        snapshot.clock_mode = Some(mode);
        slot.set(TimeSyscallMetrics::default());
        snapshot
    })
}
