#![allow(dead_code)]

//! Shared core of the `std.collections.iter` facade.
//!
//! Defines the shared `Iter`, stage and effect types, and collector integration types.
//! The facade exposes adapters, terminal operations, generators, and FFI witnesses separately.

use std::{
    borrow::Cow,
    collections::VecDeque,
    fmt,
    iter::FromIterator,
    marker::PhantomData,
    sync::{Arc, Mutex},
};

#[cfg(feature = "numeric")]
use super::super::collectors::{
    CollectError, CollectOutcome, CollectorEffectMarkers, CollectorKind, CollectorStageProfile,
    NumericCollector,
};
use super::super::collectors::{Collector, CollectorAuditTrail};
#[cfg(feature = "numeric")]
use crate::collections::mutable::RuntimeVec;
#[cfg(feature = "numeric")]
use crate::metrics_stage::{
    metric_required_effects, MetricsStageGuard, METRIC_CAPABILITY_ID, METRIC_STAGE_REQUIREMENT,
};

/// Shared handle to a lazy `Iter<T>` sequence.
#[derive(Debug)]
#[must_use = "Iter は遅延列のため、終端操作を呼び出して結果を利用してください"]
pub struct Iter<T> {
    core: Arc<IterCore<T>>,
}

/// Default limit on consecutive `Pending` polls in synchronous calls without a waker.
pub const DEFAULT_PENDING_POLL_BUDGET: usize = 1024;

/// Adapter for traversing an `Iter` through `IntoIterator`.
#[derive(Clone, Debug)]
pub struct IterIntoIterator<T> {
    iter: Iter<T>,
}

/// Container for shared iterator state.
#[derive(Debug)]
struct IterCore<T> {
    /// Synchronizes access to the current iterator state.
    state: Mutex<IterState<T>>,
}

impl<T> Clone for Iter<T> {
    fn clone(&self) -> Self {
        Self {
            core: Arc::clone(&self.core),
        }
    }
}

impl<T> Iter<T> {
    /// Wraps an `IterState` in a shared handle.
    pub fn from_state(state: IterState<T>) -> Self {
        Self {
            core: Arc::new(IterCore {
                state: Mutex::new(state),
            }),
        }
    }

    pub(crate) fn from_seed(mut seed: IterSeed<T>) -> Self {
        let stage_profile = seed.stage_profile().clone();
        let effects = seed.effects();
        let driver = seed.take_driver();
        let state = IterState::new(IterSource::Seed(seed), stage_profile)
            .with_effects(effects)
            .with_driver(driver);
        Self::from_state(state)
    }

    pub(crate) fn with_source(
        source: IterSource<T>,
        stage_profile: IteratorStageProfile,
        effects: EffectSet,
        driver: IterDriver<T>,
    ) -> Self {
        let state = IterState::new(source, stage_profile)
            .with_effects(effects)
            .with_driver(driver);
        Self::from_state(state)
    }

    /// Creates an empty `Iter`.
    pub fn empty() -> Self {
        let stage_profile = IteratorStageProfile::for_kind(IteratorKind::BuiltinIter);
        Self::with_source(
            IterSource::Empty,
            stage_profile,
            EffectSet::PURE,
            IterDriver::Empty,
        )
    }

    /// Creates a snapshot of stage and capability information.
    pub fn stage_snapshot(&self, source_name: impl Into<String>) -> IteratorStageSnapshot {
        let guard = self
            .core
            .state
            .lock()
            .expect("IterState poisoned during snapshot");
        guard.stage_profile.snapshot(source_name.into())
    }

    /// Returns effect labels under `iterator.effect.*`.
    pub fn effect_labels(&self) -> EffectLabels {
        let guard = self
            .core
            .state
            .lock()
            .expect("IterState poisoned during effect_labels()");
        guard.effects.to_labels()
    }

    /// Extracts stage and effect information for adapter construction.
    pub(crate) fn metadata_for_adapter(&self) -> (IteratorStageProfile, EffectSet) {
        let guard = self
            .core
            .state
            .lock()
            .expect("IterState poisoned during adapter metadata snapshot");
        (guard.stage_profile.clone(), guard.effects)
    }

    /// Gets the next iterator step.
    pub fn next_step(&self) -> IterStep<T> {
        let step = {
            let mut guard = self
                .core
                .state
                .lock()
                .expect("IterState poisoned during next_step()");
            guard.next_step()
        };
        if matches!(step, IterStep::Pending) {
            std::thread::yield_now();
        }
        step
    }

    /// Sets the limit on consecutive `Pending` polls.
    pub fn with_pending_poll_budget(self, budget: usize) -> Self {
        {
            let mut guard = self
                .core
                .state
                .lock()
                .expect("IterState poisoned during pending budget configuration");
            guard.pending_poll_budget = budget.max(1);
        }
        self
    }

    /// Retrieves only the next ready value.
    pub fn next(&self) -> Option<T> {
        match self.next_step() {
            IterStep::Ready(value) => Some(value),
            _ => None,
        }
    }

    /// Shared implementation of collection through a collector.
    pub(crate) fn collect_into_collector<C, Output>(self, collector: C) -> Result<Output, C::Error>
    where
        C: Collector<T, Output>,
    {
        self.drain_into_collector(collector)
    }

    /// Processes iterator steps and pushes values into the collector.
    pub(crate) fn drain_into_collector<C, Output>(
        self,
        mut collector: C,
    ) -> Result<Output, C::Error>
    where
        C: Collector<T, Output>,
    {
        let iter = self;
        loop {
            match iter.next_step() {
                IterStep::Ready(value) => collector.push(value)?,
                IterStep::Pending => continue,
                IterStep::Finished => return Ok(collector.finish()),
                IterStep::Error(err) => return Err(collector.iter_error(err)),
            }
        }
    }
}

