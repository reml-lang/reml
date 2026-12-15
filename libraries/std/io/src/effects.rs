//! Collects I/O effects and watcher metrics.
//!
//! Stores effect labels and watch statistics in thread-local storage
//! for later retrieval as snapshots.

use std::cell::Cell;

use crate::prelude::iter::{EffectLabels, EffectSet};

thread_local! {
    /// Thread-local storage for I/O effects.
    static IO_EFFECTS: Cell<EffectSet> = const { Cell::new(EffectSet::PURE) };
    /// Thread-local storage for watcher statistics.
    static WATCH_METRICS: Cell<WatchMetricsSnapshot> = const { Cell::new(WatchMetricsSnapshot::EMPTY) };
}

/// Snapshot of watcher event queue statistics.
///
/// Returned by [`take_watch_metrics_snapshot`].
///
/// # Examples
///
/// ```
/// use reml_runtime::io::WatchMetricsSnapshot;
///
/// let snapshot = WatchMetricsSnapshot::new(2, 100);
/// assert_eq!(snapshot.queue_size, 2);
/// ```
///
/// # Notes
///
/// - The value is lightweight and `Copy`.
/// - The snapshot holds no borrowed references.
/// - Concurrent reads through shared references are safe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WatchMetricsSnapshot {
    /// Queue size at the time of sampling.
    pub queue_size: u32,
    /// Average delay at the time of sampling, in nanoseconds.
    pub delay_ns: u64,
}

impl WatchMetricsSnapshot {
    /// Empty metrics snapshot.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::WatchMetricsSnapshot;
    ///
    /// let snapshot = WatchMetricsSnapshot::EMPTY;
    /// assert_eq!(snapshot.queue_size, 0);
    /// ```
    pub const EMPTY: Self = Self {
        queue_size: 0,
        delay_ns: 0,
    };

    /// Builds a snapshot from queue size and latency.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::WatchMetricsSnapshot;
    ///
    /// let snapshot = WatchMetricsSnapshot::new(12, 450);
    /// assert_eq!(snapshot.queue_size, 12);
    /// assert_eq!(snapshot.delay_ns, 450);
    /// ```
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - The snapshot holds no borrowed references.
    /// - Concurrent reads through shared references are safe.
    /// - Caps `queue_size` at `u32::MAX`.
    pub fn new(queue_size: usize, delay_ns: u64) -> Self {
        Self {
            queue_size: queue_size.min(u32::MAX as usize) as u32,
            delay_ns,
        }
    }
}

/// Records an I/O operation.
pub(crate) fn record_io_operation(_bytes: usize) {
    IO_EFFECTS.with(|slot| {
        let mut current = slot.get();
        current.mark_io_blocking();
        slot.set(current);
    });
}

/// Records an `fs.sync` operation.
pub(crate) fn record_fs_sync_operation() {
    IO_EFFECTS.with(|slot| {
        let mut current = slot.get();
        current.mark_fs_sync();
        slot.set(current);
    });
}

/// Records an async I/O operation.
pub(crate) fn record_async_io_operation() {
    IO_EFFECTS.with(|slot| {
        let mut current = slot.get();
        current.mark_io_async();
        slot.set(current);
    });
}

/// Records effects associated with security policy checks.
#[allow(dead_code)]
pub(crate) fn record_security_event() {
    IO_EFFECTS.with(|slot| {
        let mut current = slot.get();
        current.mark_security();
        slot.set(current);
    });
}

/// Records memory effects for allocating an I/O buffer.
pub(crate) fn record_buffer_allocation(bytes: usize) {
    record_mem_effect(bytes);
}

/// Records memory effects for using an I/O buffer.
pub(crate) fn record_buffer_usage(bytes: usize) {
    record_mem_effect(bytes);
}

/// Records a memory effect based on the byte count.
fn record_mem_effect(bytes: usize) {
    if bytes == 0 {
        return;
    }
    IO_EFFECTS.with(|slot| {
        let mut current = slot.get();
        current.mark_mem();
        current.record_mem_bytes(bytes);
        slot.set(current);
    });
}

/// Takes and resets recorded effects. Restricted to the crate for tests.
#[allow(dead_code)]
pub(crate) fn take_recorded_effects() -> EffectSet {
    IO_EFFECTS.with(|slot| {
        let effects = slot.get();
        slot.set(EffectSet::PURE);
        effects
    })
}

/// Takes effect labels recorded by I/O APIs and resets their storage.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::take_io_effects_snapshot;
///
/// let labels = take_io_effects_snapshot();
/// assert!(!labels.io_async);
/// ```
///
/// # Notes
///
/// - Ownership of the result transfers to the caller.
/// - The result holds no borrowed references.
/// - Only returns effects from the current thread.
pub fn take_io_effects_snapshot() -> EffectLabels {
    take_recorded_effects().to_labels()
}

/// Records watcher queue statistics.
pub(crate) fn record_watch_metrics(queue_size: usize, delay_ns: u64) {
    WATCH_METRICS.with(|slot| {
        slot.set(WatchMetricsSnapshot::new(queue_size, delay_ns));
    });
}

/// Takes and resets the recorded watcher statistics.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::{take_watch_metrics_snapshot, WatchMetricsSnapshot};
///
/// let snapshot = take_watch_metrics_snapshot();
/// assert_eq!(snapshot, WatchMetricsSnapshot::EMPTY);
/// ```
///
/// # Notes
///
/// - Ownership of the result transfers to the caller.
/// - The result holds no borrowed references.
/// - Only returns statistics from the current thread.
pub fn take_watch_metrics_snapshot() -> WatchMetricsSnapshot {
    WATCH_METRICS.with(|slot| {
        let snapshot = slot.get();
        slot.set(WatchMetricsSnapshot::EMPTY);
        snapshot
    })
}

/// Returns the default effect labels for blocking I/O.
pub(crate) fn blocking_io_effect_labels() -> EffectLabels {
    EffectLabels {
        mem: false,
        mutating: false,
        debug: false,
        async_pending: false,
        audit: false,
        cell: false,
        rc: false,
        unicode: false,
        io: true,
        io_blocking: true,
        io_async: false,
        security: false,
        transfer: false,
        fs_sync: false,
        mem_bytes: 0,
        predicate_calls: 0,
        rc_ops: 0,
        time: false,
        time_calls: 0,
        io_blocking_calls: 1,
        io_async_calls: 0,
        fs_sync_calls: 0,
        security_events: 0,
    }
}

/// Returns the default effect labels for `fs.sync` operations.
pub(crate) fn fs_sync_effect_labels() -> EffectLabels {
    let mut labels = blocking_io_effect_labels();
    labels.fs_sync = true;
    labels.fs_sync_calls = 1;
    labels
}
