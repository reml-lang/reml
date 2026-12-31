//! Internal entry point for the minimal `std.concurrency.*` facades.
//!
//! This module connects the `std.concurrency.task`, `std.concurrency.stream`, and
//! `std.concurrency.actor` APIs with `std.system.runtime`.
//! The specification defines separate task, stream, actor, and sync modules.
//! The runtime currently groups the task scope, actor, timeout, and retry primitives here.
//! Scheduler implementation and task bookkeeping stay internal, while this module
//! provides the shared entry point for the public facades.

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Map as JsonMap, Value as JsonValue};

use super::task_scope;
use reml_runtime_core::backoff;
use crate::dsl::actor::{Actor, ActorDefinition, ActorErrorKind, MailboxBridge};
use crate::runtime::async_bridge::ActorSystem;

/// Error kinds shared by the `std.concurrency.task` APIs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum AsyncErrorKind {
    /// Task body evaluation failed.
    TaskFailure = 0,
    /// The operation was cancelled.
    Cancelled = 1,
    /// The operation timed out.
    Timeout = 2,
    /// The runtime is unavailable.
    RuntimeUnavailable = 3,
    /// A configuration value is invalid.
    InvalidConfiguration = 4,
    /// Codec conversion failed.
    CodecFailure = 5,
    /// A stream violated its capacity or demand contract.
    Backpressure = 6,
    /// The open channel was empty when polled.
    ChannelEmpty = 7,
    /// The channel is closed.
    ChannelClosed = 8,
    /// The channel handle state is invalid.
    InvalidChannelState = 9,
    /// The actor has stopped.
    ActorStopped = 10,
    /// The task handle state is invalid.
    InvalidTaskState = 11,
    /// The stream handle is invalid or closed.
    InvalidStreamState = 12,
    /// A resource limit was exceeded.
    ResourceLimitExceeded = 13,
    /// Cleanup did not complete.
    CleanupIncomplete = 14,
}

/// Error sources shared by the `std.concurrency.task` APIs.
#[derive(Debug, Clone, PartialEq, Eq)]
#[repr(u32)]
pub enum AsyncErrorOrigin {
    /// Task execution.
    Task = 0,
    /// Channel operation.
    Channel = 1,
    /// Actor operation.
    Actor = 2,
    /// Scheduler execution.
    Scheduler = 3,
    /// Timer operation.
    Timer = 4,
    /// Capability validation.
    Capability(String) = 5,
    /// FFI boundary.
    Ffi = 6,
    /// Configuration loading or validation.
    Config = 7,
    /// External cause.
    External(String) = 8,
}

/// Runtime source location with the same start and end offsets as public `Span`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AsyncErrorSpan {
    /// Start byte offset.
    pub start: usize,
    /// End byte offset.
    pub end: usize,
}

/// Cause link owned by `AsyncError.cause`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AsyncErrorLink {
    /// Cause kind.
    pub kind: AsyncErrorKind,
    /// Cause message.
    pub message: String,
    /// Cause provider.
    pub origin: AsyncErrorOrigin,
    /// Cause location.
    pub span: Option<AsyncErrorSpan>,
    /// Cause-specific metadata.
    pub metadata: JsonMap<String, JsonValue>,
}

/// Public five-field representation of `std.concurrency.task.AsyncError`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AsyncError {
    /// Error kind.
    pub kind: AsyncErrorKind,
    /// Message.
    pub message: String,
    /// Error location.
    pub span: Option<AsyncErrorSpan>,
    /// Cause chain. Each entry independently owns its strings, location, and metadata.
    pub cause: Vec<AsyncErrorLink>,
    /// Provider-specific metadata.
    pub metadata: JsonMap<String, JsonValue>,
}

impl AsyncError {
    fn with_origin(
        kind: AsyncErrorKind,
        message: impl Into<String>,
        origin: AsyncErrorOrigin,
    ) -> Self {
        let mut metadata = JsonMap::new();
        metadata.insert("async.origin".into(), JsonValue::from(origin.label()));
        Self {
            kind,
            message: message.into(),
            span: None,
            cause: Vec::new(),
            metadata,
        }
    }

    fn timeout(limit: Duration, origin: impl Into<String>) -> Self {
        let origin = origin.into();
        let mut error = Self::with_origin(
            AsyncErrorKind::Timeout,
            "async timeout",
            AsyncErrorOrigin::Timer,
        );
        error.metadata.insert(
            "async.timeout.waited".into(),
            JsonValue::from(limit.as_millis() as u64),
        );
        error.metadata.insert(
            "async.timeout.limit".into(),
            JsonValue::from(limit.as_millis() as u64),
        );
        error
            .metadata
            .insert("async.timeout.origin".into(), JsonValue::from(origin));
        error
    }

    fn runtime_unavailable(message: impl Into<String>, origin: AsyncErrorOrigin) -> Self {
        Self::with_origin(AsyncErrorKind::RuntimeUnavailable, message, origin)
    }

