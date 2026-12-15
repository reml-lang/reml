//! Compares the original repetition implementation and verifies limit priority, empty success, and committed failures.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
fn before_repeat<T>(term: Parser<T>, min: usize, max: Option<usize>) -> Parser<Vec<T>>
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
            if let Some(limit) = max {
                if values.len() >= limit {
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
                    } else if values.len() >= min {
                        state.set_input(current_input.clone());
                        let span = span_from_inputs(&start_input, &current_input);
                        return Reply::Ok {
                            value: values,
                            span,
                            consumed: any_consumed,
                            committed: any_committed,
                            rest: current_input,
                        };
                    } else {
                        state.set_input(start_input);
                        let err = ParseError::new(
                            "指定回数の繰り返しに失敗しました",
                            current_input.position(),
                        );
                        return Reply::Err {
                            error: err,
                            consumed: false,
                            committed: false,
                        };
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
    case: (usize, usize, usize, usize, Option<usize>),
    original: bool,
) -> (String, Vec<String>) {
    let (left, policy, panic_at, min, max) = case;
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
        before_repeat(term, min, max)
    } else {
        term.repeat(min, max)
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
fn bounded_repetition_preserves_limits_input_flags_panic_and_ownership() {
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
                                for (min, max) in [
                                    (0, None),
                                    (1, None),
                                    (2, None),
                                    (usize::MAX, None),
                                    (0, Some(0)),
                                    (2, Some(0)),
                                    (0, Some(1)),
                                    (2, Some(1)),
                                    (2, Some(2)),
                                    (0, Some(usize::MAX)),
                                    (usize::MAX, Some(usize::MAX)),
                                ] {
                                    let cfg = configured(packrat, cst, strategy, policy);
                                    let case = (left, policy, panic_at, min, max);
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
    assert_eq!(count, 105600);
}
#[test]
fn bounded_repetition_checks_max_first_and_preserves_rejection_empty_success_and_flags() {
    let mut count = 0;
    for original in [true, false] {
        for min in [0, 1, 2, 3, usize::MAX] {
            for max in [None, Some(0), Some(1), Some(2), Some(usize::MAX)] {
                for flags in 0..8 {
                    for zero in [false, true] {
                        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
                        let counted = calls.clone();
                        let term = Parser::new(move |state| {
                            counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                            let input = state.input().clone();
                            let bytes = input
                                .remaining()
                                .chars()
                                .next()
                                .map(char::len_utf8)
                                .unwrap_or(0);
                            state.set_input(input.advance(input.remaining().len()));
                            if bytes > 0 {
                                Reply::Ok {
                                    value: 7_i32,
                                    span: empty_span(&input),
                                    consumed: !zero,
                                    committed: flags & 1 != 0,
                                    rest: input.advance(if zero { 0 } else { bytes }),
                                }
                            } else {
                                Reply::Err {
                                    error: ParseError::new("子拒否", input.position()),
                                    consumed: flags & 2 != 0,
                                    committed: flags & 4 != 0,
                                }
                            }
                        });
                        let marker = ParserId::fresh().as_u32();
                        let parser = if original {
                            before_repeat(term, min, max)
                        } else {
                            term.repeat(min, max)
                        };
                        assert_eq!(parser.id().as_u32().wrapping_sub(marker), 1);
                        assert_eq!(ParserId::fresh().as_u32().wrapping_sub(marker), 2);
                        let mut state = ParseState::new(
                            "βx",
                            RunConfig {
                                packrat: false,
                                left_recursion: LeftRecursionStrategy::Auto,
                                ..RunConfig::default()
                            },
                        );
                        let limit = max.unwrap_or(usize::MAX);
                        let n = limit.min(2);
                        let capped = limit <= 2;
                        let ok = limit == 0 || !zero && (capped || flags & 6 == 0 && n >= min);
                        let expected_calls = if limit == 0 {
                            0
                        } else if zero {
                            1
                        } else {
                            n + usize::from(!capped)
                        };
                        match parser.parse(&mut state) {
                            Reply::Ok {
                                value,
                                span,
                                consumed,
                                committed,
                                rest,
                            } => {
                                assert!(ok);
                                assert_eq!(value, vec![7; n]);
                                let end = match n {
                                    0 => 0,
                                    1 => 2,
                                    _ => 3,
                                };
                                assert_eq!((span.start.byte, span.end.byte), (0, end));
                                assert_eq!(rest.byte_offset(), end);
                                assert_eq!(state.input().byte_offset(), end);
                                assert_eq!(consumed, n > 0);
                                assert_eq!(committed, n > 0 && flags & 1 != 0);
                            }
                            Reply::Err {
                                error,
                                consumed,
                                committed,
                            } => {
                                assert!(!ok);
                                assert_eq!(state.input().byte_offset(), 0);
                                if zero {
                                    assert_eq!(error.code, Some("parse.repeat.empty_success"));
                                    assert!(!consumed && !committed);
                                    assert_eq!(error.position.byte, 0);
                                } else if flags & 6 != 0 {
                                    assert_eq!(error.message, "子拒否");
                                    assert_eq!(consumed, flags & 2 != 0);
                                    assert_eq!(committed, flags & 4 != 0 || flags & 1 != 0);
                                    assert_eq!(error.position.byte, 3);
                                } else {
                                    assert_eq!(error.message, "指定回数の繰り返しに失敗しました");
                                    assert!(!consumed && !committed);
                                    assert_eq!(error.position.byte, 3);
                                }
                            }
                        }
                        assert_eq!(
                            calls.load(std::sync::atomic::Ordering::SeqCst),
                            expected_calls
                        );
                        assert_eq!(ParserId::fresh().as_u32().wrapping_sub(marker), 3);
                        count += 1;
                    }
                }
            }
        }
    }
    assert_eq!(count, 800);
}
