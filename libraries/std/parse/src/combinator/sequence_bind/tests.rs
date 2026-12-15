//! Compares construction of the next parser, state, flags, and ownership with the original.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
fn before_bind<T, U, F>(term: Parser<T>, f: F) -> Parser<U>
where
    T: Clone + Send + Sync + 'static,
    U: Clone + Send + Sync + 'static,
    F: Fn(T) -> Parser<U> + Send + Sync + 'static,
{
    Parser::new(move |state| {
        let start_input = state.input().clone();
        match term.parse(state) {
            Reply::Ok {
                value,
                consumed,
                committed: left_committed,
                rest,
                ..
            } => {
                state.set_input(rest.clone());
                let next = f(value);
                match next.parse(state) {
                    Reply::Ok {
                        value: out,
                        span,
                        consumed: next_consumed,
                        committed: next_committed,
                        rest,
                    } => {
                        state.set_input(rest.clone());
                        Reply::Ok {
                            value: out,
                            span,
                            consumed: consumed || next_consumed,
                            committed: left_committed || next_committed,
                            rest,
                        }
                    }
                    Reply::Err {
                        error,
                        consumed: next_consumed,
                        committed,
                    } => {
                        state.set_input(start_input);
                        Reply::Err {
                            error,
                            consumed: consumed || next_consumed,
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
    case: (usize, usize, usize, usize, usize),
    original: bool,
) -> (String, Vec<String>) {
    let (left, right, policy, panic_at, factory_mode) = case;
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
    let base = other.clone();
    let probe = Probe {
        name: "生成",
        events: events.clone(),
    };
    let factory = move |left: Value| {
        probe.events.lock().unwrap().1.push(format!(
            "factory:{}:{}",
            left.serial,
            left.source.strong_count()
        ));
        if factory_mode == 2 {
            panic!("次parser生成panic");
        }
        if factory_mode == 0 {
            return base.clone();
        }
        let next = base.clone();
        let next_probe = Probe {
            name: "生成子",
            events: probe.events.clone(),
        };
        Parser::with_id(ParserId::from_raw(0x4000_0095), move |state| {
            std::hint::black_box(&left);
            next_probe.events.lock().unwrap().1.push(format!(
                "held:{}:{}",
                left.serial,
                state.input().byte_offset()
            ));
            next.parse(state)
        })
    };
    let parser = if original {
        before_bind(term, factory)
    } else {
        term.and_then(factory)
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

#[test]
fn dynamic_sequence_preserves_construction_order_child_flags_input_panic_and_ownership() {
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
                for factory in 0..3 {
                    for policy in 0..4 {
                        for panic_at in [0, 1, 2] {
                            for packrat in [false, true] {
                                for cst in [false, true] {
                                    for strategy in
                                        [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto]
                                    {
                                        let cfg = configured(packrat, cst, strategy, policy);
                                        let case = (left, right, policy, panic_at, factory);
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
    }
    assert_eq!(count, 172800);
}
#[test]
fn dynamic_sequence_builds_once_after_left_rest_and_preserves_next_span_flags_and_restore() {
    for original in [true, false] {
        for left_flags in [(false, false), (true, false), (false, true), (true, true)] {
            for right_flags in [(false, false), (true, false), (false, true), (true, true)] {
                for left_fails in [false, true] {
                    for right_fails in [false, true] {
                        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
                        let observed = calls.clone();
                        let left = Parser::with_id(ParserId::from_raw(0x4000_0092), move |state| {
                            let start = state.input().clone();
                            let rest = start.advance(2);
                            state.set_input(start.advance(3));
                            if left_fails {
                                Reply::Err {
                                    error: ParseError::new("左", start.position()),
                                    consumed: left_flags.0,
                                    committed: left_flags.1,
                                }
                            } else {
                                Reply::Ok {
                                    value: 7,
                                    span: empty_span(&start),
                                    consumed: left_flags.0,
                                    committed: left_flags.1,
                                    rest,
                                }
                            }
                        });
                        let factory = move |value| {
                            assert_eq!(value, 7);
                            observed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                            Parser::new(move |state| {
                                assert_eq!(state.input().byte_offset(), 2);
                                let start = state.input().clone();
                                let rest = start.advance(1);
                                state.set_input(rest.clone());
                                if right_fails {
                                    Reply::Err {
                                        error: ParseError::new("右", start.position()),
                                        consumed: right_flags.0,
                                        committed: right_flags.1,
                                    }
                                } else {
                                    Reply::Ok {
                                        value: "右".to_string(),
                                        span: empty_span(&start),
                                        consumed: right_flags.0,
                                        committed: right_flags.1,
                                        rest,
                                    }
                                }
                            })
                        };
                        let marker = ParserId::fresh().as_u32();
                        let parser = if original {
                            before_bind(left, factory)
                        } else {
                            left.and_then(factory)
                        };
                        assert_eq!(parser.id().as_u32().wrapping_sub(marker), 1);
                        let mut state = ParseState::new(
                            "βxy",
                            configured(false, false, LeftRecursionStrategy::Off, 0),
                        );
                        match parser.parse(&mut state) {
                            Reply::Ok {
                                value,
                                span,
                                consumed,
                                committed,
                                rest,
                            } => {
                                assert!(!left_fails && !right_fails);
                                assert_eq!(value, "右");
                                assert_eq!(span.start.byte, 2);
                                assert_eq!(span.end.byte, 2);
                                assert_eq!(rest.byte_offset(), 3);
                                assert_eq!(state.input().byte_offset(), 3);
                                assert_eq!(
                                    (consumed, committed),
                                    (left_flags.0 || right_flags.0, left_flags.1 || right_flags.1)
                                );
                            }
                            Reply::Err {
                                error,
                                consumed,
                                committed,
                            } => {
                                assert!(left_fails || right_fails);
                                assert_eq!(error.message, if left_fails { "左" } else { "右" });
                                assert_eq!(error.position.byte, if left_fails { 0 } else { 2 });
                                assert_eq!(state.input().byte_offset(), 0);
                                assert_eq!(
                                    (consumed, committed),
                                    if left_fails {
                                        left_flags
                                    } else {
                                        (
                                            left_flags.0 || right_flags.0,
                                            left_flags.1 || right_flags.1,
                                        )
                                    }
                                );
                            }
                        }
                        assert_eq!(
                            calls.load(std::sync::atomic::Ordering::SeqCst),
                            usize::from(!left_fails)
                        );
                        assert_eq!(
                            ParserId::fresh().as_u32().wrapping_sub(marker),
                            if left_fails { 2 } else { 3 }
                        );
                        assert_eq!(state.backtrack_count, 0);
                    }
                }
            }
        }
    }
}