    fn invalid_task_state(message: impl Into<String>) -> Self {
        Self::with_origin(
            AsyncErrorKind::InvalidTaskState,
            message,
            AsyncErrorOrigin::Task,
        )
    }

    fn invalid_configuration(message: impl Into<String>) -> Self {
        Self::with_origin(
            AsyncErrorKind::InvalidConfiguration,
            message,
            AsyncErrorOrigin::Config,
        )
    }

    fn backpressure(message: impl Into<String>) -> Self {
        Self::with_origin(
            AsyncErrorKind::Backpressure,
            message,
            AsyncErrorOrigin::External("stream".into()),
        )
    }

    fn invalid_stream_state(message: impl Into<String>) -> Self {
        Self::with_origin(
            AsyncErrorKind::InvalidStreamState,
            message,
            AsyncErrorOrigin::External("stream".into()),
        )
    }
}

impl AsyncErrorOrigin {
    /// Constructor tag fixed by the contract.
    pub const fn tag(&self) -> u32 {
        match self {
            Self::Task => 0,
            Self::Channel => 1,
            Self::Actor => 2,
            Self::Scheduler => 3,
            Self::Timer => 4,
            Self::Capability(_) => 5,
            Self::Ffi => 6,
            Self::Config => 7,
            Self::External(_) => 8,
        }
    }

    fn label(&self) -> String {
        match self {
            Self::Task => "task".into(),
            Self::Channel => "channel".into(),
            Self::Actor => "actor".into(),
            Self::Scheduler => "scheduler".into(),
            Self::Timer => "timer".into(),
            Self::Capability(name) => format!("capability:{name}"),
            Self::Ffi => "ffi".into(),
            Self::Config => "config".into(),
            Self::External(name) => format!("external:{name}"),
        }
    }
}

impl fmt::Display for AsyncError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for AsyncError {}

/// Cooperative cancellation token shared by a scope with its children.
#[derive(Clone, Debug)]
pub struct CancellationToken {
    cancelled: Arc<AtomicBool>,
    reason: Arc<Mutex<Option<String>>>,
}

impl CancellationToken {
    fn new() -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
            reason: Arc::new(Mutex::new(None)),
        }
    }

    /// Checks whether cancellation has been requested.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    /// Returns the cancellation reason.
    pub fn reason(&self) -> Option<String> {
        self.reason
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn cancel(&self, reason: Option<&str>) {
        *self
            .reason
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) =
            Some(reason.unwrap_or("task scope cancelled").to_string());
        self.cancelled.store(true, Ordering::Release);
    }
}

struct TaskState<T> {
    handle: Mutex<Option<thread::JoinHandle<Result<T, AsyncError>>>>,
    token: CancellationToken,
}

impl<T> TaskState<T> {
    fn join_result(&self) -> Result<T, AsyncError> {
        let handle = self
            .handle
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
            .ok_or_else(|| AsyncError::invalid_task_state("task was already joined"))?;
        handle
            .join()
            .map_err(|_| AsyncError::runtime_unavailable("task panicked", AsyncErrorOrigin::Task))?
    }
}

trait ScopedTaskControl: Send + Sync {
    fn is_finished(&self) -> bool;
    fn request_cancel(&self, reason: Option<&str>);
    fn join_discard(&self) -> Result<(), AsyncError>;
}

impl<T: Send + 'static> ScopedTaskControl for TaskState<T> {
    fn is_finished(&self) -> bool {
        self.handle
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .is_none_or(thread::JoinHandle::is_finished)
    }

    fn request_cancel(&self, reason: Option<&str>) {
        self.token.cancel(reason);
    }

    fn join_discard(&self) -> Result<(), AsyncError> {
        match self.join_result() {
            Ok(_) => Ok(()),
            Err(error) if error.kind == AsyncErrorKind::InvalidTaskState => Ok(()),
            Err(error) => Err(error),
        }
    }
}

/// Task handle for `std.concurrency.task`.
pub struct Task<T> {
    state: Arc<TaskState<T>>,
}

/// Policy for a full bounded stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamBackpressurePolicy {
    /// Blocks the producer while buffered items are delivered to the consumer.
    Block,
    /// Drops incoming items that exceed capacity.
    DropNewest,
    /// Drops the oldest item when capacity is exceeded.
    DropOldest,
}

/// Public `BackpressurePolicy`, independent of internal implementation names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum BackpressurePolicy {
    /// Drops an incoming item when capacity is exceeded.
    Drop = 0,
    /// Drops the oldest item when capacity is exceeded.
    DropOldest = 1,
    /// Blocks the producer.
    Block = 2,
}

/// Opaque strategy carrier. External construction awaits a provider implementation.
#[derive(Debug)]
pub struct AdaptiveStrategy {
    _private: (),
}

impl From<BackpressurePolicy> for StreamBackpressurePolicy {
    fn from(value: BackpressurePolicy) -> Self {
        match value {
            BackpressurePolicy::Drop => Self::DropNewest,
            BackpressurePolicy::DropOldest => Self::DropOldest,
            BackpressurePolicy::Block => Self::Block,
        }
    }
}

