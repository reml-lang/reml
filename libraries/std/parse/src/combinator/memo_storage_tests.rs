//! Compares budgets, tracking, and ownership with the five original memo operations and storage types.
use super::super::{Input, ParserId, RunConfig, Span};
use super::*;
use std::sync::{Arc, Mutex};

/// Typed wrapper around a packrat memoized value.
#[derive(Clone)]
struct BeforeMemoizedReply<T: Clone> {
    reply: Reply<T>,
}

impl<T: Clone> BeforeMemoizedReply<T> {
    /// Returns a clone of the stored reply.
    fn clone_reply(&self) -> Reply<T> {
        self.reply.clone()
    }
}

/// Reply and usage flag for left-recursion seed growth.
struct BeforeLeftRecursionSeed<T: Clone> {
    reply: Reply<T>,
    used: AtomicBool,
}

impl<T: Clone> BeforeLeftRecursionSeed<T> {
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
    fn before_memo_get<T: Clone + Send + Sync + 'static>(&self, key: MemoKey) -> Option<Reply<T>> {
        self.memo.get(&key).and_then(|entry| {
            if let Some(memo) = entry.downcast_ref::<BeforeMemoizedReply<T>>() {
                return Some(memo.clone_reply());
            }
            if let Some(seed) = entry.downcast_ref::<BeforeLeftRecursionSeed<T>>() {
                seed.mark_used();
                return Some(seed.clone_reply());
            }
            None
        })
    }

    /// Stores a value in the memo table.
    fn before_memo_put<T: Clone + Send + Sync + 'static>(
        &mut self,
        key: MemoKey,
        reply: &Reply<T>,
    ) {
        if let Some(limit) = self.resource_limit("max_memo_entries") {
            if self.memo.len() >= limit && !self.memo.contains_key(&key) {
                self.set_budget_error(
                    "parser.budget.memo_entries",
                    format!("parser memo entries exceed configured limit ({limit})"),
                );
                return;
            }
        }
        self.memo.insert(
            key,
            Box::new(BeforeMemoizedReply {
                reply: reply.clone(),
            }),
        );
        self.record_left_recursion_memo(key);
    }

    /// Inserts a left-recursion seed.
    fn before_memo_seed_insert<T: Clone + Send + Sync + 'static>(
        &mut self,
        key: MemoKey,
        reply: Reply<T>,
    ) {
        self.memo
            .insert(key, Box::new(BeforeLeftRecursionSeed::new(reply)));
    }

    /// Updates the left-recursion seed's value.
    fn before_memo_seed_update<T: Clone + Send + Sync + 'static>(
        &mut self,
        key: MemoKey,
        reply: Reply<T>,
    ) {
        if let Some(entry) = self.memo.get_mut(&key) {
            if let Some(seed) = entry.downcast_mut::<BeforeLeftRecursionSeed<T>>() {
                seed.set_reply(reply);
            }
        }
    }

    /// Checks whether the left-recursion seed was used.
    fn before_memo_seed_used<T: Clone + Send + Sync + 'static>(
        &self,
        key: MemoKey,
    ) -> Option<bool> {
        self.memo
            .get(&key)
            .and_then(|entry| entry.downcast_ref::<BeforeLeftRecursionSeed<T>>())
            .map(|seed| seed.used())
    }
}

#[derive(Debug)]
struct Probe {
    value: usize,
    events: Arc<Mutex<Vec<String>>>,
}
impl Clone for Probe {
    fn clone(&self) -> Self {
        self.events
            .lock()
            .unwrap()
            .push(format!("clone:{}", self.value));
        Self {
            value: self.value,
            events: Arc::clone(&self.events),
        }
    }
}
impl Drop for Probe {
    fn drop(&mut self) {
        self.events
            .lock()
            .unwrap()
            .push(format!("drop:{}", self.value));
    }
}
fn reply(value: usize, events: &Arc<Mutex<Vec<String>>>) -> Reply<Probe> {
    let input = Input::new("β");
    Reply::Ok {
        value: Probe {
            value,
            events: Arc::clone(events),
        },
        span: Span::new(input.position(), input.position()),
        consumed: false,
        committed: false,
        rest: input,
    }
}

