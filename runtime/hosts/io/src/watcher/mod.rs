//! Filesystem watching for the runtime.
//!
//! Uses the platform-specific `notify` backend and forwards events to Reml's I/O contexts
//! and audit logs. Start a watch with [`watch()`] or [`watch_with_limits()`]
//! and share its [`WatcherHandle`] where needed.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

use glob::Pattern;
use notify::event::EventKind;
use notify::{
    Config as NotifyConfig, Event, PollWatcher, RecommendedWatcher, RecursiveMode, Watcher as _,
};

use super::{
    adapters::{
        WatcherAdapter, CAP_FS_WATCH_NATIVE, CAP_FS_WATCH_RECURSIVE, CAP_WATCH_RESOURCE_LIMITS,
    },
    effects::{
        record_async_io_operation, record_watch_metrics, take_io_effects_snapshot,
        take_watch_metrics_snapshot, WatchMetricsSnapshot,
    },
    watcher_audit::{WatcherAuditSnapshot, WatcherEventRecorder},
    IoContext, IoError, IoErrorKind, IoResult,
};

mod queue;
use queue::RateLimiter;
pub(crate) use queue::WatchQueue;

const DEFAULT_QUEUE_CAPACITY: usize = 1024;

/// Owns the watcher that reports filesystem events.
///
/// Runs the watch on an internal thread and reports incoming events through the callback.
/// Dropping the watcher closes it automatically. Use [`Watcher::close`] to close it explicitly.
///
/// # Examples
///
/// ```no_run
/// use std::fs;
/// use reml_runtime::io::{watch, WatchEvent};
///
/// let dir = std::env::temp_dir().join("reml_watch_example");
/// let _ = fs::create_dir_all(&dir);
/// let watcher = watch([dir], |event: WatchEvent| {
///     let _path = event.path();
/// })
/// .expect("watch start");
/// drop(watcher);
/// ```
///
/// # Errors
///
/// [`Watcher::close`] may return an error from the internal thread.
///
/// # Notes
///
/// - The watch thread invokes the callback synchronously.
/// - Closing on drop is best effort.
#[derive(Debug)]
pub struct Watcher {
    handle: WatcherHandle,
}

impl Watcher {
    fn new(state: Arc<WatcherState>) -> Self {
        Self {
            handle: WatcherHandle { state },
        }
    }

    /// Stops the watch.
    ///
    /// # Errors
    ///
    /// Returns `Err` if the internal thread exits abnormally or
    /// a watch backend error is detected.
    pub fn close(self) -> IoResult<()> {
        self.handle.close()
    }

    /// Gets a shared watcher handle.
    ///
    /// Use the handle to control the same watch from multiple places.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use std::fs;
    /// use reml_runtime::io::{watch, WatchEvent};
    ///
    /// let dir = std::env::temp_dir().join("reml_watch_handle_method");
    /// let _ = fs::create_dir_all(&dir);
    /// let watcher = watch([dir], |_: WatchEvent| {}).expect("watch start");
    /// let _handle = watcher.handle();
    /// ```
    pub fn handle(&self) -> WatcherHandle {
        self.handle.clone()
    }

    /// 新規通知と待機中の配送を停止する。実行中のコールバックは完了まで進む。
    pub fn request_stop(&self) {
        self.handle.request_stop();
    }

    /// Returns a snapshot of collected watch events.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use std::fs;
    /// use reml_runtime::io::{watch, WatchEvent};
    ///
    /// let dir = std::env::temp_dir().join("reml_watch_audit");
    /// let _ = fs::create_dir_all(&dir);
    /// let watcher = watch([dir], |_: WatchEvent| {}).expect("watch start");
    /// let _snapshot = watcher.audit_snapshot();
    /// drop(watcher);
    /// ```
    pub fn audit_snapshot(&self) -> WatcherAuditSnapshot {
        self.handle.audit_snapshot()
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        let _ = self.handle.close();
    }
}

/// Cloneable reference to a watcher.
///
/// Allows components that do not own the `Watcher` to stop it or retrieve audit data.
///
/// # Examples
///
/// ```no_run
/// use std::fs;
/// use reml_runtime::io::{watch, WatchEvent};
///
/// let dir = std::env::temp_dir().join("reml_watch_handle");
/// let _ = fs::create_dir_all(&dir);
/// let watcher = watch([dir], |_: WatchEvent| {}).expect("watch start");
/// let handle = watcher.handle();
/// let _snapshot = handle.audit_snapshot();
/// handle.close().expect("close");
/// ```
///
/// # Errors
///
/// [`WatcherHandle::close`] may return an error from the internal thread.
///
/// # Notes
///
/// - Cloned handles share the same watch.
#[derive(Debug, Clone)]
pub struct WatcherHandle {
    state: Arc<WatcherState>,
}