impl BackpressurePolicy {
    /// Constructor tag fixed by the contract.
    pub const fn tag(self) -> u32 {
        self as u32
    }
}

/// Public execution plan evaluation order.
#[derive(Debug, Clone, PartialEq, Eq)]
#[repr(u32)]
pub enum ExecutionStrategy {
    /// Evaluates nodes in declaration order.
    Serial = 0,
    /// Evaluates nodes in parallel. `None` uses the runtime's default limit.
    Parallel(Option<usize>) = 1,
    /// Publishes results progressively as a stream.
    Streaming = 2,
}

impl ExecutionStrategy {
    /// Constructor tag fixed by the contract.
    pub const fn tag(&self) -> u32 {
        match self {
            Self::Serial => 0,
            Self::Parallel(_) => 1,
            Self::Streaming => 2,
        }
    }
}

pub use reml_contracts::resource_limits::{
    CpuQuota, CpuQuotaNormalized, MemoryLimit, MemoryLimitResolved, ResourceLimitError,
    ResourceLimitSet,
};

/// Runtime-owned carrier used to check real payloads and shared lifetimes before wiring in the canonical provider.
#[derive(Debug)]
pub struct Future<T> {
    value: Arc<Mutex<Option<T>>>,
}

impl<T> Clone for Future<T> {
    fn clone(&self) -> Self {
        Self {
            value: Arc::clone(&self.value),
        }
    }
}

impl<T> Future<T> {
    /// Creates a carrier that owns a provider's completed value.
    pub fn ready(value: T) -> Self {
        Self {
            value: Arc::new(Mutex::new(Some(value))),
        }
    }

    /// Takes the completed value once.
    pub fn take_ready(&self) -> Option<T> {
        self.value
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
    }

    /// Number of shared owners for lifecycle tests.
    pub fn owner_count(&self) -> usize {
        Arc::strong_count(&self.value)
    }
}

/// Bounded stream result observed by a single demand request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamBatch<T> {
    /// Items emitted in response to demand.
    items: Vec<T>,
    /// Items dropped by policy through this request.
    dropped: usize,
    /// Items still in the source or buffer.
    pending: usize,
    /// Whether every item has been emitted or explicitly dropped.
    completed: bool,
    /// Largest observed buffer length.
    max_buffered: usize,
}

impl<T> StreamBatch<T> {
    /// Borrows items owned by the batch.
    pub fn items(&self) -> &[T] {
        &self.items
    }

    /// Cumulative number of items dropped by policy.
    pub fn dropped(&self) -> usize {
        self.dropped
    }

    /// Items still in the source or buffer.
    pub fn pending(&self) -> usize {
        self.pending
    }

    /// Whether the stream has completed.
    pub fn completed(&self) -> bool {
        self.completed
    }

    /// Largest observed buffer length.
    pub fn max_buffered(&self) -> usize {
        self.max_buffered
    }
}

/// Minimal runtime owner for an `AsyncStream`, tracking demand, capacity, and closure.
#[derive(Debug)]
pub struct AsyncStream<T> {
    source: VecDeque<T>,
    buffer: VecDeque<T>,
    policy: StreamBackpressurePolicy,
    dropped: usize,
    max_buffered: usize,
    closed: bool,
}

impl<T> AsyncStream<T> {
    /// Converts the public policy to the internal policy and takes ownership of the finite source.
    pub fn from_public_iter(
        values: impl IntoIterator<Item = T>,
        policy: BackpressurePolicy,
    ) -> Self {
        Self::from_iter(values, policy.into())
    }

    /// Builds a stream from a finite source.
    pub fn from_iter(
        values: impl IntoIterator<Item = T>,
        policy: StreamBackpressurePolicy,
    ) -> Self {
        Self {
            source: values.into_iter().collect(),
            buffer: VecDeque::new(),
            policy,
            dropped: 0,
            max_buffered: 0,
            closed: false,
        }
    }

    /// Fetches up to `demand` items from a buffer bounded by `capacity`.
    pub fn request(
        &mut self,
        demand: usize,
        capacity: usize,
    ) -> Result<StreamBatch<T>, AsyncError> {
        if capacity == 0 {
            return Err(AsyncError::backpressure(
                "stream capacity must be greater than zero",
            ));
        }
        if self.closed {
            return Err(AsyncError::invalid_stream_state("stream is closed"));
        }

        while let Some(value) = self.source.pop_front() {
            if self.buffer.len() < capacity {
                self.buffer.push_back(value);
            } else {
                match self.policy {
                    StreamBackpressurePolicy::Block => {
                        self.source.push_front(value);
                        break;
                    }
                    StreamBackpressurePolicy::DropNewest => {
                        self.dropped = self.dropped.saturating_add(1);
                    }
                    StreamBackpressurePolicy::DropOldest => {
                        self.buffer.pop_front();
                        self.buffer.push_back(value);
                        self.dropped = self.dropped.saturating_add(1);
                    }
                }
            }
            self.max_buffered = self.max_buffered.max(self.buffer.len());
        }

        let take = demand.min(self.buffer.len());
        let items = self.buffer.drain(..take).collect::<Vec<_>>();
        let pending = self.source.len().saturating_add(self.buffer.len());
        Ok(StreamBatch {
            items,
            dropped: self.dropped,
            pending,
            completed: pending == 0,
            max_buffered: self.max_buffered,
        })
    }

