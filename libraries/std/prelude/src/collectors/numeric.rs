//! `NumericCollector` implementation with `std.math` effect labels and stage information.

use super::super::iter::{EffectLabels, IterError};
use super::{
    CollectError, CollectErrorKind, CollectOutcome, Collector, CollectorAuditTrail,
    CollectorEffectMarkers, CollectorKind, CollectorStageProfile,
};
use crate::collections::mutable::RuntimeVec;

/// Initial effect labels for a new `NumericCollector`.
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

/// Collector that builds a `RuntimeVec<f64>` from a numeric sequence.
///
/// Returns the collection result and audit details under the `Collector` trait
/// contract, in a [`CollectOutcome`].
///
/// # Examples
///
/// ```
/// use reml_runtime::prelude::collectors::{Collector, NumericCollector};
///
/// let mut collector = NumericCollector::with_capacity(2);
/// collector.push(1.5).unwrap();
/// collector.push(2.25).unwrap();
///
/// let outcome = collector.finish();
/// assert_eq!(outcome.value().as_slice(), &[1.5, 2.25]);
/// ```
///
/// # Errors
///
/// - `iter_error` converts an [`IterError`] into a [`CollectError`].
///
/// # Notes
///
/// - The `CollectOutcome<RuntimeVec<f64>>` takes ownership of the collected values.
/// - Each `push` takes ownership of the value and retains no borrow.
/// - `NumericCollector` can be shared across threads because `f64` is `Send` and `Sync`.
///
/// Effect labels track the amount of memory allocated during collection.
///
/// See also: [`VecCollector`](crate::prelude::collectors::VecCollector)
pub struct NumericCollector {
    /// Numeric buffer being collected.
    values: RuntimeVec<f64>,
    /// Profile carrying the collector's stage information.
    stage_profile: CollectorStageProfile,
    /// Effect labels recorded during collection.
    effects: EffectLabels,
    /// Effect markers recorded during collection.
    markers: CollectorEffectMarkers,
}

impl NumericCollector {
    /// Builds the audit trail.
    fn audit_trail(&self, source: &'static str) -> CollectorAuditTrail {
        CollectorAuditTrail::new(
            CollectorKind::Numeric,
            self.stage_profile.snapshot(source),
            self.effects,
            self.markers,
        )
    }

    /// Records additional allocated memory.
    fn record_mem_bytes(&mut self, elems: usize) {
        if elems == 0 {
            return;
        }
        self.effects.mem = true;
        self.effects.mem_bytes = self
            .effects
            .mem_bytes
            .saturating_add(RuntimeVec::<f64>::bytes_for(elems));
    }
}

impl Collector<f64, CollectOutcome<RuntimeVec<f64>>> for NumericCollector {
    type Error = CollectError;

    fn create() -> Self
    where
        Self: Sized,
    {
        Self {
            values: RuntimeVec::new(),
            stage_profile: CollectorStageProfile::for_kind(CollectorKind::Numeric),
            effects: PURE_EFFECTS,
            markers: CollectorEffectMarkers::default(),
        }
    }

    fn with_capacity(capacity: usize) -> Self
    where
        Self: Sized,
    {
        let mut collector = Self::create();
        if capacity > 0 {
            collector.markers.record_mem_reservation(capacity);
        }
        collector.values = RuntimeVec::with_capacity(capacity);
        collector.record_mem_bytes(capacity);
        collector
    }

    fn push(&mut self, value: f64) -> Result<(), Self::Error> {
        self.values.push(value);
        self.effects.mutating = true;
        self.record_mem_bytes(1);
        Ok(())
    }

    fn reserve(&mut self, additional: usize) -> Result<(), Self::Error> {
        if additional == 0 {
            return Ok(());
        }
        self.values.reserve(additional);
        self.markers.record_reserve(additional);
        self.record_mem_bytes(additional);
        Ok(())
    }

    fn finish(mut self) -> CollectOutcome<RuntimeVec<f64>>
    where
        Self: Sized,
    {
        self.markers.record_finish();
        let audit = self.audit_trail("NumericCollector::finish");
        CollectOutcome::new(self.values, audit)
    }

    fn iter_error(self, error: IterError) -> Self::Error
    where
        Self: Sized,
    {
        let audit = self.audit_trail("NumericCollector::iter_error");
        CollectError::new(
            CollectErrorKind::IteratorFailure,
            "iterator source reported an error during NumericCollector::collect",
            audit,
        )
        .with_detail(format!("{error:?}"))
    }
}
