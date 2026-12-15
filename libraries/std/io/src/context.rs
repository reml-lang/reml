//! Context for I/O operations.
//!
//! [`IoContext`] keeps paths, effect labels, statistics, and other details
//! for I/O errors and audit logs.

use std::path::PathBuf;

use super::effects::WatchMetricsSnapshot;
use crate::prelude::iter::EffectLabels;
#[cfg(any(feature = "time", feature = "metrics"))]
use crate::time::{self, Timestamp};
#[cfg(not(any(feature = "time", feature = "metrics")))]
use std::time::SystemTime as Timestamp;

/// Context associated with an I/O operation.
///
/// Groups the operation name, path, capability, and statistics
/// needed for error reports and audit logs.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::IoContext;
///
/// let context = IoContext::new("read").with_helper("read_file");
/// assert_eq!(context.operation(), "read");
/// assert_eq!(context.helper(), Some("read_file"));
/// ```
///
/// # Notes
///
/// - `operation` and `helper` borrow static strings.
/// - Paths and statistics are owned.
/// - Concurrent reads are safe while access uses only shared references.
///
/// See also: [`IoError`](crate::io::IoError), [`BufferStats`], [`WatchStats`], [`GlobStats`]
#[derive(Debug, Clone)]
pub struct IoContext {
    /// Static operation name.
    operation: &'static str,
    /// Label for supplemental information.
    helper: Option<&'static str>,
    /// Associated path.
    path: Option<PathBuf>,
    /// Capability identifier.
    capability: Option<&'static str>,
    /// Number of bytes processed.
    bytes_processed: Option<u64>,
    /// Time of recording.
    timestamp: Timestamp,
    /// Effect labels.
    effects: EffectLabels,
    /// Buffer statistics.
    buffer: Option<BufferStats>,
    /// Watch statistics.
    watch: Option<WatchStats>,
    /// Glob statistics.
    glob: Option<GlobStats>,
}

impl IoContext {
    /// Creates context for the specified operation.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let context = IoContext::new("write");
    /// assert_eq!(context.operation(), "write");
    /// ```
    ///
    /// # Notes
    ///
    /// - `operation` is stored as a borrowed static string.
    /// - The timestamp is initialized to the current time.
    /// - The effect labels are initially empty.
    pub fn new(operation: &'static str) -> Self {
        Self {
            operation,
            helper: None,
            path: None,
            capability: None,
            bytes_processed: None,
            timestamp: current_timestamp(),
            effects: empty_effect_labels(),
            buffer: None,
            watch: None,
            glob: None,
        }
    }

    /// Attaches the number of bytes processed.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let context = IoContext::new("copy").with_bytes_processed(128);
    /// assert_eq!(context.bytes_processed(), Some(128));
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies `bytes` by value.
    /// - Replaces an existing value if present.
    /// - Ownership of the result transfers to the caller.
    pub fn with_bytes_processed(mut self, bytes: u64) -> Self {
        self.bytes_processed = Some(bytes);
        self
    }