impl<T> IntoIterator for Iter<T> {
    type Item = T;
    type IntoIter = IterIntoIterator<T>;

    fn into_iter(self) -> Self::IntoIter {
        IterIntoIterator { iter: self }
    }
}

impl<T> Iterator for IterIntoIterator<T> {
    type Item = T;

    fn next(&mut self) -> Option<Self::Item> {
        self.iter.next()
    }
}

impl<T> FromIterator<T> for Iter<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iterable: I) -> Self {
        Self::from_list(iterable.into_iter().collect::<Vec<T>>())
    }
}

#[cfg(feature = "numeric")]
impl Iter<f64> {
    /// Collects a numeric sequence with `NumericCollector`.
    pub fn collect_numeric(self) -> Result<CollectOutcome<RuntimeVec<f64>>, CollectError> {
        ensure_numeric_metrics_stage(METRIC_STAGE_REQUIREMENT, "Iter::collect_numeric")?;
        self.collect_into_collector(NumericCollector::create())
    }
}

#[cfg(feature = "numeric")]
fn ensure_numeric_metrics_stage(
    requirement: crate::StageRequirement,
    source: &'static str,
) -> Result<(), CollectError> {
    let required_effects = metric_required_effects();
    MetricsStageGuard::verify(requirement, &required_effects)
        .map(|_| ())
        .map_err(|err| {
            let profile = CollectorStageProfile::for_kind(CollectorKind::Numeric);
            let snapshot = profile.snapshot(source);
            let audit = CollectorAuditTrail::new(
                CollectorKind::Numeric,
                snapshot,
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
                },
                CollectorEffectMarkers::default(),
            );
            CollectError::capability_denied(METRIC_CAPABILITY_ID, audit, err)
        })
}

impl<T> Iter<T> {
    /// Merges effect labels from a `CollectorAuditTrail` into the `EffectSet`.
    pub(crate) fn merge_collector_audit(&self, audit: &CollectorAuditTrail) {
        self.merge_collector_effects(audit.effects);
    }

    /// The runtime ABI uses the same state to record collector effects from public audit data.
    #[doc(hidden)]
    pub fn merge_collector_effect_metadata(
        &self,
        metadata: &serde_json::Map<String, serde_json::Value>,
    ) {
        let mut effects = EffectSet::PURE.to_labels();
        macro_rules! read {
            ($field:ident, $label:literal, as_bool) => {
                if let Some(value) = metadata
                    .get(concat!("collector.effect.", $label))
                    .and_then(serde_json::Value::as_bool)
                {
                    effects.$field = value;
                }
            };
            ($field:ident, $label:literal, as_u64) => {
                if let Some(value) = metadata
                    .get(concat!("collector.effect.", $label))
                    .and_then(serde_json::Value::as_u64)
                {
                    effects.$field = usize::try_from(value).unwrap_or(usize::MAX);
                }
            };
        }
        read!(mem, "mem", as_bool);
        read!(mutating, "write", as_bool);
        read!(debug, "debug", as_bool);
        read!(async_pending, "async_pending", as_bool);
        read!(audit, "audit", as_bool);
        read!(cell, "cell", as_bool);
        read!(rc, "rc", as_bool);
        read!(unicode, "unicode", as_bool);
        read!(io, "io", as_bool);
        read!(io_blocking, "io_blocking", as_bool);
        read!(io_async, "io_async", as_bool);
        read!(security, "security", as_bool);
        read!(transfer, "transfer", as_bool);
        read!(fs_sync, "fs_sync", as_bool);
        read!(time, "time", as_bool);
        read!(mem_bytes, "mem_bytes", as_u64);
        read!(predicate_calls, "predicate_calls", as_u64);
        read!(rc_ops, "rc_ops", as_u64);
        read!(time_calls, "time_calls", as_u64);
        read!(io_blocking_calls, "io_blocking_calls", as_u64);
        read!(io_async_calls, "io_async_calls", as_u64);
        read!(security_events, "security_events", as_u64);
        read!(fs_sync_calls, "fs_sync_calls", as_u64);
        self.merge_collector_effects(effects);
    }

    fn merge_collector_effects(&self, effects: EffectLabels) {
        let mut guard = self
            .core
            .state
            .lock()
            .expect("IterState poisoned while merging collector audit");
        guard.effects.merge_labels(effects);
    }
}

/// Internal state shared by `Iter` handles.
#[derive(Debug)]
pub struct IterState<T> {
    /// Iterator source.
    source: IterSource<T>,
    /// Stage and capability information.
    stage_profile: IteratorStageProfile,
    /// Effect tags.
    effects: EffectSet,
    /// Driver for iterator steps.
    driver: IterDriver<T>,
    /// Number of consecutive `Pending` polls.
    consecutive_pending_polls: usize,
    /// Limit on synchronous polling without a waker.
    pending_poll_budget: usize,
}

impl<T> IterState<T> {
    /// Creates iterator state.
    pub fn new(source: IterSource<T>, stage_profile: IteratorStageProfile) -> Self {
        Self {
            source,
            stage_profile,
            effects: EffectSet::PURE,
            driver: IterDriver::Empty,
            consecutive_pending_polls: 0,
            pending_poll_budget: DEFAULT_PENDING_POLL_BUDGET,
        }
    }

    /// Overrides effect tags when connecting an adapter.
    pub fn with_effects(mut self, effects: EffectSet) -> Self {
        self.effects = effects;
        self
    }

