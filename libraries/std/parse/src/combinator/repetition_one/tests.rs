//! Compares both original repetition implementations. Checks dynamic many IDs by relative creation order.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
fn before_many<T>(term: Parser<T>) -> Parser<Vec<T>>
where
    T: Clone + Send + Sync + 'static,
{
    Parser::new(move |state| {
        let mut values = Vec::new();
        let start_input = state.input().clone();
        let mut current_input = start_input.clone();
        let mut any_consumed = false;
        let mut any_committed = false;

        loop {
            state.set_input(current_input.clone());
            match term.parse(state) {
                Reply::Ok {
                    value,
                    consumed,
                    committed,
                    rest,
                    ..
                } => {
                    if !consumed {
                        let err = ParseError::new(
                            "繰り返し本体が空成功しました",
                            current_input.position(),
                        )
                        .with_code("parse.repeat.empty_success");
                        state.set_input(start_input);
                        return Reply::Err {
                            error: err,
                            consumed: false,
                            committed: false,
                        };
                    }
                    any_consumed = true;
                    any_committed = any_committed || committed;
                    current_input = rest.clone();
                    values.push(value);
                }
                Reply::Err {
                    consumed,
                    committed,
                    error,
                } => {
                    if consumed || committed {
                        state.set_input(start_input);
                        return Reply::Err {
                            error,
                            consumed,
                            committed: committed || any_committed,
                        };
                    } else {
                        state.set_input(current_input.clone());
                        let span = span_from_inputs(&start_input, &current_input);
                        return Reply::Ok {
                            value: values,
                            span,
                            consumed: any_consumed,
                            committed: any_committed,
                            rest: current_input,
                        };
                    }
                }
            }
        }
    })
}
fn before_many1<T>(term: Parser<T>) -> Parser<Vec<T>>
where
    T: Clone + Send + Sync + 'static,
{
    Parser::new(move |state| {
        let start_input = state.input().clone();
        match before_many(term.clone()).parse(state) {
            Reply::Ok {
                value,
                consumed,
                committed,
                rest,
                span,
            } => {
                if value.is_empty() {
                    state.set_input(start_input);
                    let err =
                        ParseError::new("1 回以上の繰り返しが必要です", state.input().position());
                    Reply::Err {
                        error: err,
                        consumed: false,
                        committed: false,
                    }
                } else {
                    state.set_input(rest.clone());
                    Reply::Ok {
                        value,
                        span,
                        consumed,
                        committed,
                        rest,
                    }
                }
            }
            err @ Reply::Err { .. } => err,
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
        if mode == 2 && state.input().is_empty() {
            return Reply::Err {
                error: ParseError::new("終端", state.input().position()),
                consumed: false,
                committed: false,
            };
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
    let marker = ParserId::fresh().as_u32();
    let parser = if original {
        before_many1(term)
    } else {
        term.many1()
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
                "ok:{:?}:{span:?}:{consumed}:{committed}:{rest:?}",
                value.iter().map(|v| v.serial).collect::<Vec<_>>()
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
            .map(|(id, at)| {
                (
                    if *id == root {
                        0
                    } else if id.as_u32().wrapping_sub(marker) < 1024 {
                        0x7000_0000 + id.as_u32().wrapping_sub(marker)
                    } else {
                        id.as_u32()
                    },
                    *at,
                )
            })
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
fn one_or_more_preserves_legacy_input_empty_success_flags_panic_and_ownership() {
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
fn one_or_more_preserves_minimum_rejection_empty_success_flags_and_id_order() {
    for original in [true, false] {
        for mode in 0..5 {
            for strategy in [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto] {
                for packrat in [false, true] {
                    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
                    let counted = calls.clone();
                    let term = Parser::new(move |state| {
                        counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        let input = state.input().clone();
                        let rest = input.advance(if mode == 1 {
                            0
                        } else {
                            input
                                .remaining()
                                .chars()
                                .next()
                                .map(char::len_utf8)
                                .unwrap_or(0)
                        });
                        state.set_input(input.advance(input.remaining().len()));
                        if mode < 2 && !input.is_empty() {
                            Reply::Ok {
                                value: 7_i32,
                                span: empty_span(&input),
                                consumed: mode == 0,
                                committed: mode == 0,
                                rest,
                            }
                        } else {
                            Reply::Err {
                                error: ParseError::new("子拒否", input.position()),
                                consumed: mode == 3,
                                committed: mode == 4,
                            }
                        }
                    });
                    let marker = ParserId::fresh().as_u32();
                    let parser = if original {
                        before_many1(term)
                    } else {
                        term.many1()
                    };
                    assert_eq!(parser.id().as_u32().wrapping_sub(marker), 1);
                    assert_eq!(ParserId::fresh().as_u32().wrapping_sub(marker), 2);
                    let mut state = ParseState::new(
                        "βx",
                        RunConfig {
                            packrat,
                            left_recursion: strategy,
                            ..RunConfig::default()
                        },
                    );
                    match parser.parse(&mut state) {
                        Reply::Ok {
                            value,
                            span,
                            consumed,
                            committed,
                            rest,
                        } => {
                            assert_eq!(mode, 0);
                            assert_eq!(value, vec![7, 7]);
                            assert_eq!((span.start.byte, span.end.byte), (0, 3));
                            assert!(consumed && committed);
                            assert_eq!(rest.byte_offset(), 3);
                            assert_eq!(state.input().byte_offset(), 3);
                        }
                        Reply::Err {
                            error,
                            consumed,
                            committed,
                        } => {
                            assert_eq!(state.input().byte_offset(), 0);
                            match mode {
                                1 => {
                                    assert_eq!(error.code, Some("parse.repeat.empty_success"));
                                    assert!(!consumed && !committed);
                                }
                                2 => {
                                    assert_eq!(error.message, "1 回以上の繰り返しが必要です");
                                    assert!(!consumed && !committed);
                                }
                                3 => {
                                    assert_eq!(error.message, "子拒否");
                                    assert!(consumed && !committed);
                                }
                                4 => {
                                    assert_eq!(error.message, "子拒否");
                                    assert!(!consumed && committed);
                                }
                                _ => panic!("期待成功"),
                            }
                        }
                    }
                    assert_eq!(
                        calls.load(std::sync::atomic::Ordering::SeqCst),
                        if mode == 0 { 3 } else { 1 }
                    );
                    assert_eq!(ParserId::fresh().as_u32().wrapping_sub(marker), 4);
                }
            }
        }
    }
}
