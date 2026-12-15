//! Tracks active keys and roots and records memo keys and marks added during seed growth.
//! ParseState owns the sets, and the operations remain visible within the original parent module.

use super::{LeftRecursionStrategy, MemoKey, MemoTable, ParseState, ParserId};
use std::collections::HashSet;

impl ParseState {
    /// Checks whether the same key is active.
    pub(super) fn left_recursion_active(&self, key: MemoKey) -> bool {
        self.active_parsers.contains(&key)
    }

    /// Registers a left-recursion root.
    pub(super) fn register_left_recursion_root(&mut self, id: ParserId) {
        // Auto mode treats only rules with detected direct left recursion as roots.
        self.left_recursion_auto_roots.insert(id);
    }

    /// Checks whether left recursion is allowed.
    pub(super) fn left_recursion_allowed(&self, id: ParserId) -> bool {
        allowed_by_roots(
            &self.left_recursion_roots,
            &self.left_recursion_auto_roots,
            self.run_config.left_recursion,
            id,
        )
    }

    /// Records an active parser.
    pub(super) fn enter_parser(&mut self, key: MemoKey) {
        self.active_parsers.insert(key);
    }

    /// Removes the active parser marker.
    pub(super) fn exit_parser(&mut self, key: MemoKey) {
        self.active_parsers.remove(&key);
    }

    /// Records the starting position for tracking left-recursion memo entries.
    pub(super) fn push_left_recursion_memo_mark(&mut self) {
        MemoMarkTrace {
            keys: &mut self.left_recursion_memo_keys,
            marks: &mut self.left_recursion_memo_marks,
        }
        .push();
    }

    /// Rewinds the left-recursion tracking position.
    pub(super) fn pop_left_recursion_memo_mark(&mut self) {
        MemoMarkTrace {
            keys: &mut self.left_recursion_memo_keys,
            marks: &mut self.left_recursion_memo_marks,
        }
        .pop();
    }

    /// Discards left-recursion memo entries added after the mark.
    pub(super) fn clear_left_recursion_memos_since_mark(&mut self) {
        MemoMarkTrace {
            keys: &mut self.left_recursion_memo_keys,
            marks: &mut self.left_recursion_memo_marks,
        }
        .clear_since_mark(&mut self.memo);
    }

    /// Records a memo key during left-recursion processing.
    pub(super) fn record_left_recursion_memo(&mut self, key: MemoKey) {
        if let (Some(&root), Some(_mark)) = (
            self.left_recursion_roots.last(),
            self.left_recursion_memo_marks.last(),
        ) {
            if key.0 != root {
                self.left_recursion_memo_keys.push(key);
            }
        }
    }
}

/// Checks explicit roots and Auto selection using only their fields.
fn allowed_by_roots(
    roots: &[ParserId],
    auto_roots: &HashSet<ParserId>,
    strategy: LeftRecursionStrategy,
    id: ParserId,
) -> bool {
    // During seed growth, explicit roots take precedence. If none are set, use run_config.
    if !roots.is_empty() {
        return roots.contains(&id);
    }
    match strategy {
        LeftRecursionStrategy::On => true,
        LeftRecursionStrategy::Auto => auto_roots.contains(&id),
        LeftRecursionStrategy::Off => false,
    }
}

/// Borrows mark and key state only during the operation, keeping ownership of the table and tracking data outside.
struct MemoMarkTrace<'a> {
    keys: &'a mut Vec<MemoKey>,
    marks: &'a mut Vec<usize>,
}

impl MemoMarkTrace<'_> {
    fn push(&mut self) {
        let mark = self.keys.len();
        self.marks.push(mark);
    }

    fn pop(&mut self) {
        if let Some(mark) = self.marks.pop() {
            if self.keys.len() > mark {
                self.keys.truncate(mark);
            }
        }
    }

    fn clear_since_mark(&mut self, memo: &mut MemoTable) {
        if let Some(&mark) = self.marks.last() {
            for key in self.keys[mark..].iter() {
                memo.remove(key);
            }
            self.keys.truncate(mark);
        }
    }
}

#[cfg(test)]
#[path = "left_recursion_state_tests.rs"]
mod tests;