    /// Sets the driver.
    pub(crate) fn with_driver(mut self, driver: IterDriver<T>) -> Self {
        self.driver = driver;
        self
    }

    /// Returns the current `IterSource`.
    pub fn source(&self) -> &IterSource<T> {
        &self.source
    }

    /// Returns stage and capability information.
    pub fn stage_profile(&self) -> &IteratorStageProfile {
        &self.stage_profile
    }

    /// Returns the effect tags.
    pub fn effects(&self) -> EffectSet {
        self.effects
    }

    /// Gets the next step from the driver.
    fn next_step(&mut self) -> IterStep<T> {
        match self.driver.next_step(&mut self.effects) {
            IterStep::Pending => {
                self.consecutive_pending_polls = self.consecutive_pending_polls.saturating_add(1);
                if self.consecutive_pending_polls >= self.pending_poll_budget {
                    IterStep::Error(IterError::pending_budget_exceeded(
                        self.consecutive_pending_polls,
                    ))
                } else {
                    IterStep::Pending
                }
            }
            step => {
                self.consecutive_pending_polls = 0;
                step
            }
        }
    }
}

/// Iterator source.
#[derive(Debug)]
pub enum IterSource<T> {
    /// Seed sequence, such as one from `Iter::from_fn`.
    Seed(IterSeed<T>),
    /// Adapter attached to an existing `IterState`.
    Adapter {
        label: &'static str,
        stage: IteratorStageProfile,
        _marker: PhantomData<T>,
    },
    /// Placeholder for an empty iterator.
    Empty,
}

impl<T> IterSource<T> {
    /// Returns the display label.
    pub fn label(&self) -> Cow<'_, str> {
        match self {
            Self::Seed(seed) => Cow::Borrowed(seed.label()),
            Self::Adapter { label, .. } => Cow::Borrowed(label),
            Self::Empty => Cow::Borrowed("Iter::empty"),
        }
    }
}

/// Seed used to construct an `Iter`.
#[derive(Debug)]
pub struct IterSeed<T> {
    /// Display label.
    label: &'static str,
    /// Stage and capability information.
    stage: IteratorStageProfile,
    /// Driver that produces steps.
    driver: IterDriver<T>,
    /// Effect tags.
    effects: EffectSet,
}

impl<T> IterSeed<T> {
    /// Creates a seed.
    pub(crate) fn new(
        label: &'static str,
        stage: IteratorStageProfile,
        driver: IterDriver<T>,
        effects: EffectSet,
    ) -> Self {
        Self {
            label,
            stage,
            driver,
            effects,
        }
    }

    /// Returns the seed name.
    pub fn label(&self) -> &'static str {
        self.label
    }

    /// Returns the stage profile.
    pub fn stage_profile(&self) -> &IteratorStageProfile {
        &self.stage
    }

    /// Returns the configured effect tags.
    fn effects(&self) -> EffectSet {
        self.effects
    }

    /// Extracts the driver and replaces it with an empty driver.
    fn take_driver(&mut self) -> IterDriver<T> {
        std::mem::replace(&mut self.driver, IterDriver::Empty)
    }
}

/// Buffering strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BufferStrategy {
    /// Discards the oldest buffered element.
    DropOldest,
    /// Grows the buffer to retain the elements.
    Grow,
}

/// Error that can arise from `Iter::buffered`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IterBufferError {
    /// Configured capacity.
    pub capacity: usize,
    /// Buffering strategy in use when the error occurred.
    pub strategy: BufferStrategy,
}

impl IterBufferError {
    /// Builds a buffer overflow error.
    pub fn capacity_overflow(capacity: usize, strategy: BufferStrategy) -> Self {
        Self { capacity, strategy }
    }
}

/// Error from an iterator operation.
#[derive(Debug)]
pub enum IterError {
    /// A buffer operation failed.
    Buffer(IterBufferError),
    /// Reached the consecutive `Pending` poll limit without a waker.
    PendingBudgetExceeded { polls: usize },
    /// An integer range was configured with a zero step.
    InvalidRangeStep { step: i64 },
    /// Computing the next integer range position overflowed.
    RangeOverflow { current: i64, step: i64 },
    /// The generator explicitly reported a failure.
    Generator(super::super::generator::GeneratorError),
}

impl IterError {
    /// Builds a buffer overflow error.
    pub fn buffer_overflow(capacity: usize, strategy: BufferStrategy) -> Self {
        Self::Buffer(IterBufferError::capacity_overflow(capacity, strategy))
    }

    /// Builds an error for exceeding the consecutive `Pending` poll limit.
    pub fn pending_budget_exceeded(polls: usize) -> Self {
        Self::PendingBudgetExceeded { polls }
    }

    /// Builds an error for an invalid range step.
    pub fn invalid_range_step(step: i64) -> Self {
        Self::InvalidRangeStep { step }
    }

    /// Builds a range overflow error.
    pub fn range_overflow(current: i64, step: i64) -> Self {
        Self::RangeOverflow { current, step }
    }
}

/// Error propagated by `Iter::try_collect`.
#[derive(Debug)]
pub enum TryCollectError<ItemError, CollectorError> {
    /// Stopped because an element returned an error.
    Item(ItemError),
    /// Stopped because the collector returned an error.
    Collector(CollectorError),
    /// Stopped because the iterator returned an error.
    Iter(IterError),
}

/// Outcome of an iterator step.
#[derive(Debug)]
pub enum IterStep<T> {
    /// A value is ready.
    Ready(T),
    /// An async operation is pending and needs another poll.
    Pending,
    /// All elements have been consumed.
    Finished,
    /// The iterator stopped with an error.
    Error(IterError),
}

