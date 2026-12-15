//! Type-erased storage and typed operations for memoized values and seeds.
//! ParseState retains ownership and the public table type. Only ordinary entries check the existing entry limit.

use super::{MemoEntry, MemoKey, MemoTable, ParseState, Reply};
use std::sync::atomic::{AtomicBool, Ordering};

/// Typed wrapper around a packrat memoized value.
#[derive(Clone)]
struct MemoizedReply<T: Clone> {
    reply: Reply<T>,
}

impl<T: Clone> MemoizedReply<T> {
    /// Returns a clone of the stored reply.
    fn clone_reply(&self) -> Reply<T> {
        self.reply.clone()
    }
}

/// Reply and usage flag for left-recursion seed growth.
struct LeftRecursionSeed<T: Clone> {
    reply: Reply<T>,
    used: AtomicBool,
}

impl<T: Clone> LeftRecursionSeed<T> {
    /// Creates a seed with the initial Reply.
    fn new(reply: Reply<T>) -> Self {
        Self {
            reply,
            used: AtomicBool::new(false),
        }
    }

    /// Records that the seed was used.
    fn mark_used(&self) {
        self.used.store(true, Ordering::Relaxed);
    }

    /// Checks whether the seed has been used.
    fn used(&self) -> bool {
        self.used.load(Ordering::Relaxed)
    }

    /// Returns a clone of the stored reply.
    fn clone_reply(&self) -> Reply<T> {
        self.reply.clone()
    }

    /// Replaces the Reply.
    fn set_reply(&mut self, reply: Reply<T>) {
        self.reply = reply;
    }
}

impl ParseState {
    /// Looks up a value in the memo table.
    pub fn memo_get<T: Clone + Send + Sync + 'static>(&self, key: MemoKey) -> Option<Reply<T>> {
        self.memo.get(&key).and_then(read_memo_value::<T>)
    }

    /// Stores a value in the memo table.
    pub fn memo_put<T: Clone + Send + Sync + 'static>(&mut self, key: MemoKey, reply: &Reply<T>) {
        if !self.allow_memo_entry(key) {
            return;
        }
        self.memo.insert(
            key,
            Box::new(MemoizedReply {
                reply: reply.clone(),
            }),
        );
        self.record_left_recursion_memo(key);
    }

    /// Inserts a left-recursion seed.
    pub fn memo_seed_insert<T: Clone + Send + Sync + 'static>(
        &mut self,
        key: MemoKey,
        reply: Reply<T>,
    ) {
        if super::resource_budget::has_public_limits(&self.run_config)
            && !self.allow_memo_entry(key)
        {
            return;
        }
        self.memo
            .insert(key, Box::new(LeftRecursionSeed::new(reply)));
    }

    fn allow_memo_entry(&mut self, key: MemoKey) -> bool {
        let limit = self.resource_limit("max_memo_entries");
        let Some(limit) = exceeded_memo_limit(&self.memo, key, limit) else {
            return true;
        };
        if super::resource_budget::has_public_limits(&self.run_config) {
            super::resource_budget::set_public_error(
                &mut self.budget_error,
                &self.run_config,
                &self.input,
                "parser.budget.memo_entries",
                "max_memo_entries",
                self.memo.len().saturating_add(1),
            );
        } else {
            self.set_budget_error(
                "parser.budget.memo_entries",
                format!("parser memo entries exceed configured limit ({limit})"),
            );
        }
        false
    }

    /// Updates the left-recursion seed's value.
    pub fn memo_seed_update<T: Clone + Send + Sync + 'static>(
        &mut self,
        key: MemoKey,
        reply: Reply<T>,
    ) {
        if let Some(entry) = self.memo.get_mut(&key) {
            if let Some(seed) = entry.downcast_mut::<LeftRecursionSeed<T>>() {
                seed.set_reply(reply);
            }
        }
    }

    /// Checks whether the left-recursion seed was used.
    pub fn memo_seed_used<T: Clone + Send + Sync + 'static>(&self, key: MemoKey) -> Option<bool> {
        self.memo
            .get(&key)
            .and_then(|entry| entry.downcast_ref::<LeftRecursionSeed<T>>())
            .map(|seed| seed.used())
    }
}

/// Borrows only the erased entry and marks the seed as used before cloning, in the original order.
fn read_memo_value<T: Clone + Send + Sync + 'static>(entry: &MemoEntry) -> Option<Reply<T>> {
    if let Some(memo) = entry.downcast_ref::<MemoizedReply<T>>() {
        return Some(memo.clone_reply());
    }
    if let Some(seed) = entry.downcast_ref::<LeftRecursionSeed<T>>() {
        seed.mark_used();
        return Some(seed.clone_reply());
    }
    None
}

/// Checks only table capacity and existing keys, independent of input, diagnostics, observation, and execution options.
/// Allows replacing an existing key after reaching the limit. Seed insertion uses its own rules.
fn exceeded_memo_limit(table: &MemoTable, key: MemoKey, limit: Option<usize>) -> Option<usize> {
    limit.filter(|limit| table.len() >= *limit && !table.contains_key(&key))
}

#[cfg(test)]
#[path = "memo_storage_tests.rs"]
mod tests;