    /// Attaches a path.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let context = IoContext::new("open").with_path("sample.txt");
    /// assert!(context.path().is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - Converts `path` to an owned `PathBuf`.
    /// - Replaces any existing path.
    /// - The result owns the path.
    pub fn with_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.path = Some(path.into());
        self
    }

    /// Attaches a label for supplemental information.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let context = IoContext::new("read").with_helper("read_file");
    /// assert_eq!(context.helper(), Some("read_file"));
    /// ```
    ///
    /// # Notes
    ///
    /// - Stores `helper` as a borrowed static string.
    /// - Replaces an existing value if present.
    /// - Ownership of the result transfers to the caller.
    pub fn with_helper(mut self, helper: &'static str) -> Self {
        self.helper = Some(helper);
        self
    }

    /// Attaches a capability.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let context = IoContext::new("open").with_capability("io/fs/read");
    /// assert_eq!(context.capability(), Some("io/fs/read"));
    /// ```
    ///
    /// # Notes
    ///
    /// - Stores `capability` as a borrowed static string.
    /// - Replaces an existing value if present.
    /// - Ownership of the result transfers to the caller.
    pub fn with_capability(mut self, capability: &'static str) -> Self {
        self.capability = Some(capability);
        self
    }

    /// Attaches a timestamp.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let base = IoContext::new("stat");
    /// let timestamp = base.timestamp();
    /// let context = base.with_timestamp(timestamp);
    /// assert_eq!(context.timestamp(), timestamp);
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies `timestamp` by value.
    /// - Replaces an existing value if present.
    /// - Ownership of the result transfers to the caller.
    pub fn with_timestamp(mut self, timestamp: Timestamp) -> Self {
        self.timestamp = timestamp;
        self
    }

    /// Sets the timestamp.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let mut context = IoContext::new("stat");
    /// let timestamp = context.timestamp();
    /// context.set_timestamp(timestamp);
    /// assert_eq!(context.timestamp(), timestamp);
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies `timestamp` by value.
    /// - Replaces an existing value if present.
    /// - Updates through a mutable reference.
    pub fn set_timestamp(&mut self, timestamp: Timestamp) {
        self.timestamp = timestamp;
    }

    /// Sets the path.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let mut context = IoContext::new("open");
    /// context.set_path("config.toml".into());
    /// assert!(context.path().is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - Stores an owned `PathBuf`.
    /// - Replaces any existing path.
    /// - Updates through a mutable reference.
    pub fn set_path(&mut self, path: PathBuf) {
        self.path = Some(path);
    }

    /// Sets the supplemental label.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let mut context = IoContext::new("read");
    /// context.set_helper("read_file");
    /// assert_eq!(context.helper(), Some("read_file"));
    /// ```
    ///
    /// # Notes
    ///
    /// - Stores `helper` as a borrowed static string.
    /// - Replaces an existing value if present.
    /// - Updates through a mutable reference.
    pub fn set_helper(&mut self, helper: &'static str) {
        self.helper = Some(helper);
    }

    /// Returns the operation name.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let context = IoContext::new("read");
    /// assert_eq!(context.operation(), "read");
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a borrowed static string.
    /// - The caller retains ownership of the `IoContext`.
    /// - Concurrent calls through shared references are safe.
    pub fn operation(&self) -> &'static str {
        self.operation
    }

    /// Returns the supplemental label.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let context = IoContext::new("read").with_helper("read_file");
    /// assert_eq!(context.helper(), Some("read_file"));
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a borrowed static string when present.
    /// - Returns `None` if the value is unset.
    /// - Concurrent calls through shared references are safe.
    pub fn helper(&self) -> Option<&'static str> {
        self.helper
    }

    /// Returns the path.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let context = IoContext::new("open").with_path("sample.txt");
    /// assert!(context.path().is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a borrowed `PathBuf` when present.
    /// - Returns `None` if the value is unset.
    /// - The reference is bound by the lifetime of `self`.
    pub fn path(&self) -> Option<&PathBuf> {
        self.path.as_ref()
    }

    /// Returns the capability.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let context = IoContext::new("open").with_capability("io/fs/read");
    /// assert_eq!(context.capability(), Some("io/fs/read"));
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a borrowed static string when present.
    /// - Returns `None` if the value is unset.
    /// - Concurrent calls through shared references are safe.
    pub fn capability(&self) -> Option<&'static str> {
        self.capability
    }

    /// Returns the number of bytes processed.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let context = IoContext::new("copy").with_bytes_processed(42);
    /// assert_eq!(context.bytes_processed(), Some(42));
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies the `Option<u64>`.
    /// - Returns `None` if the value is unset.
    /// - Concurrent calls through shared references are safe.
    pub fn bytes_processed(&self) -> Option<u64> {
        self.bytes_processed
    }

    /// Returns the timestamp.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let context = IoContext::new("stat");
    /// let _ = context.timestamp();
    /// ```
    ///
    /// # Notes
    ///
    /// - The result is copied and retains no borrows.
    /// - Returns the initial timestamp or the most recently set value.
    /// - Concurrent calls through shared references are safe.
    pub fn timestamp(&self) -> Timestamp {
        self.timestamp
    }

    /// Returns the effect labels.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let context = IoContext::new("read");
    /// let labels = context.effects();
    /// assert!(!labels.io);
    /// ```
    ///
    /// # Notes
    ///
    /// - The result implements `Copy` and retains no borrows.
    /// - The effect labels are initially empty.
    /// - Concurrent calls through shared references are safe.
    pub fn effects(&self) -> EffectLabels {
        self.effects
    }

    /// Attaches effect labels.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let base = IoContext::new("read");
    /// let mut labels = base.effects();
    /// labels.io = true;
    /// let context = base.with_effects(labels);
    /// assert!(context.effects().io);
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies the `effects` value.
    /// - Replaces an existing value if present.
    /// - Ownership of the result transfers to the caller.
    pub fn with_effects(mut self, effects: EffectLabels) -> Self {
        self.effects = effects;
        self
    }

    /// Sets the effect labels.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let mut context = IoContext::new("read");
    /// let mut labels = context.effects();
    /// labels.io = true;
    /// context.set_effects(labels);
    /// assert!(context.effects().io);
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies the `effects` value.
    /// - Replaces an existing value if present.
    /// - Updates through a mutable reference.
    pub fn set_effects(&mut self, effects: EffectLabels) {
        self.effects = effects;
    }

    /// Returns the buffer statistics.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{BufferStats, IoContext};
    ///
    /// let context = IoContext::new("read").with_buffer_stats(BufferStats::new(256));
    /// assert!(context.buffer().is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a borrowed `BufferStats` when present.
    /// - Returns `None` if the value is unset.
    /// - The reference is bound by the lifetime of `self`.
    pub fn buffer(&self) -> Option<&BufferStats> {
        self.buffer.as_ref()
    }

    /// Returns the watch statistics.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{IoContext, WatchStats};
    ///
    /// let mut context = IoContext::new("watch");
    /// context.set_watch_stats(WatchStats::new(2, 100));
    /// assert!(context.watch_stats().is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a borrowed `WatchStats` when present.
    /// - Returns `None` if the value is unset.
    /// - The reference is bound by the lifetime of `self`.
    pub fn watch_stats(&self) -> Option<&WatchStats> {
        self.watch.as_ref()
    }

    /// Attaches buffer statistics.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{BufferStats, IoContext};
    ///
    /// let context = IoContext::new("read").with_buffer_stats(BufferStats::new(128));
    /// assert!(context.buffer().is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - The `IoContext` takes ownership of `stats`.
    /// - Replaces an existing value if present.
    /// - Ownership of the result transfers to the caller.
    pub fn with_buffer_stats(mut self, stats: BufferStats) -> Self {
        self.buffer = Some(stats);
        self
    }

    /// Sets the buffer statistics.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{BufferStats, IoContext};
    ///
    /// let mut context = IoContext::new("read");
    /// context.set_buffer_stats(BufferStats::new(128));
    /// assert!(context.buffer().is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - The `IoContext` takes ownership of `stats`.
    /// - Replaces an existing value if present.
    /// - Updates through a mutable reference.
    pub fn set_buffer_stats(&mut self, stats: BufferStats) {
        self.buffer = Some(stats);
    }

    /// Updates the buffer usage.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let mut context = IoContext::new("copy");
    /// context.update_buffer_usage(1024, 128);
    /// let stats = context.buffer().expect("buffer stats should exist");
    /// assert_eq!(stats.capacity(), 1024);
    /// assert_eq!(stats.fill(), 128);
    /// ```
    ///
    /// # Notes
    ///
    /// - Creates buffer statistics if `buffer` is absent.
    /// - Caps `capacity` and `fill` at the `u32` limit.
    /// - Records the current time as the last update.
    pub fn update_buffer_usage(&mut self, capacity: usize, fill: usize) {
        let stats = self
            .buffer
            .get_or_insert_with(|| BufferStats::new(capacity));
        stats.update(capacity, fill);
    }

    /// Attaches statistics from watch metrics.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{IoContext, WatchMetricsSnapshot};
    ///
    /// let metrics = WatchMetricsSnapshot::new(2, 100);
    /// let context = IoContext::new("watch").with_watch_stats_from_metrics(metrics);
    /// assert!(context.watch_stats().is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - Converts `metrics` to `WatchStats` and stores the result.
    /// - Replaces an existing value if present.
    /// - Ownership of the result transfers to the caller.
    pub fn with_watch_stats_from_metrics(mut self, metrics: WatchMetricsSnapshot) -> Self {
        self.watch = Some(WatchStats::from(metrics));
        self
    }

    /// Sets statistics from watch metrics.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{IoContext, WatchMetricsSnapshot};
    ///
    /// let metrics = WatchMetricsSnapshot::new(2, 100);
    /// let mut context = IoContext::new("watch");
    /// context.set_watch_stats_from_metrics(metrics);
    /// assert!(context.watch_stats().is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - Converts `metrics` to `WatchStats` and stores the result.
    /// - Replaces an existing value if present.
    /// - Updates through a mutable reference.
    pub fn set_watch_stats_from_metrics(&mut self, metrics: WatchMetricsSnapshot) {
        self.watch = Some(WatchStats::from(metrics));
    }

    /// Sets the watch statistics.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{IoContext, WatchStats};
    ///
    /// let mut context = IoContext::new("watch");
    /// context.set_watch_stats(WatchStats::new(2, 100));
    /// assert!(context.watch_stats().is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - The `IoContext` takes ownership of `stats`.
    /// - Replaces an existing value if present.
    /// - Updates through a mutable reference.
    pub fn set_watch_stats(&mut self, stats: WatchStats) {
        self.watch = Some(stats);
    }

    /// Returns the glob statistics.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let context = IoContext::new("glob").with_glob_pattern("*.reml");
    /// assert!(context.glob().is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a borrowed `GlobStats` when present.
    /// - Returns `None` if the value is unset.
    /// - The reference is bound by the lifetime of `self`.
    pub fn glob(&self) -> Option<&GlobStats> {
        self.glob.as_ref()
    }

    /// Attaches a glob pattern.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let context = IoContext::new("glob").with_glob_pattern("*.reml");
    /// assert_eq!(context.glob().unwrap().pattern(), "*.reml");
    /// ```
    ///
    /// # Notes
    ///
    /// - Converts `pattern` to an owned `String`.
    /// - Replaces an existing value if present.
    /// - Ownership of the result transfers to the caller.
    pub fn with_glob_pattern(mut self, pattern: impl Into<String>) -> Self {
        self.glob = Some(GlobStats::new(pattern));
        self
    }

    /// Sets the glob pattern.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let mut context = IoContext::new("glob");
    /// context.set_glob_pattern("*.reml");
    /// assert_eq!(context.glob().unwrap().pattern(), "*.reml");
    /// ```
    ///
    /// # Notes
    ///
    /// - Converts `pattern` to an owned `String`.
    /// - Creates glob statistics if `glob` is absent.
    /// - Updates through a mutable reference.
    pub fn set_glob_pattern(&mut self, pattern: impl Into<String>) {
        match self.glob.as_mut() {
            Some(glob) => glob.set_pattern(pattern),
            None => self.glob = Some(GlobStats::new(pattern)),
        }
    }

    /// Sets the path that caused a glob error.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::IoContext;
    ///
    /// let mut context = IoContext::new("glob");
    /// context.set_glob_offending_path("broken.reml");
    /// assert_eq!(
    ///     context.glob().unwrap().offending_path(),
    ///     Some("broken.reml")
    /// );
    /// ```
    ///
    /// # Notes
    ///
    /// - Converts `path` to an owned `String`.
    /// - Creates glob statistics with an empty pattern if `glob` is absent.
    /// - Updates through a mutable reference.
    pub fn set_glob_offending_path(&mut self, path: impl Into<String>) {
        if let Some(glob) = self.glob.as_mut() {
            glob.set_offending_path(path);
        } else {
            let mut stats = GlobStats::new(String::new());
            stats.set_offending_path(path);
            self.glob = Some(stats);
        }
    }
}