impl<T> IterStep<T> {
    /// Returns whether the step is `Ready`.
    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready(_))
    }

    /// Returns whether the step is `Finished`.
    pub fn is_finished(&self) -> bool {
        matches!(self, Self::Finished)
    }

    /// Returns whether the step is `Error`.
    pub fn is_error(&self) -> bool {
        matches!(self, Self::Error(_))
    }
}

/// Stage requirement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageRequirement {
    /// Requires the specified stage exactly.
    Exact(&'static str),
    /// Requires at least the specified stage.
    AtLeast(&'static str),
}

impl StageRequirement {
    /// Returns the requirement details.
    pub fn descriptor(&self) -> StageRequirementDescriptor {
        match self {
            StageRequirement::Exact(stage) => StageRequirementDescriptor {
                mode: "exact",
                stage,
            },
            StageRequirement::AtLeast(stage) => StageRequirementDescriptor {
                mode: "at_least",
                stage,
            },
        }
    }
}

/// Diagnostic representation of a stage requirement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StageRequirementDescriptor {
    /// Comparison mode.
    pub mode: &'static str,
    /// Stage to compare against.
    pub stage: &'static str,
}

/// Kind of iterator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IteratorKind {
    /// Iterator backed by an array or slice.
    ArrayLike,
    /// Core `Iter`.
    BuiltinIter,
    /// Iterator derived from an `Option`.
    OptionLike,
    /// Iterator derived from a `Result`.
    ResultLike,
    /// Iterator derived from a persistent collection.
    PersistentCollection,
    /// Externally supplied custom iterator kind.
    Custom(String),
}

impl IteratorKind {
    /// Returns the capability ID, or `None` if it does not apply.
    pub fn capability_id(&self) -> Option<&'static str> {
        match self {
            IteratorKind::ArrayLike => Some("iter.array"),
            IteratorKind::BuiltinIter => Some("iter.builtin"),
            IteratorKind::OptionLike => Some("iter.option"),
            IteratorKind::ResultLike => Some("iter.result"),
            IteratorKind::PersistentCollection => Some("iter.persistent_collection"),
            IteratorKind::Custom(_) => None,
        }
    }

    /// Returns the default stage requirement.
    pub fn default_requirement(&self) -> StageRequirement {
        match self {
            IteratorKind::ArrayLike => StageRequirement::Exact("stable"),
            IteratorKind::PersistentCollection => StageRequirement::Exact("stable"),
            _ => StageRequirement::AtLeast("beta"),
        }
    }

    /// Returns the default actual stage.
    pub fn default_actual(&self) -> &'static str {
        match self {
            IteratorKind::ArrayLike => "stable",
            IteratorKind::BuiltinIter | IteratorKind::OptionLike | IteratorKind::ResultLike => {
                "beta"
            }
            IteratorKind::PersistentCollection => "stable",
            IteratorKind::Custom(_) => "unknown",
        }
    }

    /// Returns the kind as a string.
    pub fn as_str(&self) -> Cow<'_, str> {
        match self {
            IteratorKind::ArrayLike => Cow::Borrowed("array_like"),
            IteratorKind::BuiltinIter => Cow::Borrowed("builtin_iter"),
            IteratorKind::OptionLike => Cow::Borrowed("option_like"),
            IteratorKind::ResultLike => Cow::Borrowed("result_like"),
            IteratorKind::Custom(label) => Cow::Owned(format!("custom:{label}")),
            IteratorKind::PersistentCollection => Cow::Borrowed("persistent_collection"),
        }
    }
}

/// Stage and capability information.
#[derive(Debug, Clone)]
pub struct IteratorStageProfile {
    /// Required stage.
    requirement: StageRequirement,
    /// Actual stage.
    actual: &'static str,
    /// Required capability ID.
    capability: Option<&'static str>,
    /// Iterator kind.
    kind: IteratorKind,
}

impl IteratorStageProfile {
    /// Builds stage information using the defaults.
    pub fn for_kind(kind: IteratorKind) -> Self {
        let requirement = kind.default_requirement();
        let actual = kind.default_actual();
        let capability = kind.capability_id();
        Self {
            requirement,
            actual,
            capability,
            kind,
        }
    }

    /// Overrides the stage requirement.
    pub fn with_requirement(mut self, requirement: StageRequirement) -> Self {
        self.requirement = requirement;
        self
    }

    /// Sets the actual stage.
    pub fn with_actual(mut self, actual: &'static str) -> Self {
        self.actual = actual;
        self
    }

    /// Builds keys for diagnostics and auditing.
    pub fn snapshot(&self, source: impl Into<String>) -> IteratorStageSnapshot {
        IteratorStageSnapshot {
            required: self.requirement.descriptor(),
            actual: self.actual,
            capability: self.capability,
            kind: self.kind.as_str().into_owned(),
            source: source.into(),
        }
    }
}

/// Data for copying stage information into a `Diagnostic` or `AuditEnvelope`.
#[derive(Debug, Clone)]
pub struct IteratorStageSnapshot {
    /// Required stage information.
    pub required: StageRequirementDescriptor,
    /// Actual stage.
    pub actual: &'static str,
    /// Capability ID.
    pub capability: Option<&'static str>,
    /// Iterator kind label.
    pub kind: String,
    /// Source identifier.
    pub source: String,
}

