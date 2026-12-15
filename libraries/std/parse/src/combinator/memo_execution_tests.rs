//! Compares Reply, memoization, rollback, budgets, and clone order with the original entry point.
use super::super::{ParserId, RunConfig, Span};
use super::*;
use std::sync::{Arc, Mutex};

impl<T: Clone + Send + Sync + 'static> Parser<T> {
    fn before_parse(&self, state: &mut ParseState) -> Reply<T> {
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
        if matches!(state.run_config.left_recursion, LeftRecursionStrategy::Off)
            && left_recursion_active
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
            return Reply::Err {
                error: ParseError::new(LEFT_RECURSION_MESSAGE, state.input().position()),
                consumed: false,
                committed: true,
            };
        }
        if memo_allowed {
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
                return memo;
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
                packrat_enabled,
                left_recursion_enabled,
                memo_allowed,
                roots_ids,
                auto_roots,
                left_recursion_meta_label(state, self.id)
            )
        });
        let allow_left_recursion = left_recursion_enabled && state.left_recursion_allowed(self.id);
        if !allow_left_recursion {
            state.enter_parser(key);
            let reply = (self.f)(state);
            state.exit_parser(key);
            if memo_allowed {
                state.memo_put(key, &reply);
            }
            return reply;
        }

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
        state.enter_parser(key);
        state.left_recursion_roots.push(self.id);
        let mut reply = (self.f)(state);
        state.left_recursion_roots.pop();
        state.exit_parser(key);

        let mut best_state = state.snapshot();
        let mut best_progress = reply_progress(&reply, key.1);
        state.memo_seed_update(key, reply.clone());
        left_recursion_log_with(|| {
            format!(
                "[reml][left_recursion] seed reply id={} start={} best_progress={}",
                self.id.as_u32(),
                key.1,
                best_progress
            )
        });

        if best_progress == key.1 {
            state.memo_put(key, &reply);
            state.pop_left_recursion_memo_mark();
            return reply;
        }

        let seed_used = state.memo_seed_used::<T>(key).unwrap_or(false);
        if !seed_used && matches!(state.run_config.left_recursion, LeftRecursionStrategy::Auto) {
            state.memo_put(key, &reply);
            state.pop_left_recursion_memo_mark();
            return reply;
        }
        left_recursion_log_with(|| {
            format!(
                "[reml][left_recursion] seed used id={} start={} seed_used={}",
                self.id.as_u32(),
                key.1,
                seed_used
            )
        });

        loop {
            state.clear_left_recursion_memos_since_mark();
            state.restore(&start_snapshot);
            state.enter_parser(key);
            state.left_recursion_roots.push(self.id);
            let next = (self.f)(state);
            state.left_recursion_roots.pop();
            state.exit_parser(key);
            let next_progress = reply_progress(&next, key.1);
            left_recursion_log_with(|| {
                format!(
                    "[reml][left_recursion] seed loop id={} start={} next_progress={} best_progress={}",
                    self.id.as_u32(),
                    key.1,
                    next_progress,
                    best_progress
                )
            });
            if next_progress <= best_progress {
                left_recursion_log_with(|| {
                    format!(
                        "[reml][left_recursion] seed loop stop id={} start={} next_progress={} best_progress={}",
                        self.id.as_u32(),
                        key.1,
                        next_progress,
                        best_progress
                    )
                });
                break;
            }
            reply = next.clone();
            best_progress = next_progress;
            best_state = state.snapshot();
            state.memo_seed_update(key, reply.clone());
        }

        state.restore(&best_state);
        state.memo_put(key, &reply);
        state.pop_left_recursion_memo_mark();
        reply
    }
}

#[derive(Debug)]
struct ProbeValue {
    value: usize,
    events: Arc<Mutex<Vec<String>>>,
}