/// Buffer statistics.
///
/// Tracks the buffer capacity, fill level, and last update time.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::BufferStats;
///
/// let stats = BufferStats::new(256);
/// assert_eq!(stats.capacity(), 256);
/// ```
///
/// # Notes
///
/// - Caps `capacity` at `u32::MAX`.
/// - Caps `fill` at `capacity`.
/// - Concurrent reads are safe while access uses only shared references.
#[derive(Debug, Clone)]
pub struct BufferStats {
    /// Buffer capacity.
    capacity: u32,
    /// Buffer fill level.
    fill: u32,
    /// Last update time.
    last_fill_timestamp: Timestamp,
}

impl BufferStats {
    /// Creates buffer statistics.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::BufferStats;
    ///
    /// let stats = BufferStats::new(512);
    /// assert_eq!(stats.capacity(), 512);
    /// ```
    ///
    /// # Notes
    ///
    /// - Caps `capacity` at `u32::MAX`.
    /// - Initializes `fill` to zero.
    /// - Ownership of the result transfers to the caller.
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.min(u32::MAX as usize) as u32,
            fill: 0,
            last_fill_timestamp: current_timestamp(),
        }
    }

    /// Updates the buffer statistics.
    fn update(&mut self, capacity: usize, fill: usize) {
        self.capacity = capacity.min(u32::MAX as usize) as u32;
        self.fill = fill.min(self.capacity as usize) as u32;
        self.last_fill_timestamp = current_timestamp();
    }

    /// Returns the capacity.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::BufferStats;
    ///
    /// let stats = BufferStats::new(64);
    /// assert_eq!(stats.capacity(), 64);
    /// ```
    ///
    /// # Notes
    ///
    /// - The result is copied and retains no borrows.
    /// - Returns the capacity at the time of the call.
    /// - Concurrent calls through shared references are safe.
    pub fn capacity(&self) -> u32 {
        self.capacity
    }

    /// Returns the fill level.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::BufferStats;
    ///
    /// let stats = BufferStats::new(64);
    /// assert_eq!(stats.fill(), 0);
    /// ```
    ///
    /// # Notes
    ///
    /// - The result is copied and retains no borrows.
    /// - Returns the fill level at the time of the call.
    /// - Concurrent calls through shared references are safe.
    pub fn fill(&self) -> u32 {
        self.fill
    }

    /// Returns the last update time.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::BufferStats;
    ///
    /// let stats = BufferStats::new(64);
    /// let _ = stats.last_fill_timestamp();
    /// ```
    ///
    /// # Notes
    ///
    /// - The result is copied and retains no borrows.
    /// - Returns the timestamp available at the time of the call.
    /// - Concurrent calls through shared references are safe.
    pub fn last_fill_timestamp(&self) -> Timestamp {
        self.last_fill_timestamp
    }
}

