//! Chooses memoization behavior and grows left-recursion seeds for one parser invocation.
//! The caller's ParseState owns all mutable state. The parent module owns the public types and entry points.

use super::{
    left_recursion_log_with, left_recursion_meta_label, reply_progress, LeftRecursionStrategy,
    MemoKey, ParseError, ParseState, ParseStateSnapshot, Parser, Reply, LEFT_RECURSION_MESSAGE,
};

/// Decision for one invocation, without cloning configuration or owning shared memoization.
#[derive(Clone, Copy)]
struct MemoPolicy {
    packrat_enabled: bool,
    left_recursion_enabled: bool,
    memo_allowed: bool,
    left_recursion_active: bool,
}

/// Local owner for the growth loop. Drops in the original reverse declaration order on both success and panic.
/// Leaves the memo table, observation, and budget counters on ParseState, preserving the snapshot fields.
struct SeedGrowth<T> {
    best_state: ParseStateSnapshot,
    reply: Reply<T>,
    start_snapshot: ParseStateSnapshot,
    best_progress: usize,
}

impl<T: Clone + Send + Sync + 'static> Parser<T> {
    pub(super) fn parse_with_memo(&self, state: &mut ParseState) -> Reply<T> {
        if let Some(error) = state.enter_resource_scope() {
            return Reply::Err {
                error,
                consumed: false,
                committed: true,
            };
        }
        let key = (self.id, state.input().byte_offset());
        left_recursion_log_with(|| {
            format!(
                "[reml][parse] enter id={} offset={}{}",
                self.id.as_u32(),
                key.1,
                left_recursion_meta_label(state, self.id)
            )
        });
        let policy = self.prepare_memo_policy(state, key);
        if let Some(reply) = self.lookup_or_reject_recursion(state, key, policy) {
            return reply;
        }
        self.log_left_recursion_policy(state, key, policy);
        let allow_left_recursion =
            policy.left_recursion_enabled && state.left_recursion_allowed(self.id);
        if !allow_left_recursion {
            return self.evaluate_direct(state, key, policy.memo_allowed);
        }
        self.parse_seed_growing(state, key)
    }

    fn prepare_memo_policy(&self, state: &mut ParseState, key: MemoKey) -> MemoPolicy {
        let packrat_enabled = state.packrat_enabled();
        let left_recursion_enabled = packrat_enabled
            && !matches!(state.run_config.left_recursion, LeftRecursionStrategy::Off);
        let memo_allowed = packrat_enabled && state.memo_allowed(self.id);
        let left_recursion_active = state.left_recursion_active(key);
        if left_recursion_active
            && packrat_enabled
            && matches!(state.run_config.left_recursion, LeftRecursionStrategy::Auto)
        {
            // Auto mode allows seed growth only for rules with detected direct left recursion.
            state.register_left_recursion_root(self.id);
            left_recursion_log_with(|| {
                format!(
                    "[reml][left_recursion] auto_root id={} offset={}{}",
                    self.id.as_u32(),
                    key.1,
                    left_recursion_meta_label(state, self.id)
                )
            });
        }
        left_recursion_log_with(|| {
            format!(
                "[reml][left_recursion] parse_flags id={} offset={} packrat={} left_recursion={:?} memo_allowed={} active_guard={}{}",
                self.id.as_u32(),
                key.1,
                packrat_enabled,
                state.run_config.left_recursion,
                memo_allowed,
                left_recursion_active,
                left_recursion_meta_label(state, self.id)
            )
        });
        MemoPolicy {
            packrat_enabled,
            left_recursion_enabled,
            memo_allowed,
            left_recursion_active,
        }
    }

    fn lookup_or_reject_recursion(
        &self,
        state: &mut ParseState,
        key: MemoKey,
        policy: MemoPolicy,
    ) -> Option<Reply<T>> {
        if matches!(state.run_config.left_recursion, LeftRecursionStrategy::Off)
            && policy.left_recursion_active
        {
            left_recursion_log_with(|| {
                format!(
                    "[reml][left_recursion] guard trip id={} offset={}{}",
                    self.id.as_u32(),
                    key.1,
                    left_recursion_meta_label(state, self.id)
                )
            });
            state.record_left_recursion_guard();
            return Some(Reply::Err {
                error: ParseError::new(LEFT_RECURSION_MESSAGE, state.input().position()),
                consumed: false,
                committed: true,
            });
        }
        if policy.memo_allowed {
            if let Some(memo) = state.memo_get::<T>(key) {
                left_recursion_log_with(|| {
                    format!(
                        "[reml][left_recursion] memo hit id={} offset={}{}",
                        self.id.as_u32(),
                        key.1,
                        left_recursion_meta_label(state, self.id)
                    )
                });
                state.record_packrat_hit();
                return Some(memo);
            } else {
                left_recursion_log_with(|| {
                    format!(
                        "[reml][left_recursion] memo miss id={} offset={}{}",
                        self.id.as_u32(),
                        key.1,
                        left_recursion_meta_label(state, self.id)
                    )
                });
                state.record_packrat_miss();
            }
        }
        None
    }

    fn log_left_recursion_policy(&self, state: &ParseState, key: MemoKey, policy: MemoPolicy) {
        left_recursion_log_with(|| {
            let roots_ids = state
                .left_recursion_roots
                .iter()
                .map(|id| id.as_u32().to_string())
                .collect::<Vec<_>>()
                .join(",");
            let mut auto_ids = state
                .left_recursion_auto_roots
                .iter()
                .map(|id| id.as_u32())
                .collect::<Vec<_>>();
            auto_ids.sort_unstable();
            let auto_roots = auto_ids
                .iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
                .join(",");
            format!(
                "[reml][left_recursion] allow_check id={} offset={} packrat={} left_recursion={} memo_allowed={} roots=[{}] auto_roots=[{}]{}",
                self.id.as_u32(),
                key.1,
                policy.packrat_enabled,
                policy.left_recursion_enabled,
                policy.memo_allowed,
                roots_ids,
                auto_roots,
                left_recursion_meta_label(state, self.id)
            )
        });
    }

    fn evaluate_direct(
        &self,
        state: &mut ParseState,
        key: MemoKey,
        memo_allowed: bool,
    ) -> Reply<T> {
        state.enter_parser(key);
        let reply = (self.f)(state);
        state.exit_parser(key);
        if memo_allowed {
            state.memo_put(key, &reply);
        }
        reply
    }

    fn begin_seed_growth(&self, state: &mut ParseState, key: MemoKey) -> SeedGrowth<T> {
        // seed-growing left recursion (Warth et al.)
        let start_snapshot = state.snapshot();
        let seed_reply: Reply<T> = Reply::Err {
            error: ParseError::new(LEFT_RECURSION_MESSAGE, state.input().position()),
            consumed: false,
            committed: false,
        };
        state.memo_seed_insert(key, seed_reply);
        left_recursion_log_with(|| {
            format!(
                "[reml][left_recursion] seed start id={} offset={}",
                self.id.as_u32(),
                key.1
            )
        });
        state.push_left_recursion_memo_mark();
        let reply = self.evaluate_seed(state, key);

        let best_state = state.snapshot();
        let best_progress = reply_progress(&reply, key.1);
        state.memo_seed_update(key, reply.clone());
        left_recursion_log_with(|| {
            format!(
                "[reml][left_recursion] seed reply id={} start={} best_progress={}",
                self.id.as_u32(),
                key.1,
                best_progress
            )
        });

        SeedGrowth {
            best_state,
            start_snapshot,
            reply,
            best_progress,
        }
    }

    fn evaluate_seed(&self, state: &mut ParseState, key: MemoKey) -> Reply<T> {
        state.enter_parser(key);
        state.left_recursion_roots.push(self.id);
        let reply = (self.f)(state);
        state.left_recursion_roots.pop();
        state.exit_parser(key);
        reply
    }

    fn parse_seed_growing(&self, state: &mut ParseState, key: MemoKey) -> Reply<T> {
        let mut growth = self.begin_seed_growth(state, key);
        if growth.best_progress == key.1 {
            return self.finish_seed(state, key, growth.reply);
        }

        let seed_used = state.memo_seed_used::<T>(key).unwrap_or(false);
        if !seed_used && matches!(state.run_config.left_recursion, LeftRecursionStrategy::Auto) {
            return self.finish_seed(state, key, growth.reply);
        }
        left_recursion_log_with(|| {
            format!(
                "[reml][left_recursion] seed used id={} start={} seed_used={}",
                self.id.as_u32(),
                key.1,
                seed_used
            )
        });

        self.grow_seed(state, key, &mut growth);
        state.restore(&growth.best_state);
        self.finish_seed(state, key, growth.reply)
    }

    fn grow_seed(&self, state: &mut ParseState, key: MemoKey, growth: &mut SeedGrowth<T>) {
        loop {
            state.clear_left_recursion_memos_since_mark();
            state.restore(&growth.start_snapshot);
            let next = self.evaluate_seed(state, key);
            let next_progress = reply_progress(&next, key.1);
            left_recursion_log_with(|| {
                format!(
                    "[reml][left_recursion] seed loop id={} start={} next_progress={} best_progress={}",
                    self.id.as_u32(),
                    key.1,
                    next_progress,
                    growth.best_progress
                )
            });
            if next_progress <= growth.best_progress {
                left_recursion_log_with(|| {
                    format!(
                        "[reml][left_recursion] seed loop stop id={} start={} next_progress={} best_progress={}",
                        self.id.as_u32(),
                        key.1,
                        next_progress,
                        growth.best_progress
                    )
                });
                break;
            }
            growth.reply = next.clone();
            growth.best_progress = next_progress;
            growth.best_state = state.snapshot();
            state.memo_seed_update(key, growth.reply.clone());
        }
    }

    fn finish_seed(&self, state: &mut ParseState, key: MemoKey, reply: Reply<T>) -> Reply<T> {
        state.memo_put(key, &reply);
        state.pop_left_recursion_memo_mark();
        reply
    }
}

#[cfg(test)]
#[path = "memo_execution_tests.rs"]
mod tests;