    /// Marks the consumer as stopped and releases buffered items.
    pub fn close(&mut self) -> Result<(), AsyncError> {
        if self.closed {
            return Err(AsyncError::invalid_stream_state("stream is already closed"));
        }
        self.source.clear();
        self.buffer.clear();
        self.closed = true;
        Ok(())
    }

    /// Returns whether the stream is closed.
    pub fn is_closed(&self) -> bool {
        self.closed
    }
}

type ManagedJob = Box<dyn FnOnce() + Send + 'static>;

static NEXT_SCHEDULER_ID: AtomicU64 = AtomicU64::new(1);
static SCHEDULER_REGISTRY: OnceLock<Mutex<HashMap<u64, Weak<RegisteredScheduler>>>> =
    OnceLock::new();

fn scheduler_registry() -> &'static Mutex<HashMap<u64, Weak<RegisteredScheduler>>> {
    SCHEDULER_REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

struct RegisteredScheduler {
    id: u64,
    scheduler: ManagedScheduler,
}

impl Drop for RegisteredScheduler {
    fn drop(&mut self) {
        scheduler_registry()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&self.id);
    }
}

/// Shared scheduler handle whose identity is maintained by the runtime registry.
#[derive(Clone)]
pub struct SchedulerHandle {
    inner: Arc<RegisteredScheduler>,
}

impl fmt::Debug for SchedulerHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SchedulerHandle(..)")
    }
}

impl SchedulerHandle {
    /// Registers a validated bounded scheduler and returns an opaque handle.
    pub fn register(worker_count: usize, queue_capacity: usize) -> Result<Self, AsyncError> {
        let scheduler = ManagedScheduler::new(worker_count, queue_capacity)?;
        let id = NEXT_SCHEDULER_ID
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
                current.checked_add(1)
            })
            .map_err(|_| {
                AsyncError::runtime_unavailable(
                    "scheduler registry identity space exhausted",
                    AsyncErrorOrigin::Scheduler,
                )
            })?;
        let inner = Arc::new(RegisteredScheduler { id, scheduler });
        scheduler_registry()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(id, Arc::downgrade(&inner));
        Ok(Self { inner })
    }

    fn resolve(&self) -> Result<Arc<RegisteredScheduler>, AsyncError> {
        let registered = scheduler_registry()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&self.inner.id)
            .and_then(Weak::upgrade)
            .ok_or_else(|| AsyncError::invalid_task_state("scheduler handle is stale"))?;
        if !Arc::ptr_eq(&registered, &self.inner) {
            return Err(AsyncError::invalid_task_state(
                "scheduler handle identity is unknown",
            ));
        }
        Ok(registered)
    }

    /// Submits a job to the registered scheduler. A stale handle is rejected.
    pub fn submit(&self, job: impl FnOnce() + Send + 'static) -> Result<(), AsyncError> {
        self.resolve()?.scheduler.submit(job)
    }

    /// Stops the registered scheduler.
    pub fn shutdown(&self) -> Result<(), AsyncError> {
        self.resolve()?.scheduler.shutdown();
        Ok(())
    }

    /// Checks whether the handle is valid in the registry.
    pub fn is_live(&self) -> bool {
        self.resolve().is_ok()
    }
}

/// Scheduler selection policy for an execution plan.
#[derive(Debug, Clone)]
#[repr(u32)]
pub enum SchedulingPolicy {
    /// Uses the runtime's default scheduler.
    Auto = 0,
    /// Uses a registered scheduler.
    Explicit(SchedulerHandle) = 1,
}

impl SchedulingPolicy {
    /// Constructor tag fixed by the contract.
    pub const fn tag(&self) -> u32 {
        match self {
            Self::Auto => 0,
            Self::Explicit(_) => 1,
        }
    }
}

/// Validated restart policy held by a supervisor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestartStrategy {
    max_restarts: u32,
    within: Duration,
}

impl RestartStrategy {
    /// Creates a permanent restart strategy and rejects invalid counts or time windows.
    pub fn permanent(max_restarts: i64, within: Duration) -> Result<Self, AsyncError> {
        let max_restarts = u32::try_from(max_restarts).map_err(|_| {
            AsyncError::invalid_configuration("max_restarts must be non-negative and fit u32")
        })?;
        if within.is_zero() {
            return Err(AsyncError::invalid_configuration(
                "restart window must be greater than zero",
            ));
        }
        Ok(Self {
            max_restarts,
            within,
        })
    }

    /// Maximum number of permitted restarts.
    pub fn max_restarts(&self) -> u32 {
        self.max_restarts
    }