/// Creates empty effect labels.
fn empty_effect_labels() -> EffectLabels {
    EffectLabels {
        mem: false,
        mutating: false,
        debug: false,
        async_pending: false,
        audit: false,
        cell: false,
        rc: false,
        unicode: false,
        io: false,
        io_blocking: false,
        io_async: false,
        security: false,
        transfer: false,
        fs_sync: false,
        mem_bytes: 0,
        predicate_calls: 0,
        rc_ops: 0,
        time: false,
        time_calls: 0,
        io_blocking_calls: 0,
        io_async_calls: 0,
        fs_sync_calls: 0,
        security_events: 0,
    }
}

/// Glob statistics.
///
/// Holds the glob pattern and the path that caused an error.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::GlobStats;
///
/// let stats = GlobStats::new("*.reml");
/// assert_eq!(stats.pattern(), "*.reml");
/// ```
///
/// # Notes
///
/// - Stores the pattern and path as owned strings.
/// - No input borrow is retained by `GlobStats`.
/// - Concurrent reads are safe while access uses only shared references.
#[derive(Debug, Clone)]
pub struct GlobStats {
    /// Glob pattern.
    pattern: String,
    /// Path that caused an error.
    offending_path: Option<String>,
}

impl GlobStats {
    /// Creates statistics for a glob pattern.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::GlobStats;
    ///
    /// let stats = GlobStats::new("*.reml");
    /// assert_eq!(stats.pattern(), "*.reml");
    /// ```
    ///
    /// # Notes
    ///
    /// - Converts `pattern` to an owned `String`.
    /// - Initializes `offending_path` to `None`.
    /// - Ownership of the result transfers to the caller.
    pub fn new(pattern: impl Into<String>) -> Self {
        Self {
            pattern: pattern.into(),
            offending_path: None,
        }
    }

