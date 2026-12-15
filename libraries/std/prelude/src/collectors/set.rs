//! Collector implementation for persistent sets.

use std::{fmt::Debug, mem};

use serde::Serialize;

use super::super::iter::{EffectLabels, IterError};
use super::{
    CollectError, CollectErrorKind, CollectOutcome, Collector, CollectorAuditTrail,
    CollectorEffectMarkers, CollectorKind, CollectorStageProfile,
};
use crate::collections::persistent::btree::PersistentSet;

/// Initial effect labels for a new `SetCollector`.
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

/// `Set` type exported by the collector module.
pub type Set<T> = PersistentSet<T>;

/// Collector that builds a persistent set.
///
/// Returns the collection result and audit details under the `Collector` trait
/// contract, in a [`CollectOutcome`].
///
/// # Examples
///
/// ```
/// use reml_runtime::prelude::collectors::{Collector, SetCollector};
///
/// let mut collector = SetCollector::create();
/// collector.push(10).unwrap();
/// collector.push(10).unwrap();
/// collector.push(20).unwrap();
///
/// let outcome = collector.finish();
/// assert_eq!(outcome.value().len(), 2);
/// assert!(outcome.value().contains(&10));
/// ```
///
/// # Errors
///
/// - `iter_error` converts an [`IterError`] into a [`CollectError`].
///
/// # Notes
///
/// - The `CollectOutcome<Set<T>>` takes ownership of the collected values.
/// - Each `push` takes ownership of the value and retains no borrow.
/// - Equal elements share one entry. The earliest value is retained.
/// - The `Send` and `Sync` implementations depend on `T`.
///
/// Effect labels track the amount of memory allocated during collection.
///
/// See also: [`Set`]
pub struct SetCollector<T> {
    /// Persistent set being collected.
    storage: Set<T>,
    /// Profile carrying the collector's stage information.
    stage_profile: CollectorStageProfile,
    /// Effect labels recorded during collection.
    effects: EffectLabels,
    /// Effect markers recorded during collection.
    markers: CollectorEffectMarkers,
}

impl<T: Ord> SetCollector<T> {
    /// Builds the audit trail.
    fn audit_trail(&self, source: &'static str) -> CollectorAuditTrail {
        CollectorAuditTrail::new(
            CollectorKind::Set,
            self.stage_profile.snapshot(source),
            self.effects,
            self.markers,
        )
    }
}

impl<T> Collector<T, CollectOutcome<Set<T>>> for SetCollector<T>
where
    T: Ord + Clone + Debug + Serialize,
{
    type Error = CollectError;

    fn create() -> Self
    where
        Self: Sized,
    {
        Self {
            storage: Set::new(),
            stage_profile: CollectorStageProfile::for_kind(CollectorKind::Set),
            effects: PURE_EFFECTS,
            markers: CollectorEffectMarkers::default(),
        }
    }

    fn with_capacity(_capacity: usize) -> Self
    where
        Self: Sized,
    {
        Self::create()
    }

    fn push(&mut self, value: T) -> Result<(), Self::Error> {
        if self.storage.contains(&value) {
            return Ok(());
        }
        let entry_bytes = mem::size_of::<T>();
        self.effects.mutating = true;
        self.effects.mem = true;
        if entry_bytes > 0 {
            self.effects.mem_bytes = self.effects.mem_bytes.saturating_add(entry_bytes);
        }
        self.storage = self.storage.insert(value);
        Ok(())
    }

    fn finish(mut self) -> CollectOutcome<Set<T>>
    where
        Self: Sized,
    {
        self.markers.record_finish();
        let change_set = Set::new().diff_change_set(&self.storage).ok();
        let audit = self.audit_trail("SetCollector::finish");
        let mut outcome = CollectOutcome::new(self.storage, audit);
        if let Some(change_set) = change_set.as_ref() {
            outcome = outcome.record_change_set(change_set);
        }
        outcome
    }

    fn iter_error(self, error: IterError) -> Self::Error
    where
        Self: Sized,
    {
        let audit = self.audit_trail("SetCollector::iter_error");
        CollectError::new(
            CollectErrorKind::IteratorFailure,
            "iterator source reported an error during SetCollector::collect",
            audit,
        )
        .with_detail(format!("{error:?}"))
    }
}