    /// Time window for counting restarts.
    pub fn within(&self) -> Duration {
        self.within
    }
}

/// Bounded scheduler that a test can own and shut down independently.
pub struct ManagedScheduler {
    sender: Mutex<Option<mpsc::SyncSender<ManagedJob>>>,
    workers: Mutex<Vec<thread::JoinHandle<()>>>,
    pending: Arc<std::sync::atomic::AtomicUsize>,
    shutting_down: AtomicBool,
}

impl fmt::Debug for ManagedScheduler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ManagedScheduler")
            .field("pending", &self.pending_count())
            .field("shutting_down", &self.shutting_down.load(Ordering::Acquire))
            .finish()
    }
}

impl ManagedScheduler {
    /// Creates the bounded queue and workers.
    pub fn new(worker_count: usize, queue_capacity: usize) -> Result<Self, AsyncError> {
        if worker_count == 0 || queue_capacity == 0 {
            return Err(AsyncError::backpressure(
                "scheduler worker count and queue capacity must be positive",
            ));
        }
        let (sender, receiver) = mpsc::sync_channel::<ManagedJob>(queue_capacity);
        let receiver = Arc::new(Mutex::new(receiver));
        let pending = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut workers = Vec::with_capacity(worker_count);
        for index in 0..worker_count {
            let receiver = Arc::clone(&receiver);
            let pending = Arc::clone(&pending);
            let worker = thread::Builder::new()
                .name(format!("reml-managed-worker-{index}"))
                .spawn(move || loop {
                    let job = receiver
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .recv();
                    let Ok(job) = job else {
                        break;
                    };
                    job();
                    pending.fetch_sub(1, Ordering::AcqRel);
                })
                .map_err(|error| {
                    AsyncError::runtime_unavailable(
                        format!("scheduler worker spawn failed: {error}"),
                        AsyncErrorOrigin::Scheduler,
                    )
                })?;
            workers.push(worker);
        }
        Ok(Self {
            sender: Mutex::new(Some(sender)),
            workers: Mutex::new(workers),
            pending,
            shutting_down: AtomicBool::new(false),
        })
    }

    /// Submits a job without blocking, returning `Backpressure` if the queue is full.
    pub fn submit(&self, job: impl FnOnce() + Send + 'static) -> Result<(), AsyncError> {
        if self.shutting_down.load(Ordering::Acquire) {
            return Err(AsyncError::invalid_task_state("scheduler is shut down"));
        }
        self.pending.fetch_add(1, Ordering::AcqRel);
        let result = self
            .sender
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .ok_or_else(|| AsyncError::invalid_task_state("scheduler is shut down"))?
            .try_send(Box::new(job));
        match result {
            Ok(()) => Ok(()),
            Err(error) => {
                self.pending.fetch_sub(1, Ordering::AcqRel);
                match error {
                    mpsc::TrySendError::Full(_) => Err(AsyncError::backpressure(
                        "scheduler admission queue is full",
                    )),
                    mpsc::TrySendError::Disconnected(_) => {
                        Err(AsyncError::invalid_task_state("scheduler is shut down"))
                    }
                }
            }
        }
    }

    /// Number of queued and running jobs.
    pub fn pending_count(&self) -> usize {
        self.pending.load(Ordering::Acquire)
    }

    /// Stops accepting jobs, drains the queue, and joins the workers.
    pub fn shutdown(&self) {
        if self.shutting_down.swap(true, Ordering::AcqRel) {
            return;
        }
        self.sender
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        for worker in self
            .workers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .drain(..)
        {
            let _ = worker.join();
        }
    }
}

impl Drop for ManagedScheduler {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl<T> fmt::Debug for Task<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Task(..)")
    }
}

/// Public retry delay policy.
#[derive(Clone)]
#[repr(u32)]
pub enum BackoffStrategy {
    /// Grows by the same amount after each failure.
    Linear(Duration) = 0,
    /// Starts at `base` and doubles after each failure, up to `max`.
    Exponential { base: Duration, max: Duration } = 1,
    /// User-provided callback that takes the number of failures, starting at one.
    Custom(Arc<dyn Fn(u32) -> Duration + Send + Sync>) = 2,
}

impl fmt::Debug for BackoffStrategy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Linear(delay) => f.debug_tuple("Linear").field(delay).finish(),
            Self::Exponential { base, max } => f
                .debug_struct("Exponential")
                .field("base", base)
                .field("max", max)
                .finish(),
            Self::Custom(_) => f.write_str("Custom(..)"),
        }
    }
}

impl BackoffStrategy {
    /// Constructor tag fixed by the contract.
    pub const fn tag(&self) -> u32 {
        match self {
            Self::Linear(_) => 0,
            Self::Exponential { .. } => 1,
            Self::Custom(_) => 2,
        }
    }

    fn delay(&self, failures: u32) -> Duration {
        match self {
            Self::Linear(step) => backoff::linear(*step, failures),
            Self::Exponential { base, max } => backoff::exponential(*base, *max, failures),
            Self::Custom(callback) => callback(failures),
        }
    }
}