impl Clone for ProbeValue {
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

impl Drop for ProbeValue {
    fn drop(&mut self) {
        self.events
            .lock()
            .unwrap()
            .push(format!("drop:{}", self.value));
    }
}

fn observe_case(
    id: ParserId,
    cfg: RunConfig,
    kind: usize,
    cache: usize,
    active: bool,
    before: bool,
) -> (String, Vec<String>) {
    let events = Arc::new(Mutex::new(Vec::<String>::new()));
    let callback_events = Arc::clone(&events);
    let key = (id, 0);
    let parser = Parser::with_id(id, move |state| {
        let calls = callback_events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| e.starts_with("call:"))
            .count();
        callback_events
            .lock()
            .unwrap()
            .push(format!("call:{calls}:{}", state.input().byte_offset()));
        // Use the existing typed APIs for seed use and child memo tracking so they update the flags.
        if kind == 5 {
            let _seed = state.memo_get::<ProbeValue>(key);
            state.memo_put(
                (id, 99),
                &Reply::Ok {
                    value: (),
                    span: Span::new(state.input().position(), state.input().position()),
                    consumed: false,
                    committed: false,
                    rest: state.input().clone(),
                },
            );
        }
        let input = state.input().clone();
        let width = match kind {
            0 => 0,
            5 if calls > 0 => 3,
            _ => 1,
        };
        let rest = input.advance(width);
        state.set_input(rest.clone());
        state.push_diagnostic(ParseError::new(
            format!("callback:{calls}"),
            input.position(),
        ));
        if (2..=4).contains(&kind) {
            Reply::Err {
                error: ParseError::new("境界拒否", input.position()),
                consumed: kind == 3,
                committed: kind == 4,
            }
        } else {
            Reply::Ok {
                value: ProbeValue {
                    value: calls,
                    events: Arc::clone(&callback_events),
                },
                span: input.span_to(&rest),
                consumed: width != 0,
                committed: kind == 5,
                rest,
            }
        }
    });
    let mut state = ParseState::new("aβ", cfg);
    state.enter_dsl("memo境界");
    if active {
        state.enter_parser(key);
    }
    let cached = Reply::Ok {
        value: ProbeValue {
            value: 17,
            events: Arc::clone(&events),
        },
        span: Span::new(state.input().position(), state.input().position()),
        consumed: false,
        committed: false,
        rest: state.input().clone(),
    };
    match cache {
        1 => state.memo_put(key, &cached),
        2 => state.memo_seed_insert(key, cached.clone()),
        3 => state.memo_put(
            key,
            &Reply::Ok {
                value: (),
                span: Span::new(state.input().position(), state.input().position()),
                consumed: false,
                committed: false,
                rest: state.input().clone(),
            },
        ),
        _ => (),
    }
    drop(cached);
    events.lock().unwrap().clear();
    let reply = if before {
        parser.before_parse(&mut state)
    } else {
        parser.parse(&mut state)
    };
    let reply_text = match &reply {
        Reply::Ok {
            value,
            span,
            consumed,
            committed,
            rest,
        } => format!(
            "ok:{}:{span:?}:{consumed}:{committed}:{}",
            value.value,
            rest.byte_offset()
        ),
        Reply::Err {
            error,
            consumed,
            committed,
        } => format!("err:{error:?}:{consumed}:{committed}"),
    };
    let mut active_keys: Vec<_> = state.active_parsers.iter().copied().collect();
    active_keys.sort_by_key(|(id, offset)| (id.as_u32(), *offset));
    let mut auto_ids: Vec<_> = state
        .left_recursion_auto_roots
        .iter()
        .map(|id| id.as_u32())
        .collect();
    auto_ids.sort_unstable();
    let mut memo_keys: Vec<_> = state.memo.keys().copied().collect();
    memo_keys.sort_by_key(|(id, offset)| (id.as_u32(), *offset));
    let profile = state.take_profile();
    let summary = format!(
        "{reply_text}|input:{}|diag:{:?}|dsl:{:?}|active:{active_keys:?}|roots:{:?}|auto:{auto_ids:?}|memo:{memo_keys:?}|marks:{:?}|keys:{:?}|invocations:{}|budget:{:?}|profile:{:?}",
        state.input().byte_offset(), state.diagnostics, state.dsl_stack,
        state.left_recursion_roots, state.left_recursion_memo_marks,
        state.left_recursion_memo_keys, state.parser_invocations, state.budget_error,
        profile,
    );
    // Compare all events, including release of memo entries and results, over the same observer lifetime.
    drop(reply);
    drop(state);
    drop(parser);
    let trace = events.lock().unwrap().clone();
    (summary, trace)
}

#[test]
fn memo_execution_matches_legacy_selection_and_seed_boundaries() {
    let id = ParserId::fresh();
    let mut cases = 0;
    for packrat in [false, true] {
        for strategy in [
            LeftRecursionStrategy::Off,
            LeftRecursionStrategy::Auto,
            LeftRecursionStrategy::On,
        ] {
            for kind in 0..6 {
                for cache in 0..4 {
                    for active in [false, true] {
                        for budget in 0..4 {
                            let mut cfg = RunConfig {
                                packrat,
                                left_recursion: strategy,
                                profile: true,
                                ..RunConfig::default()
                            };
                            if budget > 0 {
                                let limit_key =
                                    ["", "max_input_bytes", "max_ast_nodes", "max_depth"][budget];
                                cfg = cfg.with_extension("limits", |mut limits| {
                                    limits.insert(limit_key.into(), 0.into());
                                    limits
                                });
                            }
                            let expected = observe_case(id, cfg.clone(), kind, cache, active, true);
                            let actual = observe_case(id, cfg, kind, cache, active, false);
                            assert_eq!(actual, expected, "packrat={packrat} strategy={strategy:?} kind={kind} cache={cache} active={active} budget={budget}");
                            cases += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(cases, 1152);
}
