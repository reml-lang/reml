//! Verifies root selection and mark and key release against the original implementation.
use super::super::RunConfig;
use super::*;
use std::sync::{Arc, Mutex};

impl ParseState {
    /// Checks whether the same key is active.
    fn before_left_recursion_active(&self, key: MemoKey) -> bool {
        self.active_parsers.contains(&key)
    }

    /// Registers a left-recursion root.
    fn before_register_left_recursion_root(&mut self, id: ParserId) {
        // Auto mode treats only rules with detected direct left recursion as roots.
        self.left_recursion_auto_roots.insert(id);
    }

    /// Checks whether left recursion is allowed.
    fn before_left_recursion_allowed(&self, id: ParserId) -> bool {
        // During seed growth, explicit roots take precedence. If none are set, use run_config.
        if !self.left_recursion_roots.is_empty() {
            return self.left_recursion_roots.contains(&id);
        }
        match self.run_config.left_recursion {
            LeftRecursionStrategy::On => true,
            LeftRecursionStrategy::Auto => self.left_recursion_auto_roots.contains(&id),
            LeftRecursionStrategy::Off => false,
        }
    }

    /// Records an active parser.
    fn before_enter_parser(&mut self, key: MemoKey) {
        self.active_parsers.insert(key);
    }

    /// Removes the active parser marker.
    fn before_exit_parser(&mut self, key: MemoKey) {
        self.active_parsers.remove(&key);
    }

    /// Records the starting position for tracking left-recursion memo entries.
    fn before_push_left_recursion_memo_mark(&mut self) {
        let mark = self.left_recursion_memo_keys.len();
        self.left_recursion_memo_marks.push(mark);
    }

    /// Rewinds the left-recursion tracking position.
    fn before_pop_left_recursion_memo_mark(&mut self) {
        if let Some(mark) = self.left_recursion_memo_marks.pop() {
            if self.left_recursion_memo_keys.len() > mark {
                self.left_recursion_memo_keys.truncate(mark);
            }
        }
    }

    /// Discards left-recursion memo entries added after the mark.
    fn before_clear_left_recursion_memos_since_mark(&mut self) {
        if let Some(&mark) = self.left_recursion_memo_marks.last() {
            for key in self.left_recursion_memo_keys[mark..].iter() {
                self.memo.remove(key);
            }
            self.left_recursion_memo_keys.truncate(mark);
        }
    }

    /// Records a memo key during left-recursion processing.
    fn before_record_left_recursion_memo(&mut self, key: MemoKey) {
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

struct DropProbe {
    label: usize,
    events: Arc<Mutex<Vec<usize>>>,
}
impl Drop for DropProbe {
    fn drop(&mut self) {
        self.events.lock().unwrap().push(self.label);
    }
}

fn scenario(
    ids: [ParserId; 3],
    strategy: LeftRecursionStrategy,
    roots: usize,
    auto: bool,
    depth: usize,
    before: bool,
) -> (Vec<String>, Vec<usize>) {
    let [root, child, other] = ids;
    let mut state = ParseState::new(
        "β",
        RunConfig {
            left_recursion: strategy,
            ..RunConfig::default()
        },
    );
    let events = Arc::new(Mutex::new(Vec::new()));
    if roots == 1 {
        state.left_recursion_roots.push(root);
    }
    if roots == 2 {
        state.left_recursion_roots.push(other);
    }
    if roots == 3 {
        state.left_recursion_roots.extend([other, root]);
    }
    if auto {
        if before {
            state.before_register_left_recursion_root(root);
        } else {
            state.register_left_recursion_root(root);
        }
    }
    let allowed = if before {
        state.before_left_recursion_allowed(root)
    } else {
        state.left_recursion_allowed(root)
    };
    let mut observations = vec![format!("allowed={allowed}")];
    // Clear the active guard for this offset and verify that the same ID at another offset stays independent.
    for key in [(root, 0), (root, 3), (child, 0), (root, 0)] {
        if before {
            state.before_enter_parser(key);
        } else {
            state.enter_parser(key);
        }
        let active = if before {
            state.before_left_recursion_active(key)
        } else {
            state.left_recursion_active(key)
        };
        observations.push(format!(
            "active={key:?}:{active}:{}",
            state.active_parsers.len()
        ));
    }
    if before {
        state.before_exit_parser((root, 0));
    } else {
        state.exit_parser((root, 0));
    }
    observations.push(format!(
        "after_exit={}:{}",
        state.active_parsers.contains(&(root, 0)),
        state.active_parsers.contains(&(root, 3))
    ));
    for layer in 0..depth {
        if before {
            state.before_push_left_recursion_memo_mark();
        } else {
            state.push_left_recursion_memo_mark();
        }
        for (index, id) in [root, child, child, other].into_iter().enumerate() {
            let key = (id, layer * 10 + index);
            state.memo.insert(
                key,
                Box::new(DropProbe {
                    label: layer * 10 + index,
                    events: Arc::clone(&events),
                }),
            );
            if before {
                state.before_record_left_recursion_memo(key);
            } else {
                state.record_left_recursion_memo(key);
            }
        }
        observations.push(format!(
            "layer={layer}:keys={:?}:marks={:?}",
            state.left_recursion_memo_keys, state.left_recursion_memo_marks
        ));
    }
    // Missing, empty, and nested marks use the original conditions. Popping a mark leaves memo entries alive.
    for stage in 0..=depth {
        if stage % 2 == 0 {
            if before {
                state.before_clear_left_recursion_memos_since_mark();
            } else {
                state.clear_left_recursion_memos_since_mark();
            }
        }
        if before {
            state.before_pop_left_recursion_memo_mark();
        } else {
            state.pop_left_recursion_memo_mark();
        }
        let mut remaining: Vec<_> = state.memo.keys().copied().collect();
        remaining.sort_by_key(|(id, offset)| (id.as_u32(), *offset));
        observations.push(format!(
            "stage={stage}:remaining={remaining:?}:keys={:?}:marks={:?}:drops={:?}",
            state.left_recursion_memo_keys,
            state.left_recursion_memo_marks,
            *events.lock().unwrap()
        ));
    }
    // Exclude the HashMap drop order for unrelated remaining entries from the comparison.
    let drops = events.lock().unwrap().clone();
    (observations, drops)
}

#[test]
fn left_recursion_state_preserves_root_priority_active_keys_and_nested_release_order() {
    let ids = [ParserId::fresh(), ParserId::fresh(), ParserId::fresh()];
    let mut cases = 0;
    for strategy in [
        LeftRecursionStrategy::Off,
        LeftRecursionStrategy::Auto,
        LeftRecursionStrategy::On,
    ] {
        for roots in 0..4 {
            for auto in [false, true] {
                for depth in 0..4 {
                    assert_eq!(
                        scenario(ids, strategy, roots, auto, depth, false),
                        scenario(ids, strategy, roots, auto, depth, true),
                        "strategy={strategy:?} roots={roots} auto={auto} depth={depth}"
                    );
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 96);
}