    /// Returns the glob pattern.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::GlobStats;
    ///
    /// let stats = GlobStats::new("*.reml");
    /// assert_eq!(stats.pattern(), "*.reml");
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a borrowed string.
    /// - The reference is bound by the lifetime of `self`.
    /// - Concurrent calls through shared references are safe.
    pub fn pattern(&self) -> &str {
        &self.pattern
    }

    /// Returns the path that caused the error.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::GlobStats;
    ///
    /// let mut stats = GlobStats::new("*.reml");
    /// stats.set_offending_path("broken.reml");
    /// assert_eq!(stats.offending_path(), Some("broken.reml"));
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a borrowed string when present.
    /// - Returns `None` if the value is unset.
    /// - The reference is bound by the lifetime of `self`.
    pub fn offending_path(&self) -> Option<&str> {
        self.offending_path.as_deref()
    }

    /// Sets the glob pattern.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::GlobStats;
    ///
    /// let mut stats = GlobStats::new("*.txt");
    /// stats.set_pattern("*.reml");
    /// assert_eq!(stats.pattern(), "*.reml");
    /// ```
    ///
    /// # Notes
    ///
    /// - Converts `pattern` to an owned `String`.
    /// - Replaces an existing value if present.
    /// - Updates through a mutable reference.
    pub fn set_pattern(&mut self, pattern: impl Into<String>) {
        self.pattern = pattern.into();
    }