impl WatcherHandle {
    /// Stops the watch.
    ///
    /// # Errors
    ///
    /// Returns `Err` if the internal thread exits abnormally or
    /// a watch backend error is detected.
    pub fn close(&self) -> IoResult<()> {
        self.state.close()
    }

    /// 完了待ちをせずに停止を要求する。コールバックの内側からも呼び出せる。
    pub fn request_stop(&self) {
        self.state.queue.request_stop();
    }

    /// Returns a snapshot of collected watch events.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use std::fs;
    /// use reml_runtime::io::{watch, WatchEvent};
    ///
    /// let dir = std::env::temp_dir().join("reml_watch_handle_audit");
    /// let _ = fs::create_dir_all(&dir);
    /// let watcher = watch([dir], |_: WatchEvent| {}).expect("watch start");
    /// let snapshot = watcher.handle().audit_snapshot();
    /// let _ = snapshot;
    /// drop(watcher);
    /// ```
    pub fn audit_snapshot(&self) -> WatcherAuditSnapshot {
        self.state.audit_snapshot()
    }
}

/// Filesystem watch event.
///
/// Classified as a creation, modification, or removal based on the source notification.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::io::WatchEvent;
///
/// fn handle(event: WatchEvent) {
///     let _kind = event.kind();
///     let _path = event.path();
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchEvent {
    /// A watched item was created.
    Created(PathBuf),
    /// A watched item was modified.
    Modified(PathBuf),
    /// A watched item was removed.
    Deleted(PathBuf),
    /// 取りこぼしがあった監視ルート。範囲が不明ならすべての監視ルート。
    RescanRequired(Vec<PathBuf>),
}

impl WatchEvent {
    /// 通常通知の対象、または再走査対象の最初のルートを返す。
    ///
    /// # Examples
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use reml_runtime::io::WatchEvent;
    ///
    /// let event = WatchEvent::Created(PathBuf::from("example.txt"));
    /// let _path = event.path();
    /// ```
    pub fn path(&self) -> &Path {
        self.paths().first().map_or(Path::new(""), PathBuf::as_path)
    }

    /// 通常通知の対象、または再走査が必要な監視ルートの一覧。
    pub fn paths(&self) -> &[PathBuf] {
        match self {
            Self::Created(path) | Self::Modified(path) | Self::Deleted(path) => {
                std::slice::from_ref(path)
            }
            Self::RescanRequired(paths) => paths,
        }
    }

    /// Returns the event kind as a string.
    ///
    /// The values are `created`, `modified`, `deleted`, and `rescan_required`.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use reml_runtime::io::WatchEvent;
    ///
    /// let event = WatchEvent::Modified(PathBuf::from("example.txt"));
    /// assert_eq!(event.kind(), "modified");
    /// ```
    pub fn kind(&self) -> &'static str {
        match self {
            WatchEvent::Created(_) => "created",
            WatchEvent::Modified(_) => "modified",
            WatchEvent::Deleted(_) => "deleted",
            WatchEvent::RescanRequired(_) => "rescan_required",
        }
    }
}

/// Limits for watcher resource use.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::io::WatchLimits;
///
/// let mut limits = WatchLimits::default();
/// limits.max_events_per_second = Some(120);
/// limits.max_depth = Some(3);
/// limits.exclude_patterns.push("**/target/**".to_string());
/// ```
///
/// # Notes
///
/// - `exclude_patterns` uses glob syntax.
#[derive(Debug, Clone)]
pub struct WatchLimits {
    /// Maximum notifications per second. `None` is unlimited.
    pub max_events_per_second: Option<u32>,
    /// Maximum watch depth. `None` is unlimited.
    pub max_depth: Option<u8>,
    /// Glob patterns for excluded paths.
    pub exclude_patterns: Vec<String>,
    /// Capacity of the event queue from the OS backend to the callback worker.
    pub event_queue_capacity: usize,
}