/// Public settings for `retry`.
#[derive(Clone)]
pub struct RetryPolicy {
    /// Maximum number of attempts, at least one.
    pub max_attempts: u32,
    /// Delay strategy after a failure.
    pub backoff: BackoffStrategy,
    /// Callback that determines which failures to retry.
    pub should_retry: Arc<dyn Fn(&AsyncError) -> bool + Send + Sync>,
}

impl fmt::Debug for RetryPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RetryPolicy")
            .field("max_attempts", &self.max_attempts)
            .field("backoff", &self.backoff)
            .field("should_retry", &"fn(&AsyncError) -> bool")
            .finish()
    }
}

impl RetryPolicy {
    /// Creates a minimal `RetryPolicy`.
    pub fn new(max_attempts: u32, backoff: Duration) -> Self {
        Self {
            max_attempts,
            backoff: BackoffStrategy::Linear(backoff),
            should_retry: Arc::new(|_| true),
        }
    }

    /// Creates a policy from the backoff and predicate defined by the contract.
    pub fn with_predicate(
        max_attempts: u32,
        backoff: BackoffStrategy,
        should_retry: impl Fn(&AsyncError) -> bool + Send + Sync + 'static,
    ) -> Self {
        Self {
            max_attempts,
            backoff,
            should_retry: Arc::new(should_retry),
        }
    }
}

/// Public error propagation policy for an execution plan.
#[derive(Debug, Clone)]
#[repr(u32)]
pub enum ErrorPropagationPolicy {
    /// Stops at the first failure.
    FailFast = 0,
    /// Separates failures by circuit breaker deadline.
    Isolate(Option<Duration>) = 1,
    /// Owns a typed retry policy.
    Retry(RetryPolicy) = 2,
}

/// Immutable four-field value for `std.concurrency.task.ExecutionPlan`.
#[derive(Debug, Clone)]
pub struct ExecutionPlan {
    /// Node evaluation order.
    pub strategy: ExecutionStrategy,
    /// Failure propagation policy.
    pub error: ErrorPropagationPolicy,
    /// Scheduler selection policy.
    pub scheduling: SchedulingPolicy,
    /// Stream backpressure policy.
    pub backpressure: BackpressurePolicy,
}

/// Audit snapshot that holds the same values as `ExecutionPlan` in v1.
pub type ExecutionPlanDigest = ExecutionPlan;

impl ErrorPropagationPolicy {
    /// Constructor tag fixed by the contract.
    pub const fn tag(&self) -> u32 {
        match self {
            Self::FailFast => 0,
            Self::Isolate(_) => 1,
            Self::Retry(_) => 2,
        }
    }
}

/// Task scope settings.
#[derive(Debug, Clone)]
pub struct TaskScopeOptions {
    /// Join timeout during scope exit.
    pub join_timeout: Option<Duration>,
    /// Whether to attempt cancellation on timeout.
    pub cancel_on_timeout: bool,
    /// Origin for auditing.
    pub origin: Option<String>,
}

impl Default for TaskScopeOptions {
    fn default() -> Self {
        Self {
            join_timeout: None,
            cancel_on_timeout: true,
            origin: Some("task_scope_exit".to_string()),
        }
    }
}

struct TaskScopeState {
    children: Mutex<Vec<Arc<dyn ScopedTaskControl>>>,
    options: TaskScopeOptions,
    active: AtomicBool,
}

/// Task scope handle for `std.concurrency.task`.
#[derive(Clone)]
pub struct TaskScope {
    scope_id: u64,
    state: Arc<TaskScopeState>,
}

impl fmt::Debug for TaskScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TaskScope")
            .field("scope_id", &self.scope_id)
            .field("child_count", &self.child_count())
            .finish()
    }
}

impl TaskScope {
    /// Spawns a task within the scope.
    pub fn spawn<T, F>(&self, work: F) -> Task<T>
    where
        T: Send + 'static,
        F: FnOnce() -> T + Send + 'static,
    {
        self.spawn_cancelable(move |_| work())
    }

    /// Spawns a task within the scope and passes it a cooperative cancellation token.
    pub fn spawn_cancelable<T, F>(&self, work: F) -> Task<T>
    where
        T: Send + 'static,
        F: FnOnce(CancellationToken) -> T + Send + 'static,
    {
        assert!(
            self.state.active.load(Ordering::Acquire),
            "task scope is no longer active"
        );
        let scope_id = self.scope_id;
        let token = CancellationToken::new();
        let child_token = token.clone();
        let handle = thread::spawn(move || {
            if scope_id != 0 {
                task_scope::enter(scope_id);
            }
            let output = work(child_token);
            if scope_id != 0 {
                task_scope::leave(scope_id);
            }
            Ok(output)
        });
        let state = Arc::new(TaskState {
            handle: Mutex::new(Some(handle)),
            token,
        });
        self.state
            .children
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(state.clone());
        Task { state }
    }