/// Set of effects and their counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectSet {
    /// Effect bits.
    bits: u16,
    /// Additional memory bytes recorded.
    mem_bytes: usize,
    /// Number of predicate calls.
    predicate_calls: usize,
    /// Number of reference-counting operations.
    rc_ops: usize,
    /// Number of clock API calls.
    time_calls: usize,
    /// Number of blocking I/O calls.
    io_blocking_ops: usize,
    /// Number of async I/O events.
    io_async_ops: usize,
    /// Number of filesystem sync calls.
    fs_sync_ops: usize,
    /// Number of security events.
    security_events: usize,
}

impl EffectSet {
    const MUT_BIT: u16 = 0b0000_0001;
    const MEM_BIT: u16 = 0b0000_0010;
    const DEBUG_BIT: u16 = 0b0000_0100;
    const PENDING_BIT: u16 = 0b0000_1000;
    const AUDIT_BIT: u16 = 0b0001_0000;
    const CELL_BIT: u16 = 0b0010_0000;
    const RC_BIT: u16 = 0b0100_0000;
    const IO_BIT: u16 = 0b1000_0000;
    const TRANSFER_BIT: u16 = 0b1_0000_0000;
    const UNICODE_BIT: u16 = 0b10_0000_0000;
    const TIME_BIT: u16 = 0b100_0000_0000;
    const IO_BLOCKING_BIT: u16 = 0b1000_0000_0000;
    const IO_ASYNC_BIT: u16 = 0b1_0000_0000_0000;
    const SECURITY_BIT: u16 = 0b10_0000_0000_0000;
    const FS_SYNC_BIT: u16 = 0b100_0000_0000_0000;

    /// Initial value with no recorded effects.
    pub const PURE: Self = Self {
        bits: 0,
        mem_bytes: 0,
        predicate_calls: 0,
        rc_ops: 0,
        time_calls: 0,
        io_blocking_ops: 0,
        io_async_ops: 0,
        fs_sync_ops: 0,
        security_events: 0,
    };

    /// Records a mutation effect.
    pub fn mark_mut(&mut self) {
        self.bits |= Self::MUT_BIT;
    }

    /// Records a cell operation effect.
    pub fn mark_cell(&mut self) {
        self.bits |= Self::CELL_BIT;
    }

    /// Records a reference-counting effect.
    pub fn mark_rc(&mut self) {
        self.bits |= Self::RC_BIT;
        self.rc_ops = self.rc_ops.saturating_add(1);
    }

    /// Records a reference-count release effect.
    pub fn release_rc(&mut self) {
        self.bits |= Self::RC_BIT;
    }

    /// Records a memory allocation effect.
    pub fn mark_mem(&mut self) {
        self.bits |= Self::MEM_BIT;
    }

    /// Records a debug effect.
    pub fn mark_debug(&mut self) {
        self.bits |= Self::DEBUG_BIT;
    }

    /// Records a pending effect.
    pub fn mark_pending(&mut self) {
        self.bits |= Self::PENDING_BIT;
    }

    /// Records an audit effect.
    pub fn mark_audit(&mut self) {
        self.bits |= Self::AUDIT_BIT;
    }

    /// Records an I/O effect.
    pub fn mark_io(&mut self) {
        self.bits |= Self::IO_BIT;
    }

    /// Records a blocking I/O effect.
    pub fn mark_io_blocking(&mut self) {
        self.record_io_blocking_calls(1);
    }

    /// Records the number of blocking I/O calls.
    pub fn record_io_blocking_calls(&mut self, calls: usize) {
        if calls == 0 {
            return;
        }
        self.io_blocking_ops = self.io_blocking_ops.saturating_add(calls);
        self.bits |= Self::IO_BLOCKING_BIT;
        self.mark_io();
    }

    /// Records an async I/O effect.
    pub fn mark_io_async(&mut self) {
        self.record_io_async_events(1);
    }

    /// Records the number of async I/O events.
    pub fn record_io_async_events(&mut self, events: usize) {
        if events == 0 {
            return;
        }
        self.io_async_ops = self.io_async_ops.saturating_add(events);
        self.bits |= Self::IO_ASYNC_BIT;
        self.mark_io();
    }

    /// Records a transfer effect.
    pub fn mark_transfer(&mut self) {
        self.bits |= Self::TRANSFER_BIT;
    }

    /// Records a Unicode operation effect.
    pub fn mark_unicode(&mut self) {
        self.bits |= Self::UNICODE_BIT;
    }

    /// Records a filesystem sync effect.
    pub fn mark_fs_sync(&mut self) {
        self.record_fs_sync_calls(1);
    }

    /// Records the number of filesystem sync calls.
    pub fn record_fs_sync_calls(&mut self, calls: usize) {
        if calls == 0 {
            return;
        }
        self.fs_sync_ops = self.fs_sync_ops.saturating_add(calls);
        self.bits |= Self::FS_SYNC_BIT;
        self.mark_io_blocking();
    }

    /// Records a time effect.
    pub fn mark_time(&mut self) {
        self.bits |= Self::TIME_BIT;
    }

    /// Records a security effect.
    pub fn mark_security(&mut self) {
        self.record_security_events(1);
    }

    /// Records the number of security events.
    pub fn record_security_events(&mut self, events: usize) {
        if events == 0 {
            return;
        }
        self.security_events = self.security_events.saturating_add(events);
        self.bits |= Self::SECURITY_BIT;
    }

    /// Increments the predicate call count by one.
    pub fn record_predicate_call(&mut self) {
        self.predicate_calls = self.predicate_calls.saturating_add(1);
    }

    /// Records memory usage.
    pub fn record_mem_bytes(&mut self, bytes: usize) {
        self.mem_bytes = self.mem_bytes.saturating_add(bytes);
    }

