//! Compares the skip_l and skip_r delegations with the original then and map composition.
use super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
fn before_pair<T, U>(term: Parser<T>, other: Parser<U>) -> Parser<(T, U)>
where
    T: Clone + Send + Sync + 'static,
    U: Clone + Send + Sync + 'static,
{
    Parser::new(move |state| {
        let start_input = state.input().clone();
        match term.parse(state) {
            Reply::Ok {
                value: left,
                span: _,
                consumed: left_consumed,
                committed: left_committed,
                rest: left_rest,
            } => {
                state.set_input(left_rest.clone());
                match other.parse(state) {
                    Reply::Ok {
                        value: right,
                        span: _right_span,
                        consumed: right_consumed,
                        committed: right_committed,
                        rest,
                    } => {
                        let span = span_from_inputs(&start_input, &rest);
                        state.set_input(rest.clone());
                        Reply::Ok {
                            value: (left, right),
                            span,
                            consumed: left_consumed || right_consumed,
                            committed: left_committed || right_committed,
                            rest,
                        }
                    }
                    Reply::Err {
                        error,
                        consumed,
                        committed,
                    } => {
                        state.set_input(start_input);
                        Reply::Err {
                            error,
                            consumed: left_consumed || consumed,
                            committed: left_committed || committed,
                        }
                    }
                }
            }
            Reply::Err {
                error,
                consumed,
                committed,
            } => {
                state.set_input(start_input);
                Reply::Err {
                    error,
                    consumed,
                    committed,
                }
            }
        }
    })
}
fn before_map<T, U, F>(term: Parser<T>, f: F) -> Parser<U>
where
    T: Clone + Send + Sync + 'static,
    U: Clone + Send + Sync + 'static,
    F: Fn(T) -> U + Send + Sync + 'static,
{
    Parser::with_id(term.id, move |state| match term.parse(state) {
        Reply::Ok {
            value,
            span,
            consumed,
            committed,
            rest,
        } => {
            state.set_input(rest.clone());
            Reply::Ok {
                value: f(value),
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
        } => Reply::Err {
            error,
            consumed,
            committed,
        },
    })
}
fn before_skip_l<T, U>(term: Parser<T>, other: Parser<U>) -> Parser<U>
where
    T: Clone + Send + Sync + 'static,
    U: Clone + Send + Sync + 'static,
{
    before_map(before_pair(term, other), |(_, r)| r)
}
fn before_skip_r<T, U>(term: Parser<T>, other: Parser<U>) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
    U: Clone + Send + Sync + 'static,
{
    before_map(before_pair(term, other), |(l, _)| l)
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
    let marker = ParserId::fresh().as_u32();
    let discard_left = attempt;
    let parser = if original {
        if discard_left {
            before_skip_l(term, other.clone())
        } else {
            before_skip_r(term, other.clone())
        }
    } else {
        if discard_left {
            term.skip_l(other.clone())
        } else {
            term.skip_r(other.clone())
        }
    };
    let root = parser.id();
    assert_eq!(root.as_u32().wrapping_sub(marker), 1);
    assert_eq!(ParserId::fresh().as_u32().wrapping_sub(marker), 2);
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
fn compare_projection(discard_left: bool) {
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
                                    let case = (left, right, policy, panic_at, discard_left);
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
fn discard_left_preserves_order_state_and_ownership_of_both_values() {
    compare_projection(true);
}
#[test]
fn discard_right_preserves_order_state_and_ownership_of_both_values() {
    compare_projection(false);
}

fn shown_value<T: std::fmt::Display>(reply: Reply<T>) -> Reply<String> {
    match reply {
        Reply::Ok {
            value,
            span,
            consumed,
            committed,
            rest,
        } => Reply::Ok {
            value: value.to_string(),
            span,
            consumed,
            committed,
            rest,
        },
        Reply::Err {
            error,
            consumed,
            committed,
        } => Reply::Err {
            error,
            consumed,
            committed,
        },
    }
}

fn typed_projection(discard_left: bool) {
    for original in [true, false] {
        for left_flags in [(false, false), (true, false), (false, true), (true, true)] {
            for right_flags in [(false, false), (true, false), (false, true), (true, true)] {
                for failure in 0..3 {
                    for strategy in [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto] {
                        let calls = Arc::new(Mutex::new(Vec::new()));
                        let lc = calls.clone();
                        let rc = calls.clone();
                        let left = Parser::with_id(ParserId::from_raw(0x4000_00c0), move |s| {
                            lc.lock().unwrap().push(("左", s.input().byte_offset()));
                            let input = s.input().clone();
                            s.set_input(input.advance(4));
                            if failure == 1 {
                                Reply::Err {
                                    error: ParseError::new("左拒否", input.position()),
                                    consumed: left_flags.0,
                                    committed: left_flags.1,
                                }
                            } else {
                                Reply::Ok {
                                    value: "左値".to_string(),
                                    span: empty_span(&input),
                                    consumed: left_flags.0,
                                    committed: left_flags.1,
                                    rest: input.advance(2),
                                }
                            }
                        });
                        let right = Parser::with_id(ParserId::from_raw(0x4000_00c1), move |s| {
                            rc.lock().unwrap().push(("右", s.input().byte_offset()));
                            let input = s.input().clone();
                            s.set_input(input.advance(2));
                            if failure == 2 {
                                Reply::Err {
                                    error: ParseError::new("右拒否", input.position()),
                                    consumed: right_flags.0,
                                    committed: right_flags.1,
                                }
                            } else {
                                Reply::Ok {
                                    value: 9_usize,
                                    span: empty_span(&input),
                                    consumed: right_flags.0,
                                    committed: right_flags.1,
                                    rest: input.advance(1),
                                }
                            }
                        });
                        let marker = ParserId::fresh().as_u32();
                        let root;
                        let mut state = ParseState::new(
                            "βxy",
                            RunConfig {
                                packrat: false,
                                left_recursion: strategy,
                                ..RunConfig::default()
                            },
                        );
                        let reply = if discard_left {
                            let parser = if original {
                                before_skip_l(left, right)
                            } else {
                                left.skip_l(right)
                            };
                            root = parser.id();
                            shown_value(parser.parse(&mut state))
                        } else {
                            let parser = if original {
                                before_skip_r(left, right)
                            } else {
                                left.skip_r(right)
                            };
                            root = parser.id();
                            parser.parse(&mut state)
                        };
                        assert_eq!(root.as_u32().wrapping_sub(marker), 1);
                        assert_eq!(ParserId::fresh().as_u32().wrapping_sub(marker), 2);
                        if strategy == LeftRecursionStrategy::Off {
                            match reply {
                                Reply::Err {
                                    error,
                                    consumed,
                                    committed,
                                } => {
                                    assert_eq!(error.message, LEFT_RECURSION_MESSAGE);
                                    assert_eq!((consumed, committed), (false, true));
                                }
                                _ => panic!("Off既存拒否期待"),
                            };
                            assert_eq!(*calls.lock().unwrap(), []);
                        } else {
                            assert_eq!(
                                *calls.lock().unwrap(),
                                if failure == 1 {
                                    vec![("左", 0)]
                                } else {
                                    vec![("左", 0), ("右", 2)]
                                }
                            );
                            if failure == 0 {
                                match reply {
                                    Reply::Ok {
                                        value,
                                        span,
                                        consumed,
                                        committed,
                                        rest,
                                    } => {
                                        assert_eq!(value, if discard_left { "9" } else { "左値" });
                                        assert_eq!((span.start.byte, span.end.byte), (0, 3));
                                        assert_eq!(
                                            (consumed, committed),
                                            (
                                                left_flags.0 || right_flags.0,
                                                left_flags.1 || right_flags.1
                                            )
                                        );
                                        assert_eq!(rest.byte_offset(), 3);
                                    }
                                    _ => panic!("成功期待"),
                                }
                            } else {
                                match reply {
                                    Reply::Err {
                                        error,
                                        consumed,
                                        committed,
                                    } => {
                                        assert_eq!(
                                            error.message,
                                            if failure == 1 {
                                                "左拒否"
                                            } else {
                                                "右拒否"
                                            }
                                        );
                                        assert_eq!(
                                            (consumed, committed),
                                            if failure == 1 {
                                                left_flags
                                            } else {
                                                (
                                                    left_flags.0 || right_flags.0,
                                                    left_flags.1 || right_flags.1,
                                                )
                                            }
                                        );
                                    }
                                    _ => panic!("子拒否期待"),
                                }
                            }
                        }
                        assert_eq!(
                            state.input().byte_offset(),
                            if strategy == LeftRecursionStrategy::Auto && failure == 0 {
                                3
                            } else {
                                0
                            }
                        );
                    }
                }
            }
        }
    }
}
#[test]
fn discard_left_preserves_mixed_types_flags_failure_restore_and_parser_id() {
    typed_projection(true);
}
#[test]
fn discard_right_preserves_mixed_types_flags_failure_restore_and_parser_id() {
    typed_projection(false);
}