fn exercise_case(
    id: ParserId,
    limit: usize,
    existing: bool,
    occupied: bool,
    tracking: bool,
    error_first: bool,
    before: bool,
) -> (Vec<String>, Vec<String>) {
    let events = Arc::new(Mutex::new(Vec::new()));
    let cfg = if limit == 0 {
        RunConfig::default()
    } else {
        RunConfig::default().with_extension("limits", |mut ext| {
            ext.insert("max_memo_entries".into(), (limit - 1).into());
            ext
        })
    };
    let mut state = ParseState::new("β", cfg);
    let key = (id, 0);
    if occupied {
        state.memo.insert((id, 9), Box::new(()));
    }
    if tracking {
        state.left_recursion_roots.push(id);
        state.left_recursion_roots.push(ParserId::fresh());
        state.push_left_recursion_memo_mark();
    }
    if error_first {
        state.set_budget_error("固定先行予算", "先行errorを保持".into());
    }
    let mut observations = Vec::new();
    // Record cloning, drop of the old entry, and tracking at each step, including replacement at the same key.
    for stage in 0..8 {
        match stage {
            0 if existing => {
                let value = reply(1, &events);
                if before {
                    state.before_memo_put(key, &value);
                } else {
                    state.memo_put(key, &value);
                }
            }
            1 | 6 => {
                let value = reply(stage, &events);
                if before {
                    state.before_memo_put(key, &value);
                } else {
                    state.memo_put(key, &value);
                }
            }
            2 => {
                let value = reply(2, &events);
                if before {
                    state.before_memo_seed_insert(key, value);
                } else {
                    state.memo_seed_insert(key, value);
                }
            }
            3 => {
                let value = reply(3, &events);
                if before {
                    state.before_memo_seed_update(key, value);
                } else {
                    state.memo_seed_update(key, value);
                }
            }
            4 => {
                let input = Input::new("");
                let wrong = Reply::Ok {
                    value: 4_u8,
                    span: Span::new(input.position(), input.position()),
                    consumed: false,
                    committed: false,
                    rest: input,
                };
                if before {
                    state.before_memo_seed_update(key, wrong);
                } else {
                    state.memo_seed_update(key, wrong);
                }
            }
            5 => {
                state.memo.insert(key, Box::new(5_u8));
            }
            _ => (),
        }
        let used_before_read = if before {
            state.before_memo_seed_used::<Probe>(key)
        } else {
            state.memo_seed_used::<Probe>(key)
        };
        let read = if before {
            state.before_memo_get::<Probe>(key)
        } else {
            state.memo_get::<Probe>(key)
        };
        let value = match read {
            Some(Reply::Ok { value, .. }) => Some(value.value),
            _ => None,
        };
        let used_after_read = if before {
            state.before_memo_seed_used::<Probe>(key)
        } else {
            state.memo_seed_used::<Probe>(key)
        };
        let wrong_type = if before {
            state.before_memo_get::<i64>(key)
        } else {
            state.memo_get::<i64>(key)
        };
        assert!(wrong_type.is_none());
        observations.push(format!("{stage}:{value:?}:{used_before_read:?}:{used_after_read:?}:len={}:budget={:?}:tracked={:?}:events={:?}", state.memo.len(), state.budget_error, state.left_recursion_memo_keys, *events.lock().unwrap()));
    }
    drop(state);
    let trace = events.lock().unwrap().clone();
    (observations, trace)
}

#[test]
fn memo_storage_preserves_typed_entries_seeds_budget_rejection_and_replacement_release() {
    let id = ParserId::fresh();
    let mut cases = 0;
    for limit in 0..4 {
        for existing in [false, true] {
            for occupied in [false, true] {
                for tracking in [false, true] {
                    for error_first in [false, true] {
                        let before = exercise_case(
                            id,
                            limit,
                            existing,
                            occupied,
                            tracking,
                            error_first,
                            true,
                        );
                        let current = exercise_case(
                            id,
                            limit,
                            existing,
                            occupied,
                            tracking,
                            error_first,
                            false,
                        );
                        assert_eq!(current, before, "limit={limit} existing={existing} occupied={occupied} tracking={tracking} error_first={error_first}");
                        cases += 1;
                    }
                }
            }
        }
    }
    assert_eq!(cases, 64);
}
