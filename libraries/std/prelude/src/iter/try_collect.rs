//! Internal helpers for `Iter::try_collect`.
//!
//! Passes values and audit information between an `Iter` and a collector
//! so the audit trail is preserved on failure.

use super::{Iter, TryCollectError};
use crate::audit::AuditEnvelope;
use crate::prelude::collectors::{CollectError, CollectFailure, CollectOutcome, Collector};
use std::marker::PhantomData;

/// Adapter that handles collection and audit propagation for `Iter::try_collect`.
pub(crate) struct CollectorBridge<'a, Item, ItemError, Col, Value>
where
    Col: Collector<Item, CollectOutcome<Value>, Error = CollectError>,
{
    iter: &'a Iter<Result<Item, ItemError>>,
    collector: Col,
    accepted: u64,
    phantom: PhantomData<Value>,
}

impl<'a, Item, ItemError, Col, Value> CollectorBridge<'a, Item, ItemError, Col, Value>
where
    Col: Collector<Item, CollectOutcome<Value>, Error = CollectError>,
{
    /// Connects the iterator and collector.
    pub fn new(iter: &'a Iter<Result<Item, ItemError>>, collector: Col) -> Self {
        Self {
            iter,
            collector,
            accepted: 0,
            phantom: PhantomData,
        }
    }

    /// Passes a value to the collector and propagates any collection error unchanged.
    pub fn push(&mut self, value: Item) -> Result<(), CollectError> {
        self.collector.push(value)?;
        self.accepted = self.accepted.saturating_add(1);
        Ok(())
    }

    pub fn finalize(self) -> CollectOutcome<Value> {
        let mut outcome = self.collector.finish();
        outcome.audit_mut().items_accepted = Some(self.accepted);
        self.iter.merge_collector_audit(outcome.audit());
        outcome
    }

    pub fn failure(
        self,
        error: TryCollectError<ItemError, CollectError>,
    ) -> CollectFailure<TryCollectError<ItemError, CollectError>> {
        let mut audit = match &error {
            TryCollectError::Collector(error) => {
                self.iter.merge_collector_audit(error.audit());
                error.audit().clone().into_audit_envelope()
            }
            _ => AuditEnvelope::new(),
        };
        audit.insert_metadata("collector.items_accepted", self.accepted.into());
        CollectFailure { error, audit }
    }
}