    /// Adds several predicate calls to the count.
    pub fn record_predicate_calls(&mut self, calls: usize) {
        self.predicate_calls = self.predicate_calls.saturating_add(calls);
    }

    /// Records several reference-counting operations.
    pub fn record_rc_ops(&mut self, ops: usize) {
        self.rc_ops = self.rc_ops.saturating_add(ops);
    }

    /// Records the number of clock API calls.
    pub fn record_time_calls(&mut self, calls: usize) {
        if calls == 0 {
            return;
        }
        self.time_calls = self.time_calls.saturating_add(calls);
        self.mark_time();
    }

    /// Increments the clock API call count by one.
    pub fn record_time_call(&mut self) {
        self.record_time_calls(1);
    }

    /// Returns the effect set with `mut` recorded.
    pub fn with_mut(self) -> Self {
        Self {
            bits: self.bits | Self::MUT_BIT,
            mem_bytes: self.mem_bytes,
            predicate_calls: self.predicate_calls,
            rc_ops: self.rc_ops,
            time_calls: self.time_calls,
            io_blocking_ops: self.io_blocking_ops,
            io_async_ops: self.io_async_ops,
            fs_sync_ops: self.fs_sync_ops,
            security_events: self.security_events,
        }
    }

    /// Returns the effect set with `mem` recorded.
    pub fn with_mem(self) -> Self {
        Self {
            bits: self.bits | Self::MEM_BIT,
            mem_bytes: self.mem_bytes,
            predicate_calls: self.predicate_calls,
            rc_ops: self.rc_ops,
            time_calls: self.time_calls,
            io_blocking_ops: self.io_blocking_ops,
            io_async_ops: self.io_async_ops,
            fs_sync_ops: self.fs_sync_ops,
            security_events: self.security_events,
        }
    }

    /// Returns the effect set with `debug` recorded.
    pub fn with_debug(self) -> Self {
        Self {
            bits: self.bits | Self::DEBUG_BIT,
            mem_bytes: self.mem_bytes,
            predicate_calls: self.predicate_calls,
            rc_ops: self.rc_ops,
            time_calls: self.time_calls,
            io_blocking_ops: self.io_blocking_ops,
            io_async_ops: self.io_async_ops,
            fs_sync_ops: self.fs_sync_ops,
            security_events: self.security_events,
        }
    }

    /// Returns the effect set with `pending` recorded.
    pub fn with_pending(self) -> Self {
        Self {
            bits: self.bits | Self::PENDING_BIT,
            mem_bytes: self.mem_bytes,
            predicate_calls: self.predicate_calls,
            rc_ops: self.rc_ops,
            time_calls: self.time_calls,
            io_blocking_ops: self.io_blocking_ops,
            io_async_ops: self.io_async_ops,
            fs_sync_ops: self.fs_sync_ops,
            security_events: self.security_events,
        }
    }

    /// Returns the effect set with the predicate call count increased.
    pub fn with_predicate_calls(mut self, calls: usize) -> Self {
        self.predicate_calls = self.predicate_calls.saturating_add(calls);
        self
    }

    /// Returns the predicate call count.
    pub fn predicate_calls(self) -> usize {
        self.predicate_calls
    }

    /// Returns the effect set with memory usage increased.
    pub fn with_mem_bytes(mut self, bytes: usize) -> Self {
        self.mem_bytes = self.mem_bytes.saturating_add(bytes);
        self
    }

    /// Returns the recorded memory usage.
    pub fn mem_bytes(self) -> usize {
        self.mem_bytes
    }

    /// Combines two effect sets.
    pub fn union(self, other: Self) -> Self {
        Self {
            bits: self.bits | other.bits,
            mem_bytes: self.mem_bytes.saturating_add(other.mem_bytes),
            predicate_calls: self.predicate_calls.saturating_add(other.predicate_calls),
            rc_ops: self.rc_ops.saturating_add(other.rc_ops),
            time_calls: self.time_calls.saturating_add(other.time_calls),
            io_blocking_ops: self.io_blocking_ops.saturating_add(other.io_blocking_ops),
            io_async_ops: self.io_async_ops.saturating_add(other.io_async_ops),
            fs_sync_ops: self.fs_sync_ops.saturating_add(other.fs_sync_ops),
            security_events: self.security_events.saturating_add(other.security_events),
        }
    }

    /// Merges `EffectLabels` into the `EffectSet`.
    pub fn merge_labels(&mut self, labels: EffectLabels) {
        if labels.mem {
            self.mark_mem();
        }
        if labels.mutating {
            self.mark_mut();
        }
        if labels.debug {
            self.mark_debug();
        }
        if labels.async_pending {
            self.mark_pending();
        }
        if labels.audit {
            self.mark_audit();
        }
        if labels.cell {
            self.mark_cell();
        }
        if labels.rc || labels.rc_ops > 0 {
            self.bits |= Self::RC_BIT;
        }
        if labels.io {
            self.mark_io();
        }
        if labels.io_blocking_calls > 0 {
            self.record_io_blocking_calls(labels.io_blocking_calls);
        } else if labels.io_blocking {
            self.mark_io_blocking();
        }
        if labels.io_async_calls > 0 {
            self.record_io_async_events(labels.io_async_calls);
        } else if labels.io_async {
            self.mark_io_async();
        }
        if labels.transfer {
            self.mark_transfer();
        }
        if labels.fs_sync_calls > 0 {
            self.record_fs_sync_calls(labels.fs_sync_calls);
        } else if labels.fs_sync {
            self.mark_fs_sync();
        }
        if labels.unicode {
            self.mark_unicode();
        }
        if labels.time {
            self.mark_time();
        }
        if labels.security_events > 0 {
            self.record_security_events(labels.security_events);
        } else if labels.security {
            self.mark_security();
        }

        self.record_mem_bytes(labels.mem_bytes);
        self.record_predicate_calls(labels.predicate_calls);
        self.record_rc_ops(labels.rc_ops);
        self.record_time_calls(labels.time_calls);
    }