    /// Sets the path that caused the error.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::GlobStats;
    ///
    /// let mut stats = GlobStats::new("*.reml");
    /// stats.set_offending_path("broken.reml");
    /// assert_eq!(stats.offending_path(), Some("broken.reml"));
    /// ```
    ///
    /// # Notes
    ///
    /// - Converts `path` to an owned `String`.
    /// - Replaces an existing value if present.
    /// - Updates through a mutable reference.
    pub fn set_offending_path(&mut self, path: impl Into<String>) {
        self.offending_path = Some(path.into());
    }
}

/// Returns the current timestamp.
fn current_timestamp() -> Timestamp {
    #[cfg(any(feature = "time", feature = "metrics"))]
    {
        time::now().unwrap_or_else(|_| Timestamp::unix_epoch())
    }
    #[cfg(not(any(feature = "time", feature = "metrics")))]
    {
        Timestamp::now()
    }
}

/// Watch statistics.
///
/// Holds the watch queue size and average latency.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::WatchStats;
///
/// let stats = WatchStats::new(4, 250);
/// assert_eq!(stats.queue_size(), 4);
/// ```
///
/// # Notes
///
/// - The `Copy` value owns all of its data.
/// - Concurrent reads are safe while access uses only shared references.
/// - The value comes from a watch metrics snapshot.
#[derive(Debug, Clone, Copy)]
pub struct WatchStats {
    /// Event queue size.
    queue_size: u32,
    /// Average latency in nanoseconds.
    delay_ns: u64,
}

impl WatchStats {
    /// Creates watch statistics.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::WatchStats;
    ///
    /// let stats = WatchStats::new(3, 120);
    /// assert_eq!(stats.delay_ns(), 120);
    /// ```
    ///
    /// # Notes
    ///
    /// - The result implements `Copy` and retains no borrows.
    /// - Ownership of the result transfers to the caller.
    /// - Concurrent reads are safe while access uses only shared references.
    pub fn new(queue_size: u32, delay_ns: u64) -> Self {
        Self {
            queue_size,
            delay_ns,
        }
    }

    /// Returns the event queue size.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::WatchStats;
    ///
    /// let stats = WatchStats::new(1, 20);
    /// assert_eq!(stats.queue_size(), 1);
    /// ```
    ///
    /// # Notes
    ///
    /// - The result implements `Copy` and retains no borrows.
    /// - Returns the queue size at the time of the call.
    /// - Concurrent calls through shared references are safe.
    pub fn queue_size(&self) -> u32 {
        self.queue_size
    }

    /// Returns the latency in nanoseconds.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::WatchStats;
    ///
    /// let stats = WatchStats::new(1, 20);
    /// assert_eq!(stats.delay_ns(), 20);
    /// ```
    ///
    /// # Notes
    ///
    /// - The result implements `Copy` and retains no borrows.
    /// - Returns the latency recorded at the time of the call.
    /// - Concurrent calls through shared references are safe.
    pub fn delay_ns(&self) -> u64 {
        self.delay_ns
    }
}

impl From<WatchMetricsSnapshot> for WatchStats {
    fn from(value: WatchMetricsSnapshot) -> Self {
        WatchStats {
            queue_size: value.queue_size,
            delay_ns: value.delay_ns,
        }
    }
}
