//! Compares flags, input, side effects, budgets, and ownership with the original choice and backtracking implementations.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
fn before_choice<T: Clone + Send + Sync + 'static>(term: Parser<T>, other: Parser<T>) -> Parser<T> {
    Parser::new(move |state| {
        let start_input = state.input().clone();
        match term.parse(state) {
            ok @ Reply::Ok { .. } => ok,
            Reply::Err {
                error,
                consumed,
                committed,
            } => {
                if consumed || committed {
                    state.set_input(start_input);
                    Reply::Err {
                        error,
                        consumed,
                        committed,
                    }
                } else {
                    state.set_input(start_input.clone());
                    match other.parse(state) {
                        Reply::Err {
                            error: other,
                            consumed: false,
                            committed: false,
                        } => {
                            assert_eq!(error.position, other.position);
                            let mut error = error.with_expected_tokens(other.expected_tokens);
                            error.expected_tokens.sort_unstable();
                            error.expected_tokens.dedup();
                            Reply::Err {
                                error,
                                consumed: false,
                                committed: false,
                            }
                        }
                        terminal => terminal,
                    }
                }
            }
        }
    })
}
fn before_attempt<T: Clone + Send + Sync + 'static>(term: Parser<T>) -> Parser<T> {
    Parser::with_id(term.id, move |state| {
        let start_input = state.input().clone();
        match term.parse(state) {
            Reply::Ok {
                value,
                span,
                consumed,
                committed,
                rest,
            } => {
                state.set_input(rest.clone());
                Reply::Ok {
                    value,
                    span,
                    consumed,
                    committed,
                    rest,
                }
            }
            Reply::Err {
                error,
                consumed,
                committed,
            } => {
                if committed {
                    Reply::Err {
                        error,
                        consumed,
                        committed,
                    }
                } else {
                    state.record_backtrack();
                    state.set_input(start_input);
                    Reply::Err {
                        error,
                        consumed: false,
                        committed: false,
                    }
                }
            }
        }
    })
}
type Events = Arc<Mutex<(usize, Vec<String>)>>;
struct Value {
    serial: usize,
    panic_at: usize,
    events: Events,
    source: std::sync::Weak<str>,
    packrat: bool,
}
impl Clone for Value {
    fn clone(&self) -> Self {
        let serial = {
            let mut log = self.events.lock().unwrap();
            log.0 += 1;
            let n = log.0;
            log.1.push(format!(
                "clone:{}->{n}:{}",
                self.serial,
                self.source.strong_count()
            ));
            n
        };
        assert_ne!(serial, self.panic_at, "回復値clone panic");
        Self {
            serial,
            panic_at: self.panic_at,
            events: self.events.clone(),
            source: self.source.clone(),
            packrat: self.packrat,
        }
    }
}
impl Drop for Value {
    fn drop(&mut self) {
        self.events.lock().unwrap().1.push(format!(
            "drop-value:{}:{}",
            self.serial,
            if self.packrat {
                0
            } else {
                self.source.strong_count()
            }
        ));
    }
}
struct Probe {
    name: &'static str,
    events: Events,
}
impl Drop for Probe {
    fn drop(&mut self) {
        self.events
            .lock()
            .unwrap()
            .1
            .push(format!("drop-parser:{}", self.name));
    }
}