    /// Whether the set includes a `write` effect.
    pub fn contains_mut(self) -> bool {
        self.bits & Self::MUT_BIT != 0
    }

    /// Whether the set includes a `mem` effect.
    pub fn contains_mem(self) -> bool {
        self.bits & Self::MEM_BIT != 0
    }

    /// Whether the set includes a `debug` effect.
    pub fn contains_debug(self) -> bool {
        self.bits & Self::DEBUG_BIT != 0
    }

    /// Whether the set includes a `pending` effect.
    pub fn contains_pending(self) -> bool {
        self.bits & Self::PENDING_BIT != 0
    }

    /// Whether the set includes an `audit` effect.
    pub fn contains_audit(self) -> bool {
        self.bits & Self::AUDIT_BIT != 0
    }

    /// Whether the set includes a `cell` effect.
    pub fn contains_cell(self) -> bool {
        self.bits & Self::CELL_BIT != 0
    }

    /// Whether the set includes an `rc` effect.
    pub fn contains_rc(self) -> bool {
        self.bits & Self::RC_BIT != 0
    }

    /// Whether the set includes an `io` effect.
    pub fn contains_io(self) -> bool {
        self.bits & Self::IO_BIT != 0
    }

    /// Whether the set includes an `io_blocking` effect.
    pub fn contains_io_blocking(self) -> bool {
        self.bits & Self::IO_BLOCKING_BIT != 0
    }

    /// Whether the set includes an `io_async` effect.
    pub fn contains_io_async(self) -> bool {
        self.bits & Self::IO_ASYNC_BIT != 0
    }

    /// Whether the set includes a `transfer` effect.
    pub fn contains_transfer(self) -> bool {
        self.bits & Self::TRANSFER_BIT != 0
    }

    /// Whether the set includes a `unicode` effect.
    pub fn contains_unicode(self) -> bool {
        self.bits & Self::UNICODE_BIT != 0
    }

    /// Whether the set includes a `time` effect.
    pub fn contains_time(self) -> bool {
        self.bits & Self::TIME_BIT != 0
    }

    /// Whether the set includes a `security` effect.
    pub fn contains_security(self) -> bool {
        self.bits & Self::SECURITY_BIT != 0
    }

    /// Whether the set includes an `fs_sync` effect.
    pub fn contains_fs_sync(self) -> bool {
        self.bits & Self::FS_SYNC_BIT != 0
    }

    /// Converts the effect set to its label representation.
    pub fn to_labels(self) -> EffectLabels {
        EffectLabels {
            mem: self.contains_mem(),
            mutating: self.contains_mut(),
            debug: self.contains_debug(),
            async_pending: self.contains_pending(),
            audit: self.contains_audit(),
            cell: self.contains_cell(),
            rc: self.contains_rc(),
            unicode: self.contains_unicode(),
            io: self.contains_io(),
            io_blocking: self.contains_io_blocking(),
            io_async: self.contains_io_async(),
            security: self.contains_security(),
            fs_sync: self.contains_fs_sync(),
            transfer: self.contains_transfer(),
            time: self.contains_time(),
            mem_bytes: self.mem_bytes,
            predicate_calls: self.predicate_calls,
            rc_ops: self.rc_ops,
            time_calls: self.time_calls,
            io_blocking_calls: self.io_blocking_ops,
            io_async_calls: self.io_async_ops,
            fs_sync_calls: self.fs_sync_ops,
            security_events: self.security_events,
        }
    }
}

/// Effect labels passed to `collect-iterator-audit-metrics.py`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectLabels {
    /// Whether memory was allocated.
    pub mem: bool,
    /// Whether a mutation occurred.
    pub mutating: bool,
    /// Whether a debug effect occurred.
    pub debug: bool,
    /// Whether a pending effect occurred.
    pub async_pending: bool,
    /// Whether an audit effect occurred.
    pub audit: bool,
    /// Whether a cell operation occurred.
    pub cell: bool,
    /// Whether a reference-counting operation occurred.
    pub rc: bool,
    /// Whether Unicode analysis occurred.
    pub unicode: bool,
    /// Whether an I/O effect occurred.
    pub io: bool,
    /// Whether blocking I/O occurred.
    pub io_blocking: bool,
    /// Whether async I/O occurred.
    pub io_async: bool,
    /// Whether a security effect occurred.
    pub security: bool,
    /// Whether a transfer effect occurred.
    pub transfer: bool,
    /// Whether a filesystem sync effect occurred.
    pub fs_sync: bool,
    /// Memory usage in bytes.
    pub mem_bytes: usize,
    /// Number of predicate calls.
    pub predicate_calls: usize,
    /// Number of reference-counting operations.
    pub rc_ops: usize,
    /// Whether a time effect occurred.
    pub time: bool,
    /// Number of clock API calls.
    pub time_calls: usize,
    /// Number of blocking I/O calls.
    pub io_blocking_calls: usize,
    /// Number of async I/O events.
    pub io_async_calls: usize,
    /// Number of filesystem sync calls.
    pub fs_sync_calls: usize,
    /// Number of security events.
    pub security_events: usize,
}

