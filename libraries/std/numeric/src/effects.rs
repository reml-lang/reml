//! Side effect tracking for `std.math`.
//!
//! Records effects such as allocation in a thread-local `EffectSet`
//! that can be read and reset on demand.

use std::cell::Cell;

use crate::prelude::iter::EffectSet;

thread_local! {
    /// Thread-local effect storage.
    static NUMERIC_EFFECTS: Cell<EffectSet> = const { Cell::new(EffectSet::PURE) };
}

/// Records `effect {mem}` when memory is allocated.
pub(crate) fn record_mem_copy(bytes: usize) {
    if bytes == 0 {
        return;
    }
    NUMERIC_EFFECTS.with(|slot| {
        let mut current = slot.get();
        current.mark_mem();
        current.record_mem_bytes(bytes);
        slot.set(current);
    });
}

/// Returns and clears the recorded effects.
pub(crate) fn take_recorded_effects() -> EffectSet {
    NUMERIC_EFFECTS.with(|slot| {
        let effects = slot.get();
        slot.set(EffectSet::PURE);
        effects
    })
}
