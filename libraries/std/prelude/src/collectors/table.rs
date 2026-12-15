//! `TableCollector` preserves insertion order and detects duplicate keys.

use std::{fmt::Debug, hash::Hash, mem};

use super::super::iter::{EffectLabels, IterError};
use super::{
    CollectError, CollectErrorKind, CollectOutcome, Collector, CollectorAuditTrail,
    CollectorEffectMarkers, CollectorKind, CollectorStageProfile,
};
/// `Table` type exposed by the collector module.
pub use crate::collections::mutable::Table;

/// Initial effect labels for `TableCollector`.
const TABLE_EFFECTS: EffectLabels = EffectLabels {
    mem: false,
    mutating: true,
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

/// Collector that builds an insertion-ordered `Table`.
///
/// Returns the collection result and audit details under the `Collector` trait
/// contract, in a [`CollectOutcome`].
///
/// # Examples
///
/// ```
/// use reml_runtime::prelude::collectors::{Collector, TableCollector};
///
/// let mut collector = TableCollector::create();
/// collector.push(("first", 1)).unwrap();
/// collector.push(("second", 2)).unwrap();
///
/// let outcome = collector.finish();
/// assert_eq!(outcome.value().get(&"first"), Some(&1));
/// ```
///
/// # Errors
///
/// - A `push` with an existing key returns [`CollectErrorKind::DuplicateKey`].
/// - `iter_error` converts an [`IterError`] into a [`CollectError`].
///
/// # Notes
///
/// - The `CollectOutcome<Table<K, V>>` takes ownership of the collected values.
/// - Each `push` takes ownership of the key and value and retains no borrows.
/// - `Send` and `Sync` depend on the corresponding traits on `K` and `V`.
///
/// Effect labels track the amount of memory allocated during collection.
///
/// See also: [`Table`]
pub struct TableCollector<K, V>
where
    K: Eq + Hash + Clone,
{
    /// Mutable table being collected.
    table: Table<K, V>,
    /// Profile carrying the collector's stage information.
    stage_profile: CollectorStageProfile,
    /// Effect labels recorded during collection.
    effects: EffectLabels,
    /// Effect markers recorded during collection.
    markers: CollectorEffectMarkers,
}

impl<K, V> TableCollector<K, V>
where
    K: Eq + Hash + Clone + Debug,
{
    /// Builds the audit trail.
    fn audit_trail(&self, source: &'static str) -> CollectorAuditTrail {
        CollectorAuditTrail::new(
            CollectorKind::Table,
            self.stage_profile.snapshot(source),
            self.effects,
            self.markers,
        )
    }

    /// Builds a `CollectError` for a duplicate key.
    fn duplicate_error(&self, key: &K) -> CollectError {
        CollectError::new(
            CollectErrorKind::DuplicateKey,
            format!("duplicate key: {key:?}"),
            self.audit_trail("TableCollector::push"),
        )
        .with_error_key(format!("{key:?}"))
    }
}

impl<K, V> Collector<(K, V), CollectOutcome<Table<K, V>>> for TableCollector<K, V>
where
    K: Eq + Hash + Clone + Debug,
{
    type Error = CollectError;

    fn create() -> Self
    where
        Self: Sized,
    {
        Self {
            table: Table::new(),
            stage_profile: CollectorStageProfile::for_kind(CollectorKind::Table),
            effects: TABLE_EFFECTS,
            markers: CollectorEffectMarkers::default(),
        }
    }

    fn with_capacity(capacity: usize) -> Self
    where
        Self: Sized,
    {
        let collector = Self::create();
        let _ = capacity;
        collector
    }

    fn push(&mut self, value: (K, V)) -> Result<(), Self::Error> {
        if self.table.contains_key(&value.0) {
            return Err(self.duplicate_error(&value.0));
        }
        let entry_bytes = mem::size_of::<K>() + mem::size_of::<V>();
        self.effects.mem = true;
        self.effects.mem_bytes = self.effects.mem_bytes.saturating_add(entry_bytes);
        self.table.insert(value.0, value.1);
        Ok(())
    }

    fn finish(mut self) -> CollectOutcome<Table<K, V>>
    where
        Self: Sized,
    {
        self.markers.record_finish();
        let audit = self.audit_trail("TableCollector::finish");
        CollectOutcome::new(self.table, audit)
    }

    fn iter_error(self, error: IterError) -> Self::Error
    where
        Self: Sized,
    {
        let audit = self.audit_trail("TableCollector::iter_error");
        CollectError::new(
            CollectErrorKind::IteratorFailure,
            "iterator source reported an error during TableCollector::collect",
            audit,
        )
        .with_detail(format!("{error:?}"))
    }
}
