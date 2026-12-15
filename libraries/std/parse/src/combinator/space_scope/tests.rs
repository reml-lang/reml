//! Compares whitespace scope, complete state, and ownership with the original.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
fn before_with_space<T>(term: Parser<T>, space: Parser<()>) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    Parser::with_id(term.id, move |state| {
        let previous = state.space();
        state.set_space(Some(space.clone()));
        let result = term.parse(state);
        state.set_space(previous);
        result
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
        if mode == 2 && state.input().is_empty() {
            return Reply::Err {
                error: ParseError::new("終端", state.input().position()),
                consumed: false,
                committed: false,
            };
        }
        let space = state.space();
        probe.events.lock().unwrap().1.push(format!(
            "space:{:?}:{}",
            space.as_ref().map(Parser::id),
            space.as_ref().map_or(0, |p| Arc::strong_count(&p.f))
        ));
        if mode == 3 {
            state.set_space(None);
        }
        let input = state.input().clone();
        let bytes = input
            .remaining()
            .chars()
            .next()
            .map(char::len_utf8)
            .unwrap_or(0);
        let rest = input.advance(if mode == 1 { 0 } else { bytes });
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
        if mode >= 4 || bytes == 0 && mode != 1 {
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
    case: (usize, usize, usize),
    original: bool,
) -> (String, Vec<String>) {
    let (left, policy, panic_at) = case;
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
    let left_weak = Arc::downgrade(&term.f);
    let supplied_probe = Probe {
        name: "指定空白",
        events: events.clone(),
    };
    let supplied = Parser::with_id(ParserId::from_raw(0x4000_0091), move |state| {
        supplied_probe
            .events
            .lock()
            .unwrap()
            .1
            .push("指定空白実行".into());
        Reply::Ok {
            value: (),
            span: empty_span(state.input()),
            consumed: false,
            committed: false,
            rest: state.input().clone(),
        }
    });
    let supplied_weak = Arc::downgrade(&supplied.f);
    let old_id = term.id();
    let marker = ParserId::fresh().as_u32();
    let parser = if original {
        before_with_space(term, supplied)
    } else {
        term.with_space(supplied)
    };
    let root = parser.id();
    assert_eq!(root, old_id);
    assert_eq!(ParserId::fresh().as_u32().wrapping_sub(marker), 1);
    let cloned = parser.clone();
    assert_eq!(cloned.id(), root);
    drop(cloned);
    let mut state = ParseState::new_shared(source.clone(), cfg);
    state.dsl_stack.push("外側DSL".into());
    if policy % 2 != 0 {
        let previous_probe = Probe {
            name: "元空白",
            events: events.clone(),
        };
        state.set_space(Some(Parser::with_id(
            ParserId::from_raw(0x4000_0092),
            move |state| {
                previous_probe
                    .events
                    .lock()
                    .unwrap()
                    .1
                    .push("元空白実行".into());
                Reply::Ok {
                    value: (),
                    span: empty_span(state.input()),
                    consumed: false,
                    committed: false,
                    rest: state.input().clone(),
                }
            },
        )));
    }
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
        observations.push(format!(
            "space-after:{:?}:{}:{}",
            state.space.as_ref().map(Parser::id),
            state.space.as_ref().map_or(0, |p| Arc::strong_count(&p.f)),
            supplied_weak.strong_count()
        ));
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
            "refs:{}:{}:{}:stack={:?}",
            Arc::strong_count(&source),
            left_weak.strong_count(),
            Arc::strong_count(&parser.f),
            state.dsl_stack
        ));
    }
    let start = events.lock().unwrap().1.len();
    drop(state);
    let end = events.lock().unwrap().1.len();
    drop(parser);
    assert_eq!(left_weak.strong_count(), 0);
    assert_eq!(supplied_weak.strong_count(), 0);
    assert_eq!(Arc::strong_count(&source), 1);
    assert_eq!(Arc::strong_count(&events), 1);
    let log = events.lock().unwrap().1.clone();
    let mut teardown = log[start..end].to_vec();
    assert!(teardown
        .iter()
        .all(|v| v.starts_with("drop-value:") || v.starts_with("drop-parser:")));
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
fn whitespace_scope_preserves_parser_id_input_empty_success_flags_panic_and_ownership() {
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
                for panic_at in [0, 1, 2, 3, 5] {
                    for packrat in [false, true] {
                        for cst in [false, true] {
                            for strategy in
                                [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto]
                            {
                                let cfg = configured(packrat, cst, strategy, policy);
                                let case = (left, policy, panic_at);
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
    assert_eq!(count, 9600);
}

#[test]
fn whitespace_scope_restores_settings_on_return_and_keeps_override_on_panic() {
    for original in [true, false] {
        for previous in [false, true] {
            for mode in 0..4 {
                for strategy in [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto] {
                    for packrat in [false, true] {
                        let supplied =
                            Parser::with_id(ParserId::from_raw(0x4000_00a1), |s| Reply::Ok {
                                value: (),
                                span: empty_span(s.input()),
                                consumed: false,
                                committed: false,
                                rest: s.input().clone(),
                            });
                        let old = Parser::with_id(ParserId::from_raw(0x4000_00a2), |s| Reply::Ok {
                            value: (),
                            span: empty_span(s.input()),
                            consumed: false,
                            committed: false,
                            rest: s.input().clone(),
                        });
                        let term = Parser::with_id(ParserId::from_raw(0x4000_00a0), move |s| {
                            assert_eq!(s.space().unwrap().id().as_u32(), 0x4000_00a1);
                            let input = s.input().clone();
                            s.set_input(input.advance(3));
                            if mode == 3 {
                                panic!("子panic");
                            }
                            s.set_space(None);
                            if mode == 2 {
                                Reply::Err {
                                    error: ParseError::new("拒否", input.position()),
                                    consumed: true,
                                    committed: false,
                                }
                            } else {
                                Reply::Ok {
                                    value: 7_i32,
                                    span: empty_span(&input),
                                    consumed: mode == 1,
                                    committed: mode == 1,
                                    rest: input.advance(2),
                                }
                            }
                        });
                        let marker = ParserId::fresh().as_u32();
                        let parser = if original {
                            before_with_space(term, supplied)
                        } else {
                            term.with_space(supplied)
                        };
                        assert_eq!(parser.id().as_u32(), 0x4000_00a0);
                        assert_eq!(ParserId::fresh().as_u32().wrapping_sub(marker), 1);
                        let mut state = ParseState::new(
                            "βx",
                            RunConfig {
                                packrat,
                                left_recursion: strategy,
                                ..RunConfig::default()
                            },
                        );
                        if previous {
                            state.set_space(Some(old));
                        }
                        let result = catch_unwind(AssertUnwindSafe(|| parser.parse(&mut state)));
                        if strategy == LeftRecursionStrategy::Off {
                            assert!(matches!(
                                result,
                                Ok(Reply::Err {
                                    consumed: false,
                                    committed: true,
                                    ..
                                })
                            ));
                            assert_eq!(state.input().byte_offset(), 0);
                        } else {
                            assert_eq!(state.input().byte_offset(), 3);
                            if mode == 3 {
                                assert!(result.is_err());
                            } else if mode == 2 {
                                assert!(matches!(
                                    result,
                                    Ok(Reply::Err {
                                        consumed: true,
                                        committed: false,
                                        ..
                                    })
                                ));
                            } else {
                                match result.unwrap() {
                                    Reply::Ok {
                                        value,
                                        span,
                                        consumed,
                                        committed,
                                        rest,
                                    } => {
                                        assert_eq!(value, 7);
                                        assert_eq!((span.start.byte, span.end.byte), (0, 0));
                                        assert_eq!((consumed, committed), (mode == 1, mode == 1));
                                        assert_eq!(rest.byte_offset(), 2);
                                    }
                                    _ => panic!("成功期待"),
                                }
                            }
                        }
                        assert_eq!(
                            state.space().map(|p| p.id().as_u32()),
                            if strategy != LeftRecursionStrategy::Off && mode == 3 {
                                Some(0x4000_00a1)
                            } else if previous {
                                Some(0x4000_00a2)
                            } else {
                                None
                            }
                        );
                        assert_eq!(ParserId::fresh().as_u32().wrapping_sub(marker), 2);
                    }
                }
            }
        }
    }
}