    /// Joins all child tasks owned by the scope.
    pub fn join_all(&self) -> Result<(), AsyncError> {
        self.ensure_active()?;
        let children = self.children();
        let timed_out = self.state.options.join_timeout.is_some_and(|limit| {
            let deadline = Instant::now() + limit;
            while children.iter().any(|child| !child.is_finished()) && Instant::now() < deadline {
                thread::yield_now();
            }
            children.iter().any(|child| !child.is_finished())
        });
        if timed_out && self.state.options.cancel_on_timeout {
            for child in &children {
                child.request_cancel(Some("task scope join timeout"));
            }
        }
        for child in &children {
            child.join_discard()?;
        }
        self.state
            .children
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
        if timed_out {
            return Err(AsyncError::timeout(
                self.state.options.join_timeout.unwrap_or_default(),
                self.state
                    .options
                    .origin
                    .clone()
                    .unwrap_or_else(|| "task_scope_exit".into()),
            ));
        }
        Ok(())
    }

    /// Requests cancellation of all child tasks and joins them through termination.
    pub fn cancel_all(&self, reason: Option<&str>) -> Result<(), AsyncError> {
        self.ensure_active()?;
        let children = self.children();
        for child in &children {
            child.request_cancel(reason);
        }
        for child in &children {
            child.join_discard()?;
        }
        self.state
            .children
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
        Ok(())
    }

    /// Returns the number of child tasks owned by the scope.
    pub fn child_count(&self) -> usize {
        self.state
            .children
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len()
    }

    fn children(&self) -> Vec<Arc<dyn ScopedTaskControl>> {
        self.state
            .children
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn ensure_active(&self) -> Result<(), AsyncError> {
        if self.state.active.load(Ordering::Acquire) {
            Ok(())
        } else {
            Err(AsyncError::invalid_task_state(
                "task scope is no longer active",
            ))
        }
    }
}

/// High-level `spawn` API.
pub fn spawn<T, F>(work: F) -> Task<T>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let handle = thread::spawn(move || Ok(work()));
    Task {
        state: Arc::new(TaskState {
            handle: Mutex::new(Some(handle)),
            token: CancellationToken::new(),
        }),
    }
}

/// High-level `join` API.
pub fn join<T>(task: Task<T>) -> Result<T, AsyncError> {
    task.state.join_result()
}

/// High-level `spawn_with_scheduler` API.
///
/// Currently a compatibility wrapper that accepts a scheduler string.
pub fn spawn_with_scheduler<T, F>(_scheduler: &str, work: F) -> Task<T>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    spawn(work)
}

/// High-level `block_on` API.
pub fn block_on<T, F>(work: F) -> Result<T, AsyncError>
where
    F: FnOnce() -> T,
{
    Ok(work())
}

/// High-level `sleep_async` API.
pub fn sleep_async(duration: Duration) -> Result<(), AsyncError> {
    thread::sleep(duration);
    Ok(())
}

/// High-level `timeout` API.
pub fn timeout<T, F>(duration: Duration, work: F) -> Result<T, AsyncError>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    timeout_cancelable(duration, move |_| work())
}

/// Runs an operation with a timeout and a cooperative cancellation token.
///
/// After the deadline, requests cancellation and waits for the worker to terminate before returning.
pub fn timeout_cancelable<T, F>(duration: Duration, work: F) -> Result<T, AsyncError>
where
    T: Send + 'static,
    F: FnOnce(CancellationToken) -> T + Send + 'static,
{
    let started = Instant::now();
    let token = CancellationToken::new();
    let worker_token = token.clone();
    let (tx, rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        let _ = tx.send(work(worker_token));
    });
    match rx.recv_timeout(duration) {
        Ok(value) => {
            worker.join().map_err(|_| {
                AsyncError::runtime_unavailable("timeout worker panicked", AsyncErrorOrigin::Task)
            })?;
            Ok(value)
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            token.cancel(Some("timeout"));
            worker.join().map_err(|_| {
                AsyncError::runtime_unavailable("timeout worker panicked", AsyncErrorOrigin::Task)
            })?;
            let mut error = AsyncError::timeout(duration, "user_deadline");
            error.metadata.insert(
                "async.timeout.waited".into(),
                JsonValue::from(started.elapsed().as_millis() as u64),
            );
            Err(error)
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            let _ = worker.join();
            Err(AsyncError::runtime_unavailable(
                "timeout worker disconnected",
                AsyncErrorOrigin::Task,
            ))
        }
    }
}

