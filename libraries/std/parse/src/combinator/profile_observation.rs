//! Counts, projects, and finalizes parser profiles without taking the entire State.
use super::{ParseObserver, ParserProfile, PathBuf, Value};
use serde_json::json;

impl ParseObserver {
    /// Creates an observer from the enable flag and output path.
    pub(super) fn new(enabled: bool, profile_output: Option<PathBuf>) -> Self {
        Self {
            profile: ParserProfile::default(),
            enabled,
            profile_output,
        }
    }

    /// Records a packrat hit.
    pub(super) fn record_packrat_hit(&mut self) {
        increment(self.enabled, &mut self.profile.packrat_hits);
    }

    /// Records a packrat miss.
    pub(super) fn record_packrat_miss(&mut self) {
        increment(self.enabled, &mut self.profile.packrat_misses);
    }

    /// Records a backtrack.
    pub(super) fn record_backtrack(&mut self) {
        increment(self.enabled, &mut self.profile.backtracks);
    }

    /// Records a recovery.
    pub(super) fn record_recovery(&mut self) {
        increment(self.enabled, &mut self.profile.recoveries);
    }

    /// Records a left-recursion guard hit.
    pub(super) fn record_left_recursion_guard(&mut self) {
        increment(self.enabled, &mut self.profile.left_recursion_guard_hits);
    }

    /// Finalizes the collected profile.
    pub(super) fn finalize(
        mut self,
        memo_entries: usize,
    ) -> Option<(ParserProfile, Option<PathBuf>)> {
        if !self.enabled {
            return None;
        }
        self.profile.memo_entries = memo_entries;
        Some((self.profile, self.profile_output))
    }
}

fn increment(enabled: bool, counter: &mut u64) {
    if enabled {
        *counter = counter.saturating_add(1);
    }
}

pub(super) fn to_json(profile: &ParserProfile) -> Value {
    json!({
        "packrat_hits": profile.packrat_hits,
        "packrat_misses": profile.packrat_misses,
        "backtracks": profile.backtracks,
        "recoveries": profile.recoveries,
        "left_recursion_guard_hits": profile.left_recursion_guard_hits,
        "memo_entries": profile.memo_entries,
    })
}

#[cfg(test)]
mod tests;