fn child(name: &'static str, id: u32, mode: usize, value: Value, events: Events) -> Parser<Value> {
    let probe = Probe { name, events };
    Parser::with_id(ParserId::from_raw(id), move |state| {
        probe.events.lock().unwrap().1.push(format!(
            "{name}:{}:{}:{:?}",
            state.input().byte_offset(),
            state.backtrack_count,
            state.budget_error
        ));
        let input = state.input().clone();
        let bytes = input
            .remaining()
            .chars()
            .next()
            .map(char::len_utf8)
            .unwrap_or(0);
        let rest = input.advance(if mode == 1 || mode == 2 { 0 } else { bytes });
        state.set_input(if mode == 3 {
            input.advance(input.remaining().len())
        } else {
            rest.clone()
        });
        state
            .meta_registry
            .register(ParserId::from_raw(id), ParserMetaKind::Rule, name, None);
        state.push_diagnostic(ParseError::new(name, input.position()).with_note("子note"));
        let span = input.span_to(&rest);
        state.record_semantic_token(name, span.clone());
        state.record_cst_token(name.into(), input.remaining()[..bytes].into(), span.clone());
        if mode == 8 {
            panic!("子parse panic");
        }
        if mode == 9 {
            state.backtrack_count = usize::MAX;
        }
        if mode >= 4 {
            return Reply::Err {
                error: ParseError::new(name, input.position())
                    .with_expected_tokens([name])
                    .with_note("元note")
                    .with_extension("子", json!({"mode":mode})),
                consumed: mode == 5 || mode == 7,
                committed: mode == 6 || mode == 7,
            };
        }
        Reply::Ok {
            value: value.clone(),
            span,
            consumed: mode == 2 || bytes > 0 && mode != 1,
            committed: mode == 2,
            rest,
        }
    })
}
fn observe(
    text: &str,
    at: usize,
    cfg: RunConfig,
    case: (usize, usize, usize, usize, bool),
    original: bool,
) -> (String, Vec<String>) {
    let (left, right, policy, panic_at, attempt) = case;
    let source: Arc<str> = Arc::from(text);
    let events: Events = Arc::new(Mutex::new((0, Vec::new())));
    let value = |serial| Value {
        serial,
        panic_at,
        events: events.clone(),
        source: Arc::downgrade(&source),
        packrat: cfg.packrat,
    };
    let term = child("左", 0x4000_0090, left, value(0), events.clone());
    let other = child("右", 0x4000_0091, right, value(100), events.clone());
    let left_weak = Arc::downgrade(&term.f);
    let right_weak = Arc::downgrade(&other.f);
    let old_id = term.id();
    let marker = ParserId::fresh().as_u32();
    let parser = if attempt {
        if original {
            before_attempt(term)
        } else {
            term.attempt()
        }
    } else if original {
        before_choice(term, other.clone())
    } else {
        term.or(other.clone())
    };
    let root = parser.id();
    if attempt {
        assert_eq!(root, old_id);
        assert_eq!(ParserId::fresh().as_u32().wrapping_sub(marker), 1);
    } else {
        assert_eq!(root.as_u32().wrapping_sub(marker), 1);
        assert_eq!(ParserId::fresh().as_u32().wrapping_sub(marker), 2);
    }
    let cloned = parser.clone();
    assert_eq!(cloned.id(), root);
    drop(cloned);
    let mut state = ParseState::new_shared(source.clone(), cfg);
    state.dsl_stack.push("外側DSL".into());
    if policy == 3 {
        state.backtrack_count = usize::MAX;
    }
    let mut observations = Vec::new();
    for _ in 0..2 {
        state.set_input(Input::from_arc_str(source.clone()).advance(at));
        let shown = match catch_unwind(AssertUnwindSafe(|| parser.parse(&mut state))) {
            Ok(Reply::Ok {
                value,
                span,
                consumed,
                committed,
                rest,
            }) => format!(
                "ok:{}:{span:?}:{consumed}:{committed}:{rest:?}",
                value.serial
            ),
            Ok(Reply::Err {
                error,
                consumed,
                committed,
            }) => format!("err:{error:?}:{consumed}:{committed}"),
            Err(_) => "panic".into(),
        };
        let mut keys: Vec<_> = state
            .memo
            .keys()
            .map(|(id, at)| (if *id == root { 0 } else { id.as_u32() }, *at))
            .collect();
        keys.sort();
        observations.push(format!(
            "{shown}:{keys:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{}:{}:{}:budget={:?}",
            state.input(),
            state.diagnostics,
            state.observer,
            state.meta_registry,
            state.cst_builder,
            state.observed_tokens,
            state.backtrack_count,
            state.parser_invocations,
            state.recoveries,
            state.budget_error
        ));
        observations.push(format!(
            "refs:{}:{}:{}:{}:stack={:?}",
            Arc::strong_count(&source),
            left_weak.strong_count(),
            right_weak.strong_count(),
            Arc::strong_count(&parser.f),
            state.dsl_stack
        ));
    }
    let start = events.lock().unwrap().1.len();
    drop(state);
    let end = events.lock().unwrap().1.len();
    drop(parser);
    drop(other);
    assert_eq!(left_weak.strong_count(), 0);
    assert_eq!(right_weak.strong_count(), 0);
    assert_eq!(Arc::strong_count(&source), 1);
    assert_eq!(Arc::strong_count(&events), 1);
    let log = events.lock().unwrap().1.clone();
    let mut teardown = log[start..end].to_vec();
    assert!(teardown.iter().all(|v| v.starts_with("drop-value:")));
    teardown.sort();
    let mut ordered = log[..start].to_vec();
    ordered.push(format!("memo-drop:{teardown:?}"));
    ordered.extend_from_slice(&log[end..]);
    (format!("{observations:?}"), ordered)
}
fn configured(
    packrat: bool,
    cst: bool,
    strategy: LeftRecursionStrategy,
    policy: usize,
) -> RunConfig {
    let mut cfg = RunConfig {
        packrat,
        profile: true,
        left_recursion: strategy,
        ..RunConfig::default()
    };
    cfg.extensions.insert(
        "parse".into(),
        json!({"cst":cst}).as_object().unwrap().clone(),
    );
    if policy != 0 {
        let limit = match policy {
            1 => 0,
            2 => 1,
            _ => u64::MAX,
        };
        cfg.extensions.insert(
            "limits".into(),
            json!({"max_backtracks":limit}).as_object().unwrap().clone(),
        );
    }
    cfg
}
#[test]
fn alternation_preserves_left_preference_passthrough_committed_failure_restore_and_owners() {
    let mut count = 0;
    for (text, at) in [
        ("", 0),
        ("ax", 0),
        ("β\nx", 0),
        ("βx", 2),
        ("\0x", 0),
        ("xrest", 0),
    ] {
        for left in 0..10 {
            for right in 0..10 {
                for policy in 0..4 {
                    for panic_at in [0, 1, 2] {
                        for packrat in [false, true] {
                            for cst in [false, true] {
                                for strategy in
                                    [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto]
                                {
                                    let cfg = configured(packrat, cst, strategy, policy);
                                    let case = (left, right, policy, panic_at, false);
                                    assert_eq!(
                                        observe(text, at, cfg.clone(), case, true),
                                        observe(text, at, cfg, case, false),
                                        "{text:?}/{at}/{case:?}"
                                    );
                                    count += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(count, 57600);
}
#[test]
fn attempt_preserves_identity_commit_budget_and_observer_order() {
    let mut count = 0;
    for (text, at) in [
        ("", 0),
        ("ax", 0),
        ("β\nx", 0),
        ("βx", 2),
        ("\0x", 0),
        ("xrest", 0),
    ] {
        for left in 0..10 {
            for policy in 0..4 {
                for panic_at in [0, 1, 2] {
                    for packrat in [false, true] {
                        for cst in [false, true] {
                            for strategy in
                                [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto]
                            {
                                let cfg = configured(packrat, cst, strategy, policy);
                                let case = (left, 0, policy, panic_at, true);
                                assert_eq!(
                                    observe(text, at, cfg.clone(), case, true),
                                    observe(text, at, cfg, case, false),
                                    "{text:?}/{at}/{case:?}"
                                );
                                count += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(count, 5760);
}
#[test]
fn choice_keeps_success_input_and_attempt_restores_remainder_after_logging_budget_offset() {
    let cfg = configured(false, false, LeftRecursionStrategy::Auto, 0);
    let left = Parser::with_id(ParserId::from_raw(0x4000_0092), |state| {
        let input = state.input().clone();
        let rest = input.advance(2);
        state.set_input(input.advance(3));
        Reply::Ok {
            value: 7,
            span: input.span_to(&rest),
            consumed: true,
            committed: false,
            rest,
        }
    });
    let parser = left.clone().or(fail("右"));
    let mut state = ParseState::new("βx", cfg.clone());
    assert!(matches!(
        parser.parse(&mut state),
        Reply::Ok { value: 7, .. }
    ));
    assert_eq!(state.input().byte_offset(), 3);
    for original in [true, false] {
        let parser = if original {
            before_attempt(left.clone())
        } else {
            left.clone().attempt()
        };
        let mut off = ParseState::new(
            "βx",
            configured(false, false, LeftRecursionStrategy::Off, 0),
        );
        match parser.parse(&mut off) {
            Reply::Err {
                error,
                consumed,
                committed,
            } => {
                assert_eq!(error.message, LEFT_RECURSION_MESSAGE);
                assert!(!consumed && committed);
            }
            _ => panic!("Off既存拒否"),
        };
        assert_eq!(off.backtrack_count, 0);
    }
    let parser = left.attempt();
    let mut state = ParseState::new("βx", cfg);
    assert!(matches!(
        parser.parse(&mut state),
        Reply::Ok { value: 7, .. }
    ));
    assert_eq!(state.input().byte_offset(), 2);
    let child = Parser::<i32>::with_id(ParserId::from_raw(0x4000_0093), |state| {
        let input = state.input().clone();
        state.set_input(input.advance(2));
        Reply::Err {
            error: ParseError::new("左", input.position()),
            consumed: true,
            committed: false,
        }
    });
    let parser = child.attempt();
    let mut state = ParseState::new(
        "βx",
        configured(false, false, LeftRecursionStrategy::Auto, 1),
    );
    assert!(matches!(parser.parse(&mut state), Reply::Err { .. }));
    assert_eq!(state.input().byte_offset(), 0);
    assert_eq!(state.backtrack_count, 1);
    let budget = state.budget_error.as_ref().unwrap();
    assert_eq!(budget.code, Some("parser.budget.backtracks"));
    assert_eq!(budget.position.byte, 2);
    assert_eq!(state.observer.as_ref().unwrap().profile.backtracks, 1);
}