/// High-level `retry` API.
pub fn retry<T, F>(policy: RetryPolicy, mut work: F) -> Result<T, AsyncError>
where
    F: FnMut() -> Result<T, AsyncError>,
{
    if policy.max_attempts == 0 {
        return Err(AsyncError::invalid_configuration(
            "retry policy requires at least one attempt",
        ));
    }
    let mut last_error: Option<AsyncError> = None;
    for attempt in 0..policy.max_attempts {
        match work() {
            Ok(value) => return Ok(value),
            Err(err) => {
                if !(policy.should_retry)(&err) {
                    return Err(err);
                }
                last_error = Some(err);
                let delay = policy.backoff.delay(attempt + 1);
                if attempt + 1 < policy.max_attempts && !delay.is_zero() {
                    thread::sleep(delay);
                }
            }
        }
    }
    Err(last_error.unwrap_or_else(|| {
        AsyncError::runtime_unavailable(
            "retry exhausted without error",
            AsyncErrorOrigin::External("retry".to_string()),
        )
    }))
}

/// Runs `with_task_scope` with the default settings.
pub fn with_task_scope<T, F>(body: F) -> Result<T, AsyncError>
where
    F: FnOnce(&TaskScope) -> Result<T, AsyncError>,
{
    with_task_scope_options(TaskScopeOptions::default(), body)
}

/// Implements `with_task_scope_options`.
pub fn with_task_scope_options<T, F>(options: TaskScopeOptions, body: F) -> Result<T, AsyncError>
where
    F: FnOnce(&TaskScope) -> Result<T, AsyncError>,
{
    let scope_id = task_scope::begin(options.origin.as_deref());
    task_scope::enter(scope_id);
    let scope = TaskScope {
        scope_id,
        state: Arc::new(TaskScopeState {
            children: Mutex::new(Vec::new()),
            options,
            active: AtomicBool::new(true),
        }),
    };
    let body_result = catch_unwind(AssertUnwindSafe(|| body(&scope)));
    let cleanup_result = match &body_result {
        Ok(Ok(_)) => scope.join_all(),
        Ok(Err(_)) => scope.cancel_all(Some("task scope body error")),
        Err(_) => scope.cancel_all(Some("task scope body panic")),
    };
    scope.state.active.store(false, Ordering::Release);
    task_scope::leave(scope_id);
    task_scope::end(scope_id);
    match body_result {
        Ok(body_result) => cleanup_result.and(body_result),
        Err(payload) => {
            let _ = cleanup_result;
            resume_unwind(payload)
        }
    }
}

/// Actor reference returned by the `std.concurrency.actor` facade.
#[derive(Clone)]
pub struct ActorRef<Message> {
    mailbox: MailboxBridge<Message>,
}

impl<Message> fmt::Debug for ActorRef<Message> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ActorRef(..)")
    }
}

/// Minimal `spawn_actor` implementation.
pub fn spawn_actor<Message>(
    system: &ActorSystem<Message>,
    definition: ActorDefinition<Message>,
) -> Result<ActorRef<Message>, AsyncError>
where
    Message: Clone + Send + 'static,
{
    let mailbox = Actor::spawn(system, definition, None)
        .map_err(|err| actor_error_to_async("spawn actor failed", err))?;
    Ok(ActorRef { mailbox })
}

/// Minimal `send` implementation.
pub fn send<Message>(actor: &ActorRef<Message>, message: Message) -> Result<(), AsyncError> {
    actor
        .mailbox
        .send(message)
        .map_err(|err| actor_error_to_async("send failed", err))
}

/// Internal entry point that rejects actor links until support is published and connected.
pub fn link<Message>(
    _left: &ActorRef<Message>,
    _right: &ActorRef<Message>,
) -> Result<(), AsyncError> {
    Err(AsyncError::runtime_unavailable(
        "actor link is not connected to supervision state",
        AsyncErrorOrigin::Scheduler,
    ))
}

/// Internal entry point that rejects actor monitoring until support is published and connected.
pub fn monitor<Message>(_actor: &ActorRef<Message>) -> Result<(), AsyncError> {
    Err(AsyncError::runtime_unavailable(
        "actor monitor is not connected to exit status delivery",
        AsyncErrorOrigin::Scheduler,
    ))
}

fn actor_error_to_async(message: &str, err: crate::dsl::actor::ActorError) -> AsyncError {
    let origin = match err.kind {
        ActorErrorKind::SpawnFailed => AsyncErrorOrigin::Task,
        ActorErrorKind::MailboxUnavailable => AsyncErrorOrigin::Scheduler,
        ActorErrorKind::RuntimeFailure => AsyncErrorOrigin::External("actor-runtime".to_string()),
    };
    AsyncError::runtime_unavailable(format!("{message}: {}", err.message), origin)
}

/// Returns the in-memory actor system.
pub fn in_memory_actor_system<Message>() -> ActorSystem<Message>
where
    Message: Clone + Send + 'static,
{
    ActorSystem::in_memory()
}

#[cfg(test)]
mod provider_owner_tests {
    use super::*;

    #[test]
    fn scheduler_registry_rejects_stale_handles() {
        let handle = SchedulerHandle::register(1, 1).expect("registered scheduler");
        scheduler_registry()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&handle.inner.id);

        let error = handle
            .submit(|| {})
            .expect_err("stale handle must fail closed");
        assert_eq!(error.kind, AsyncErrorKind::InvalidTaskState);
    }
}