impl Default for WatchLimits {
    fn default() -> Self {
        Self {
            max_events_per_second: None,
            max_depth: None,
            exclude_patterns: Vec::new(),
            event_queue_capacity: DEFAULT_QUEUE_CAPACITY,
        }
    }
}

impl WatchLimits {
    /// Disables watch limits.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::WatchLimits;
    ///
    /// let limits = WatchLimits::without_limits();
    /// assert!(!limits.uses_resource_limits());
    /// ```
    pub fn without_limits() -> Self {
        Self::default()
    }

    /// Returns whether any limit is enabled.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::WatchLimits;
    ///
    /// let limits = WatchLimits::default();
    /// assert!(!limits.uses_resource_limits());
    /// ```
    pub fn uses_resource_limits(&self) -> bool {
        self.max_events_per_second.is_some()
            || self.max_depth.is_some()
            || !self.exclude_patterns.is_empty()
            || self.event_queue_capacity != DEFAULT_QUEUE_CAPACITY
    }
}

/// Entry point for the `watch` API.
///
/// Watches the specified path and calls the callback when an event occurs.
///
/// # Examples
///
/// ```no_run
/// use std::fs;
/// use reml_runtime::io::{watch, WatchEvent};
///
/// let dir = std::env::temp_dir().join("reml_watch_root");
/// let _ = fs::create_dir_all(&dir);
/// let _watcher = watch([dir], |_: WatchEvent| {}).expect("watch start");
/// ```
///
/// # Errors
///
/// - Returns `Err` if the watched path does not exist.
/// - Returns `Err` if the backend fails to initialize.
///
/// # Notes
///
/// - Uses the platform-specific watch backend.
pub fn watch<I, P, F>(paths: I, callback: F) -> IoResult<Watcher>
where
    I: IntoIterator<Item = P>,
    P: AsRef<Path>,
    F: Fn(WatchEvent) + Send + Sync + 'static,
{
    watch_with_limits(paths, WatchLimits::default(), callback)
}

/// Starts a watch with resource limits.
///
/// `limits` configures depth, event frequency, and exclusion patterns.
///
/// # Examples
///
/// ```no_run
/// use std::fs;
/// use reml_runtime::io::{watch_with_limits, WatchEvent, WatchLimits};
///
/// let dir = std::env::temp_dir().join("reml_watch_limited");
/// let _ = fs::create_dir_all(&dir);
/// let mut limits = WatchLimits::default();
/// limits.max_depth = Some(1);
/// let _watcher = watch_with_limits([dir], limits, |_: WatchEvent| {}).expect("watch start");
/// ```
///
/// # Errors
///
/// - Returns `Err` if the watched path does not exist.
/// - Returns `Err` if an exclusion pattern is not a valid glob.
/// - Returns `Err` if the backend fails to initialize.
///
/// # Notes
///
/// - Set `REML_WATCHER_BACKEND=poll` to use the polling backend.
/// - Stores the normalized watched path for comparisons.
pub fn watch_with_limits<I, P, F>(paths: I, limits: WatchLimits, callback: F) -> IoResult<Watcher>
where
    I: IntoIterator<Item = P>,
    P: AsRef<Path>,
    F: Fn(WatchEvent) + Send + Sync + 'static,
{
    let mut delivery = prepare_watch(paths, limits)?;
    let state = Arc::new(WatcherState {
        queue: delivery.queue(),
        worker: OnceLock::new(),
        join: Mutex::new(JoinState::default()),
        audit: delivery.audit.clone(),
    });
    let worker_state = Arc::clone(&state);
    let handle = thread::Builder::new()
        .name("std-io-watcher".into())
        .spawn(move || {
            let _ = worker_state.worker.set(thread::current().id());
            while let Ok(Some(event)) = delivery.next(None) {
                callback(event);
            }
        })
        .map_err(|err| {
            IoError::new(
                IoErrorKind::OutOfMemory,
                format!("failed to spawn watcher thread: {err}"),
            )
        })?;
    state.join.lock().unwrap().handle = Some(handle);
    Ok(Watcher::new(state))
}

