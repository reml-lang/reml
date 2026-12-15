//! Tracks text effects and audit metadata in thread-local storage.
//!
//! Collects effects and audit metadata from text API calls for retrieval,
//! merging, or clearing as needed.

use std::cell::Cell;

use crate::prelude::iter::EffectSet;
use serde_json::{Map as JsonMap, Value};

use super::{diagnostics, GraphemeStats};

thread_local! {
    /// Thread-local storage for text effects.
    static TEXT_EFFECTS: Cell<EffectSet> = const { Cell::new(EffectSet::PURE) };
}

/// Records `effect {mem}` for a memory copy.
///
/// A zero-byte copy leaves the effect state unchanged.
pub(crate) fn record_mem_copy(bytes: usize) {
    if bytes == 0 {
        return;
    }
    TEXT_EFFECTS.with(|slot| {
        let mut current = slot.get();
        current.mark_mem();
        current.record_mem_bytes(bytes);
        slot.set(current);
    });
}

/// Returns and clears the recorded effects.
///
/// Takes only the current thread's effects and resets them.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn take_recorded_effects() -> EffectSet {
    TEXT_EFFECTS.with(|slot| {
        let effects = slot.get();
        slot.set(EffectSet::PURE);
        effects
    })
}

/// Merges effects measured by another module.
pub(crate) fn merge_effects(extra: EffectSet) {
    if extra == EffectSet::PURE {
        return;
    }
    TEXT_EFFECTS.with(|slot| {
        let mut current = slot.get();
        current = current.union(extra);
        slot.set(current);
    });
}

/// Records a zero-copy transfer.
pub(crate) fn record_transfer() {
    TEXT_EFFECTS.with(|slot| {
        let mut current = slot.get();
        current.mark_transfer();
        slot.set(current);
    });
}

/// Records a Unicode conversion event.
///
/// Accepts `bytes` for future statistics. The current event does not use it.
pub(crate) fn record_unicode_event(bytes: usize) {
    let _ = bytes;
    TEXT_EFFECTS.with(|slot| {
        let mut current = slot.get();
        current.mark_unicode();
        slot.set(current);
    });
}

/// Records an audit logging effect.
///
/// Used by operations such as `log_grapheme_stats`.
pub(crate) fn record_audit_event() {
    TEXT_EFFECTS.with(|slot| {
        let mut current = slot.get();
        current.mark_audit();
        slot.set(current);
    });
}

/// Records `effect {audit}` with audit metadata.
///
/// Appends metadata derived from `stats` to the queue.
pub(crate) fn record_audit_event_with_metadata(stats: &GraphemeStats) {
    record_audit_event();
    let metadata = build_grapheme_stats_metadata(stats);
    reml_runtime_core::text_audit::push(metadata);
}

/// Takes audit metadata for the collector pipeline.
///
/// Merges the queued fragments and consumes them.
pub(crate) fn take_audit_metadata_payload() -> Option<JsonMap<String, Value>> {
    reml_runtime_core::text_audit::take()
}

#[doc(hidden)]
/// Clears audit metadata for tests.
pub fn drain_audit_metadata_for_tests() {
    reml_runtime_core::text_audit::drain();
}

/// Converts grapheme statistics to audit metadata.
fn build_grapheme_stats_metadata(stats: &GraphemeStats) -> JsonMap<String, Value> {
    let mut metadata = JsonMap::new();
    diagnostics::insert_grapheme_stats_metadata(&mut metadata, stats);
    diagnostics::insert_utf8_range_metadata(&mut metadata, 0, stats.total_bytes);
    metadata.insert("collector.effect.audit".into(), Value::Bool(true));
    metadata
}
