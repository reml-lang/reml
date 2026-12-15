//! Audit metadata for filesystem watch events.
//!
//! Records events in a ring buffer and provides JSON snapshots
//! that can be inserted into `AuditEnvelope.metadata`.

use serde_json::{Map as JsonMap, Number, Value};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use super::WatchEvent;

/// Maximum number of events kept in the audit ring buffer.
const DEFAULT_EVENT_CAPACITY: usize = 64;

/// Collects watch events for audit snapshots.
///
/// Maintains the total number of observed events and a ring buffer of recent events.
///
/// # Examples
///
/// ```
/// use std::path::PathBuf;
/// use reml_runtime::io::WatchEvent;
/// use reml_runtime::io::WatcherEventRecorder;
///
/// let recorder = WatcherEventRecorder::new(vec![PathBuf::from("example")]);
/// let event = WatchEvent::Created(PathBuf::from("example/file.txt"));
/// recorder.record_event(&event, 1, 0);
/// let _snapshot = recorder.snapshot();
/// ```
///
/// # Notes
///
/// - The recorder owns the recorded events.
/// - Clones watch event values at the time of recording.
/// - A `Mutex` synchronizes updates through shared references.
#[derive(Debug, Clone)]
pub struct WatcherEventRecorder {
    inner: Arc<WatcherEventRecorderInner>,
}

impl WatcherEventRecorder {
    /// Creates a watch event recorder.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use reml_runtime::io::WatcherEventRecorder;
    ///
    /// let recorder = WatcherEventRecorder::new(vec![PathBuf::from("root")]);
    /// let _ = recorder;
    /// ```
    pub fn new(base_paths: Vec<PathBuf>) -> Self {
        Self {
            inner: Arc::new(WatcherEventRecorderInner {
                base_paths,
                state: Mutex::new(WatcherEventRecorderState::default()),
                capacity: DEFAULT_EVENT_CAPACITY,
            }),
        }
    }

    /// Records a watch event.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use reml_runtime::io::WatchEvent;
    /// use reml_runtime::io::WatcherEventRecorder;
    ///
    /// let recorder = WatcherEventRecorder::new(vec![PathBuf::from("root")]);
    /// let event = WatchEvent::Modified(PathBuf::from("root/file.txt"));
    /// recorder.record_event(&event, 2, 10);
    /// ```
    pub fn record_event(&self, event: &WatchEvent, queue_size: u32, delay_ns: u64) {
        let mut state = self
            .inner
            .state
            .lock()
            .expect("watcher audit state mutex poisoned");
        state.total_events = state.total_events.saturating_add(1);
        state
            .events
            .push_back(WatcherAuditEvent::new(event.clone(), queue_size, delay_ns));
        while state.events.len() > self.inner.capacity {
            state.events.pop_front();
        }
    }

    /// Returns a snapshot of the current watch events.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use reml_runtime::io::WatcherEventRecorder;
    ///
    /// let recorder = WatcherEventRecorder::new(vec![PathBuf::from("root")]);
    /// let snapshot = recorder.snapshot();
    /// let _ = snapshot;
    /// ```
    pub fn snapshot(&self) -> WatcherAuditSnapshot {
        let state = self
            .inner
            .state
            .lock()
            .expect("watcher audit state mutex poisoned");
        WatcherAuditSnapshot {
            base_paths: self.inner.base_paths.clone(),
            total_events: state.total_events,
            recent_events: state.events.iter().cloned().collect(),
        }
    }
}

/// Shared state of the audit event recorder.
#[derive(Debug)]
struct WatcherEventRecorderInner {
    /// Root paths being watched.
    base_paths: Vec<PathBuf>,
    /// Watch event totals and recent events.
    state: Mutex<WatcherEventRecorderState>,
    /// Maximum number of recent events to retain.
    capacity: usize,
}

/// Accumulated watch event information.
#[derive(Debug, Default)]
struct WatcherEventRecorderState {
    /// Total events observed.
    total_events: u64,
    /// Recent watch events.
    events: VecDeque<WatcherAuditEvent>,
}

/// Audit snapshot suitable for insertion into `AuditEnvelope.metadata`.
///
/// Holds watched paths, event totals, and recent events.
///
/// # Examples
///
/// ```
/// use std::path::PathBuf;
/// use reml_runtime::io::WatcherAuditSnapshot;
///
/// let snapshot = WatcherAuditSnapshot {
///     base_paths: vec![PathBuf::from("root")],
///     total_events: 0,
///     recent_events: Vec::new(),
/// };
/// assert!(snapshot.is_empty());
/// ```
///
/// # Notes
///
/// - The caller owns the returned fields.
/// - Watched paths are copied into owned `PathBuf` values.
/// - The snapshot holds no mutable references and supports concurrent shared reads.
#[derive(Debug, Clone)]
pub struct WatcherAuditSnapshot {
    /// Root paths being watched.
    pub base_paths: Vec<PathBuf>,
    /// Total events observed.
    pub total_events: u64,
    /// Recent watch events.
    pub recent_events: Vec<WatcherAuditEvent>,
}