pub(crate) fn prepare_watch<I, P>(paths: I, limits: WatchLimits) -> IoResult<WatchDelivery>
where
    I: IntoIterator<Item = P>,
    P: AsRef<Path>,
{
    if limits.event_queue_capacity == 0 || limits.max_events_per_second == Some(0) {
        return Err(invalid_input_error("watch limits must be positive", None));
    }
    let resolved_paths: Vec<PathBuf> = paths
        .into_iter()
        .map(|p| {
            let path = p.as_ref();
            fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
        })
        .collect();
    if resolved_paths.is_empty() {
        return Err(invalid_input_error(
            "watch requires at least one path",
            None,
        ));
    }
    for path in &resolved_paths {
        if !path.exists() {
            return Err(invalid_input_error(
                "watch path does not exist",
                Some(path.clone()),
            ));
        }
    }

    let adapter = WatcherAdapter::global();
    let mut capability_ctx = watch_context("watch", None, CAP_FS_WATCH_NATIVE);
    adapter
        .ensure_native_capability()
        .map_err(|err| err.with_context(capability_ctx.clone()))?;
    ensure_watcher_feature(WatchFeature::FsChange, &capability_ctx)?;

    if requires_recursive(&limits) {
        capability_ctx = capability_ctx.with_capability(CAP_FS_WATCH_RECURSIVE);
        adapter
            .ensure_recursive_capability()
            .map_err(|err| err.with_context(capability_ctx.clone()))?;
        ensure_watcher_feature(WatchFeature::Recursive, &capability_ctx)?;
    }

    if limits.uses_resource_limits() {
        let resource_ctx = watch_context("watch.limits", None, CAP_WATCH_RESOURCE_LIMITS);
        adapter
            .ensure_resource_limit_capability()
            .map_err(|err| err.with_context(resource_ctx.clone()))?;
        ensure_watcher_feature(WatchFeature::ResourceLimits, &resource_ctx)?;
    }

    record_async_io_operation();
    let mut base_context = watch_context("watch", None, CAP_FS_WATCH_NATIVE);
    base_context.set_effects(take_io_effects_snapshot());
    base_context.set_watch_stats_from_metrics(take_watch_metrics_snapshot());

    let exclude =
        build_exclude_set(&limits).map_err(|err| err.with_context(base_context.clone()))?;

    let config = Arc::new(WatchRuntimeConfig {
        comparison_paths: resolved_paths.clone(),
        limits: limits.clone(),
        exclude,
    });
    let queue = Arc::new(WatchQueue::new(
        resolved_paths.clone(),
        limits.event_queue_capacity,
    ));
    let event_handler = {
        let queue = Arc::clone(&queue);
        let config = Arc::clone(&config);
        let context = base_context.clone();
        move |result| receive_provider_event(&queue, &config, &context, result)
    };
    let mut watcher: Box<dyn notify::Watcher + Send> = if std::env::var("REML_WATCHER_BACKEND")
        .is_ok_and(|value| value.eq_ignore_ascii_case("poll"))
    {
        Box::new(
            PollWatcher::new(
                event_handler,
                NotifyConfig::default().with_poll_interval(Duration::from_millis(100)),
            )
            .map_err(|err| {
                notify_to_io_error(err, None, base_context.clone(), WatchMetricsSnapshot::EMPTY)
            })?,
        )
    } else {
        Box::new(
            RecommendedWatcher::new(event_handler, NotifyConfig::default()).map_err(|err| {
                notify_to_io_error(err, None, base_context.clone(), WatchMetricsSnapshot::EMPTY)
            })?,
        )
    };

    let mode = recursive_mode(&limits);
    for path in &resolved_paths {
        watcher.watch(path, mode).map_err(|err| {
            notify_to_io_error(
                err,
                Some(path),
                base_context.clone(),
                WatchMetricsSnapshot::EMPTY,
            )
        })?;
    }

    Ok(WatchDelivery {
        queue,
        rate: RateLimiter::new(limits.max_events_per_second),
        audit: WatcherEventRecorder::new(resolved_paths),
        _backend: watcher,
    })
}

/// Explicitly closes a `Watcher`.
///
/// # Examples
///
/// ```no_run
/// use std::fs;
/// use reml_runtime::io::{close_watcher, watch, WatchEvent};
///
/// let dir = std::env::temp_dir().join("reml_watch_close");
/// let _ = fs::create_dir_all(&dir);
/// let watcher = watch([dir], |_: WatchEvent| {}).expect("watch start");
/// close_watcher(watcher).expect("close");
/// ```
///
/// # Errors
///
/// Returns `Err` if the internal thread exits abnormally or
/// a watch backend error is detected.
pub fn close_watcher(watcher: Watcher) -> IoResult<()> {
    watcher.close()
}