/// Internal driver for `Iter`.
type IterStepper<T> = dyn FnMut(&mut EffectSet) -> IterStep<T> + Send + 'static;

pub(crate) enum IterDriver<T> {
    /// Consumes a fixed sequence of values.
    Static(VecDeque<T>),
    /// Delegates to a step function.
    Stepper(Box<IterStepper<T>>),
    /// Empty driver.
    Empty,
}

impl<T> fmt::Debug for IterDriver<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Static(_) => f.write_str("IterDriver::Static(..)"),
            Self::Stepper(_) => f.write_str("IterDriver::Stepper(..)"),
            Self::Empty => f.write_str("IterDriver::Empty"),
        }
    }
}

impl<T> IterDriver<T> {
    /// Creates a fixed-sequence driver from a `Vec`.
    pub(crate) fn from_vec(vec: Vec<T>) -> Self {
        Self::Static(VecDeque::from(vec))
    }

    /// Creates a driver from a step function.
    pub(crate) fn stepper<F>(f: F) -> Self
    where
        F: FnMut(&mut EffectSet) -> IterStep<T> + Send + 'static,
    {
        Self::Stepper(Box::new(f))
    }

    /// Produces the next step.
    fn next_step(&mut self, effects: &mut EffectSet) -> IterStep<T> {
        match self {
            IterDriver::Static(buffer) => buffer
                .pop_front()
                .map(IterStep::Ready)
                .unwrap_or(IterStep::Finished),
            IterDriver::Stepper(stepper) => (stepper)(effects),
            IterDriver::Empty => IterStep::Finished,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::collectors::{CollectErrorKind, List};

    fn iterator_error_iter() -> Iter<i64> {
        let stage = IteratorStageProfile::for_kind(IteratorKind::BuiltinIter);
        let driver = IterDriver::stepper(|_effects| {
            IterStep::Error(IterError::buffer_overflow(4, BufferStrategy::DropOldest))
        });
        let seed = IterSeed::new(
            "iter.tests.iterator_error",
            stage.clone(),
            driver,
            EffectSet::PURE,
        );
        Iter::from_seed(seed)
    }

    #[test]
    fn collect_vec_propagates_iterator_errors() {
        let iter = iterator_error_iter();
        let err = iter
            .collect_vec()
            .expect_err("iterator error should propagate to collector");
        assert!(
            matches!(err.kind(), CollectErrorKind::IteratorFailure),
            "expected iterator failure, got {:?}",
            err.kind()
        );
    }

    #[test]
    fn consecutive_pending_polls_report_typed_error_at_configured_budget() {
        let stage = IteratorStageProfile::for_kind(IteratorKind::BuiltinIter);
        let polls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let observed = Arc::clone(&polls);
        let driver = IterDriver::stepper(move |_effects| {
            observed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            IterStep::<i64>::Pending
        });
        let seed = IterSeed::new("iter.tests.pending", stage, driver, EffectSet::PURE);
        let iter = Iter::from_seed(seed).with_pending_poll_budget(3);

        assert!(matches!(iter.next_step(), IterStep::Pending));
        assert!(matches!(iter.next_step(), IterStep::Pending));
        assert!(matches!(
            iter.next_step(),
            IterStep::Error(IterError::PendingBudgetExceeded { polls: 3 })
        ));
        assert_eq!(polls.load(std::sync::atomic::Ordering::SeqCst), 3);
    }

    #[cfg(feature = "numeric")]
    #[test]
    fn ensure_numeric_metrics_stage_reports_capability_error() {
        let error = super::ensure_numeric_metrics_stage(
            crate::StageRequirement::Exact(crate::StageId::Beta),
            "iter.tests.collect_numeric",
        )
        .expect_err("beta requirement should fail for metrics");
        assert!(
            matches!(error.kind(), CollectErrorKind::CapabilityDenied),
            "expected capability denied error, got {:?}",
            error.kind()
        );
    }

    #[test]
    fn std_collections_first_gate_iter_pipeline_root() {
        let range = Iter::range(0, 4, 1)
            .collect_list()
            .expect("range should collect");
        let (range_list, _) = range.into_parts();
        assert_eq!(range_list.to_vec(), vec![0, 1, 2, 3, 4]);

        let window = Iter::from_list(vec![1_i64, 2, 3, 4])
            .map(|value| value + 1)
            .filter(|value| *value > 2)
            .drop(1)
            .take(2)
            .collect_list()
            .expect("window should collect");
        let (window_list, _) = window.into_parts();
        assert_eq!(window_list.to_vec(), vec![4, 5]);

        let zipped = Iter::from_list(vec![1_i64, 2, 3, 4])
            .map(|value| value + 1)
            .filter(|value| *value > 2)
            .drop(1)
            .take(2)
            .zip(Iter::from_list(vec![
                "four".to_string(),
                "five".to_string(),
            ]))
            .collect_list()
            .expect("zip should collect");
        let (zipped_list, _) = zipped.into_parts();
        assert_eq!(
            zipped_list.to_vec(),
            vec![(4, "four".to_string()), (5, "five".to_string())]
        );

        let total = Iter::from_list(vec![1_i64, 2, 3, 4])
            .try_fold(0_i64, |acc, value| Ok::<i64, &'static str>(acc + value))
            .expect("try_fold should succeed");
        assert_eq!(total, 10);

        let base = List::from_vec(vec![1_i64, 2, 3, 4]);
        let collected = Iter::from_list(base.to_vec())
            .collect_list()
            .expect("collect_list should preserve list values");
        let (collected_list, _) = collected.into_parts();
        assert_eq!(collected_list.to_vec(), vec![1, 2, 3, 4]);
    }
}
