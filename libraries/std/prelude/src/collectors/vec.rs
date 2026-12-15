//! `VecCollector` implementation with `effect {mut, mem}` and stage information.

use super::super::iter::{EffectLabels, IterError};
use super::{
    CollectError, CollectErrorKind, CollectOutcome, Collector, CollectorAuditTrail,
    CollectorEffectMarkers, CollectorKind, CollectorStageProfile,
};
use crate::collections::mutable::vec::error::map_try_reserve_error;
use crate::collections::mutable::RuntimeVec;

/// Initial effect labels for a new `VecCollector`.
const PURE_EFFECTS: EffectLabels = EffectLabels {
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
};

/// Collector that builds a mutable buffer and returns a `RuntimeVec`.
///
/// Returns the collection result and audit details under the `Collector` trait
/// contract, in a [`CollectOutcome`].
///
/// # Examples
///
/// ```
/// use reml_runtime::prelude::collectors::{Collector, VecCollector};
///
/// let mut collector = VecCollector::with_capacity(2);
/// collector.push(10).unwrap();
/// collector.push(20).unwrap();
///
/// let outcome = collector.finish();
/// assert_eq!(outcome.value().as_slice(), &[10, 20]);
/// ```
///
/// # Errors
///
/// - `reserve` returns a `CollectError` if `RuntimeVec::try_reserve` fails.
/// - `iter_error` converts an `IterError` to a `CollectError`.
///
/// # Notes
///
/// - The `CollectOutcome<RuntimeVec<T>>` takes ownership of the collected values.
/// - Each `push` takes ownership of the value and retains no borrow.
/// - The `Send` and `Sync` implementations depend on `T`.
///
/// Tracks allocations and effect labels during collection for auditing.
pub struct VecCollector<T> {
    /// Mutable buffer being collected.
    buffer: RuntimeVec<T>,
    /// Profile carrying the collector's stage information.
    stage_profile: CollectorStageProfile,
    /// Effect labels recorded during collection.
    effects: EffectLabels,
    /// Effect markers recorded during collection.
    markers: CollectorEffectMarkers,
}

impl<T> VecCollector<T> {
    /// Builds the audit trail.
    fn audit_trail(&self, source: &'static str) -> CollectorAuditTrail {
        CollectorAuditTrail::new(
            CollectorKind::Vec,
            self.stage_profile.snapshot(source),
            self.effects,
            self.markers,
        )
    }

    /// Records additional allocated memory.
    fn record_mem_bytes(&mut self, count: usize) {
        if count == 0 {
            return;
        }
        self.effects.mem = true;
        self.effects.mem_bytes = self
            .effects
            .mem_bytes
            .saturating_add(RuntimeVec::<T>::bytes_for(count));
    }

    /// Adjusts the memory estimate to the current buffer size.
    fn ensure_buffer_mem_bytes(&mut self) {
        let len = self.buffer.len();
        if len == 0 {
            return;
        }
        let required = RuntimeVec::<T>::bytes_for(len);
        if self.effects.mem_bytes < required {
            self.effects.mem_bytes = required;
        }
    }
}

impl<T> Collector<T, CollectOutcome<RuntimeVec<T>>> for VecCollector<T> {
    type Error = CollectError;

    fn create() -> Self
    where
        Self: Sized,
    {
        Self {
            buffer: RuntimeVec::new(),
            stage_profile: CollectorStageProfile::for_kind(CollectorKind::Vec),
            effects: PURE_EFFECTS,
            markers: CollectorEffectMarkers::default(),
        }
    }

    fn with_capacity(capacity: usize) -> Self
    where
        Self: Sized,
    {
        let mut collector = Self::create();
        collector.buffer = RuntimeVec::with_capacity(capacity);
        collector.effects.mem = true;
        collector.record_mem_bytes(capacity);
        if capacity > 0 {
            collector.markers.record_mem_reservation(capacity);
        }
        collector
    }

    fn push(&mut self, value: T) -> Result<(), Self::Error> {
        self.buffer.push(value);
        self.effects.mutating = true;
        self.record_mem_bytes(1);
        Ok(())
    }

    fn reserve(&mut self, additional: usize) -> Result<(), Self::Error> {
        if additional == 0 {
            return Ok(());
        }
        self.buffer.try_reserve(additional).map_err(|err| {
            let audit = self.audit_trail("VecCollector::reserve");
            map_try_reserve_error(audit, "VecCollector::reserve", err)
        })?;
        self.effects.mutating = true;
        self.record_mem_bytes(additional);
        self.markers.record_reserve(additional);
        Ok(())
    }

    fn finish(mut self) -> CollectOutcome<RuntimeVec<T>>
    where
        Self: Sized,
    {
        self.markers.record_finish();
        self.effects.mem = true;
        self.ensure_buffer_mem_bytes();
        let audit = self.audit_trail("VecCollector::finish");
        CollectOutcome::new(self.buffer, audit)
    }

    fn iter_error(self, error: IterError) -> Self::Error
    where
        Self: Sized,
    {
        let audit = self.audit_trail("VecCollector::iter_error");
        CollectError::new(
            CollectErrorKind::IteratorFailure,
            "iterator source reported an error during VecCollector::collect",
            audit,
        )
        .with_detail(format!("{error:?}"))
    }
}