fn receive_provider_event(
    queue: &WatchQueue,
    config: &WatchRuntimeConfig,
    context: &IoContext,
    result: notify::Result<Event>,
) {
    let now = Instant::now();
    match result {
        Ok(event) if event.need_rescan() => queue.provider_rescan(&event.paths, now),
        Ok(event) => {
            for path in event.paths {
                if config.is_allowed(&path) {
                    if let Some(event) = WatchEvent::from_kind(event.kind, path) {
                        queue.push(event, now);
                    }
                }
            }
        }
        Err(error) => queue.stop(Some(notify_to_io_error(
            error,
            None,
            context.clone(),
            WatchMetricsSnapshot::EMPTY,
        ))),
    }
}

impl WatchEvent {
    fn from_kind(kind: EventKind, path: PathBuf) -> Option<Self> {
        match kind {
            EventKind::Create(_) => Some(Self::Created(path)),
            EventKind::Modify(_) | EventKind::Any => Some(Self::Modified(path)),
            EventKind::Remove(_) => Some(Self::Deleted(path)),
            EventKind::Access(_) | EventKind::Other => None,
        }
    }
}

pub(crate) struct WatchDelivery {
    queue: Arc<WatchQueue>,
    rate: RateLimiter,
    audit: WatcherEventRecorder,
    _backend: Box<dyn notify::Watcher + Send>,
}

impl WatchDelivery {
    pub(crate) fn queue(&self) -> Arc<WatchQueue> {
        Arc::clone(&self.queue)
    }

    pub(crate) fn next(&mut self, timeout: Option<Duration>) -> IoResult<Option<WatchEvent>> {
        let Some(ready) = self.queue.take(&mut self.rate, timeout)? else {
            return Ok(None);
        };
        let delay_ns = duration_since(ready.started, Instant::now());
        record_async_io_operation();
        record_watch_metrics(ready.queue_size, delay_ns);
        let _ = take_watch_metrics_snapshot();
        self.audit.record_event(
            &ready.event,
            ready.queue_size.min(u32::MAX as usize) as u32,
            delay_ns,
        );
        Ok(Some(ready.event))
    }
}

#[derive(Debug)]
struct WatcherState {
    queue: Arc<WatchQueue>,
    worker: OnceLock<ThreadId>,
    join: Mutex<JoinState>,
    audit: WatcherEventRecorder,
}

#[derive(Debug, Default)]
struct JoinState {
    handle: Option<thread::JoinHandle<()>>,
    error: Option<IoError>,
}

impl WatcherState {
    fn close(&self) -> IoResult<()> {
        self.queue.request_stop();
        if self.worker.get() == Some(&thread::current().id()) {
            return Err(invalid_input_error(
                "a watcher callback can request stop but cannot wait for its own completion",
                None,
            ));
        }
        let mut join = self.join.lock().unwrap();
        if let Some(handle) = join.handle.take() {
            if handle.join().is_err() {
                join.error = Some(IoError::new(
                    IoErrorKind::UnexpectedEof,
                    "watcher thread panicked",
                ));
            }
        }
        join.error.clone().map_or_else(|| self.queue.result(), Err)
    }

    fn audit_snapshot(&self) -> WatcherAuditSnapshot {
        self.audit.snapshot()
    }
}

/// Path matching and filtering settings for the watcher.
struct WatchRuntimeConfig {
    comparison_paths: Vec<PathBuf>,
    limits: WatchLimits,
    exclude: Option<Vec<Pattern>>,
}

impl WatchRuntimeConfig {
    /// Checks whether the path is allowed by the watch filters.
    fn is_allowed(&self, path: &Path) -> bool {
        self.within_depth(path) && !self.matches_exclude(path)
    }

    /// Checks whether the path is within the watch depth limit.
    fn within_depth(&self, path: &Path) -> bool {
        let candidate = normalize_event_path(path);
        match self.limits.max_depth {
            None => true,
            Some(limit) => self.comparison_paths.iter().any(|base| {
                if base == &candidate {
                    return true;
                }
                candidate
                    .strip_prefix(base)
                    .ok()
                    .map(|relative| relative.components().count() <= limit as usize)
                    .unwrap_or(false)
            }),
        }
    }

