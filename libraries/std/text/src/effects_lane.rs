//! Exposes the effect and audit bridge for the `std.text` facade.
//!
//! Routes public text effect and audit metadata entry points
//! to the internal effects implementation.

use crate::prelude::iter::{EffectLabels, EffectSet};
use serde_json::{Map as JsonMap, Value};

/// Returns and resets effects recorded by the text API.
///
/// Takes only the current thread's effects and resets them.
pub fn take_text_effects_snapshot() -> EffectLabels {
    super::effects::take_recorded_effects().to_labels()
}

/// Records a memory copy effect.
pub(crate) fn record_text_mem_copy(bytes: usize) {
    super::effects::record_mem_copy(bytes);
}

/// Records a Unicode conversion effect.
pub(crate) fn record_text_unicode_event(bytes: usize) {
    super::effects::record_unicode_event(bytes);
}

/// Merges externally collected effects into the recorded set.
pub(crate) fn merge_text_effects(effects: EffectSet) {
    super::effects::merge_effects(effects);
}

#[doc(hidden)]
/// Clears audit metadata for tests.
pub fn take_text_audit_metadata_for_tests() {
    super::effects::drain_audit_metadata_for_tests();
}

#[doc(hidden)]
/// Drains queued audit metadata for tests.
pub fn collect_text_audit_metadata_for_tests() -> Option<JsonMap<std::string::String, Value>> {
    super::effects::take_audit_metadata_payload()
}