impl WatcherAuditSnapshot {
    /// Checks whether the snapshot contains no events.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use reml_runtime::io::WatcherAuditSnapshot;
    ///
    /// let snapshot = WatcherAuditSnapshot {
    ///     base_paths: vec![PathBuf::from("root")],
    ///     total_events: 0,
    ///     recent_events: Vec::new(),
    /// };
    /// assert!(snapshot.is_empty());
    /// ```
    pub fn is_empty(&self) -> bool {
        self.total_events == 0
    }

    /// Converts the snapshot to audit metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use reml_runtime::io::WatcherAuditSnapshot;
    ///
    /// let snapshot = WatcherAuditSnapshot {
    ///     base_paths: vec![PathBuf::from("root")],
    ///     total_events: 0,
    ///     recent_events: Vec::new(),
    /// };
    /// let metadata = snapshot.into_metadata();
    /// assert!(metadata.contains_key("io.watch.events_total"));
    /// ```
    pub fn into_metadata(self) -> JsonMap<String, Value> {
        let mut metadata = JsonMap::new();
        let paths: Vec<Value> = self
            .base_paths
            .iter()
            .map(|path| Value::String(path_to_string(path)))
            .collect();
        metadata.insert("io.watch.paths".into(), Value::Array(paths));
        metadata.insert(
            "io.watch.events_total".into(),
            Value::Number(Number::from(self.total_events)),
        );
        let events: Vec<Value> = self
            .recent_events
            .into_iter()
            .map(WatcherAuditEvent::into_value)
            .collect();
        metadata.insert("io.watch.events".into(), Value::Array(events));
        metadata
    }
}

/// Holds one filesystem watch event for auditing.
///
/// Stores the `WatchEvent`, queue information, and recording time.
///
/// # Examples
///
/// ```no_run
/// use std::fs;
/// use reml_runtime::io::{watch, WatchEvent};
/// use reml_runtime::io::WatcherAuditEvent;
///
/// let dir = std::env::temp_dir().join("reml_watch_audit_event");
/// let _ = fs::create_dir_all(&dir);
/// let watcher = watch([dir], |_: WatchEvent| {}).expect("watch start");
/// let snapshot = watcher.audit_snapshot();
/// let _events: Vec<WatcherAuditEvent> = snapshot.recent_events;
/// drop(watcher);
/// ```
///
/// # Notes
///
/// - Clones the `WatchEvent` when the record is created.
/// - Captures the time at recording.
/// - Access through shared references is thread-safe because all internal state can be shared.
#[derive(Debug, Clone)]
pub struct WatcherAuditEvent {
    /// Watch event.
    event: WatchEvent,
    /// Watch queue size at recording.
    queue_size: u32,
    /// Delay from event occurrence to recording in nanoseconds.
    delay_ns: u64,
    /// Unix epoch seconds at recording.
    timestamp_seconds: u64,
    /// Nanoseconds component of the recording time.
    timestamp_nanos: u32,
}

impl WatcherAuditEvent {
    /// Captures a watch event for auditing and attaches timing information.
    fn new(event: WatchEvent, queue_size: u32, delay_ns: u64) -> Self {
        let (seconds, nanos) = current_timestamp();
        Self {
            event,
            queue_size,
            delay_ns,
            timestamp_seconds: seconds,
            timestamp_nanos: nanos,
        }
    }

    /// Converts the audit event to a JSON-compatible value.
    fn into_value(self) -> Value {
        let mut map = JsonMap::new();
        map.insert("kind".into(), Value::String(self.event.kind().to_string()));
        map.insert(
            "path".into(),
            Value::String(path_to_string(self.event.path())),
        );
        if let WatchEvent::RescanRequired(paths) = &self.event {
            map.insert(
                "paths".into(),
                Value::Array(
                    paths
                        .iter()
                        .map(|path| Value::String(path_to_string(path)))
                        .collect(),
                ),
            );
        }
        map.insert(
            "queue_size".into(),
            Value::Number(Number::from(self.queue_size as u64)),
        );
        map.insert(
            "delay_ns".into(),
            Value::Number(Number::from(self.delay_ns)),
        );
        let mut timestamp = JsonMap::new();
        timestamp.insert(
            "seconds".into(),
            Value::Number(Number::from(self.timestamp_seconds)),
        );
        timestamp.insert(
            "nanos".into(),
            Value::Number(Number::from(self.timestamp_nanos as u64)),
        );
        map.insert("timestamp".into(), Value::Object(timestamp));
        Value::Object(map)
    }
}

/// Returns the current time as Unix epoch seconds and nanoseconds.
fn current_timestamp() -> (u64, u32) {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => (duration.as_secs(), duration.subsec_nanos()),
        Err(_) => (0, 0),
    }
}

/// Converts a path to audit display text.
fn path_to_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