    /// Checks whether the path matches an exclusion pattern.
    fn matches_exclude(&self, path: &Path) -> bool {
        self.exclude
            .as_ref()
            .map(|patterns| patterns.iter().any(|pattern| pattern.matches_path(path)))
            .unwrap_or(false)
    }
}

/// Normalizes an event path for comparison with the watched paths.
fn normalize_event_path(path: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(path) {
        return canonical;
    }
    if let Some(parent) = path.parent() {
        if let Ok(canonical_parent) = fs::canonicalize(parent) {
            if let Some(name) = path.file_name() {
                return canonical_parent.join(name);
            }
        }
    }
    path.to_path_buf()
}

/// Checks whether recursive watching is required.
fn requires_recursive(limits: &WatchLimits) -> bool {
    match limits.max_depth {
        None => true,
        Some(depth) => depth > 0,
    }
}

/// Selects the `notify` recursion mode.
fn recursive_mode(limits: &WatchLimits) -> RecursiveMode {
    if requires_recursive(limits) {
        RecursiveMode::Recursive
    } else {
        RecursiveMode::NonRecursive
    }
}

/// Compiles the exclusion patterns as globs.
fn build_exclude_set(limits: &WatchLimits) -> IoResult<Option<Vec<Pattern>>> {
    if limits.exclude_patterns.is_empty() {
        return Ok(None);
    }
    let mut patterns = Vec::with_capacity(limits.exclude_patterns.len());
    for pattern in &limits.exclude_patterns {
        let compiled = Pattern::new(pattern).map_err(|err| {
            invalid_input_error(
                format!("invalid watch exclude pattern `{pattern}`: {err}"),
                None,
            )
        })?;
        patterns.push(compiled);
    }
    Ok(Some(patterns))
}

/// Builds the watch operation's I/O context.
fn watch_context(
    operation: &'static str,
    path: Option<PathBuf>,
    capability: &'static str,
) -> IoContext {
    let mut context = IoContext::new(operation).with_capability(capability);
    if let Some(path_buf) = path {
        context = context.with_path(path_buf);
    }
    context
}

/// Converts a `notify` error to an `IoError`.
fn notify_to_io_error(
    err: notify::Error,
    path: Option<&Path>,
    mut context: IoContext,
    metrics: WatchMetricsSnapshot,
) -> IoError {
    context.set_watch_stats_from_metrics(metrics);
    let mut error = IoError::new(IoErrorKind::InvalidInput, err.to_string());
    if let Some(path) = path {
        error = error.with_path(path.to_path_buf());
    }
    error.with_context(context)
}

/// Builds an `IoError` for invalid input.
fn invalid_input_error(message: impl Into<String>, path: Option<PathBuf>) -> IoError {
    let mut error = IoError::new(IoErrorKind::InvalidInput, message);
    if let Some(path_buf) = path {
        error = error.with_path(path_buf);
    }
    error
}

/// Computes the elapsed time in nanoseconds between `Instant` values.
fn duration_since(instant: Instant, now: Instant) -> u64 {
    now.checked_duration_since(instant)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or_default()
}

/// Internal identifier for a subset of watcher functionality.
#[derive(Clone, Copy, Debug)]
enum WatchFeature {
    FsChange,
    Recursive,
    ResourceLimits,
}

impl WatchFeature {
    /// Returns the identifier used in diagnostics.
    fn id(&self) -> &'static str {
        match self {
            WatchFeature::FsChange => "watcher.fschange",
            WatchFeature::Recursive => "watcher.recursive",
            WatchFeature::ResourceLimits => "watcher.resource_limits",
        }
    }

    /// Checks availability on the current platform.
    fn is_supported(&self) -> bool {
        cfg!(any(
            target_os = "linux",
            target_os = "macos",
            target_os = "windows"
        ))
    }
}

/// Verifies support on the current platform.
fn ensure_watcher_feature(feature: WatchFeature, context: &IoContext) -> IoResult<()> {
    if feature.is_supported() {
        Ok(())
    } else {
        Err(unsupported_platform_error(feature, context.clone()))
    }
}

/// Builds an unsupported platform error.
fn unsupported_platform_error(feature: WatchFeature, context: IoContext) -> IoError {
    let platform = std::env::consts::OS;
    IoError::new(
        IoErrorKind::UnsupportedPlatform,
        format!(
            "watcher feature `{}` is not available on platform `{platform}`",
            feature.id()
        ),
    )
    .with_context(context)
    .with_platform(platform)
    .with_feature(feature.id())
}
