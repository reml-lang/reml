//! Compares drop of unused separators, accumulation, rejection, and restoration with the original.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::AtomicUsize;
fn before_separated<T: Clone + Send + Sync + 'static, U: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    sep: Parser<U>,
) -> Parser<Vec<T>> {
    Parser::new(move |state| {
        let start_input = state.input().clone();
        let mut values = Vec::new();
        let mut current_input = start_input.clone();
        let mut any_committed = false;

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
                    let err =
                        ParseError::new("繰り返し本体が空成功しました", current_input.position());
                    state.set_input(start_input);
                    return Reply::Err {
                        error: err,
                        consumed: false,
                        committed: false,
                    };
                }
                values.push(value);
                current_input = rest.clone();
                any_committed = any_committed || committed;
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
                    state.set_input(start_input.clone());
                    return Reply::Ok {
                        value: values,
                        span: empty_span(&start_input),
                        consumed: false,
                        committed: false,
                        rest: start_input,
                    };
                }
            }
        }

        loop {
            state.set_input(current_input.clone());
            match sep.parse(state) {
                Reply::Ok {
                    consumed: sep_consumed,
                    committed: sep_committed,
                    rest: sep_rest,
                    ..
                } => {
                    if !sep_consumed {
                        let err =
                            ParseError::new("セパレータが空成功しました", current_input.position());
                        state.set_input(start_input);
                        return Reply::Err {
                            error: err,
                            consumed: false,
                            committed: false,
                        };
                    }
                    current_input = sep_rest.clone();
                    any_committed = any_committed || sep_committed;
                }
                Reply::Err {
                    consumed: sep_consumed,
                    committed: sep_committed,
                    error: sep_error,
                } => {
                    if sep_consumed || sep_committed {
                        state.set_input(start_input);
                        return Reply::Err {
                            error: sep_error,
                            consumed: sep_consumed,
                            committed: sep_committed || any_committed,
                        };
                    } else {
                        state.set_input(current_input.clone());
                        let span = span_from_inputs(&start_input, &current_input);
                        return Reply::Ok {
                            value: values,
                            span,
                            consumed: true,
                            committed: any_committed,
                            rest: current_input,
                        };
                    }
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
                        );
                        state.set_input(start_input);
                        return Reply::Err {
                            error: err,
                            consumed: false,
                            committed: false,
                        };
                    }
                    values.push(value);
                    current_input = rest.clone();
                    any_committed = any_committed || committed;
                }
                Reply::Err {
                    consumed: item_consumed,
                    committed: item_committed,
                    error: item_error,
                } => {
                    if item_consumed || item_committed {
                        state.set_input(start_input);
                        return Reply::Err {
                            error: item_error,
                            consumed: item_consumed,
                            committed: item_committed || any_committed,
                        };
                    } else {
                        state.set_input(start_input);
                        let err = ParseError::new(
                            "区切りの後に要素が見つかりません",
                            current_input.position(),
                        );
                        return Reply::Err {
                            error: err,
                            consumed: true,
                            committed: any_committed,
                        };
                    }
                }
            }
        }
    })
}
type Getter = Arc<dyn Fn(bool) -> Vec<usize> + Send + Sync>;
type Stats = Arc<Mutex<Option<Getter>>>;
type Events = Arc<Mutex<Vec<String>>>;
struct Value {
    number: i32,
    serial: usize,
    events: Events,
    clones: Arc<AtomicUsize>,
    panic_at: usize,
    stats: Stats,
    packrat: bool,
}
impl Clone for Value {
    fn clone(&self) -> Self {
        let serial = self.clones.fetch_add(1, Ordering::SeqCst) + 1;
        self.events.lock().unwrap().push(format!(
            "clone:{}->{serial}:refs={:?}",
            self.serial,
            stats(&self.stats, true)
        ));
        if serial == self.panic_at {
            panic!("fixture value clone panic");
        }
        Self {
            number: self.number,
            serial,
            events: Arc::clone(&self.events),
            clones: Arc::clone(&self.clones),
            panic_at: self.panic_at,
            stats: Arc::clone(&self.stats),
            packrat: self.packrat,
        }
    }
}
impl Drop for Value {
    fn drop(&mut self) {
        self.events.lock().unwrap().push(format!(
            "drop:{}:refs={:?}",
            self.serial,
            stats(&self.stats, !self.packrat)
        ));
    }
}
struct Probe {
    name: &'static str,
    events: Events,
}
impl Probe {
    fn record(&self, message: impl Into<String>) {
        self.events.lock().unwrap().push(message.into());
    }
}
impl Drop for Probe {
    fn drop(&mut self) {
        self.record(format!("drop-parser:{}", self.name));
    }
}

fn stats(getter: &Stats, source: bool) -> Vec<usize> {
    let getter = getter.lock().unwrap().clone();
    getter.map(|f| f(source)).unwrap_or_default()
}
struct Separator(Value);
impl Clone for Separator {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}
type Fixture = (Parser<Value>, Parser<Separator>, Arc<AtomicUsize>);
fn fixture(
    mode: usize,
    panic_at: usize,
    packrat: bool,
    events: &Events,
    getter: &Stats,
) -> Fixture {
    let clones = Arc::new(AtomicUsize::new(0));
    let base = Value {
        number: 0,
        serial: 0,
        events: Arc::clone(events),
        clones: Arc::clone(&clones),
        panic_at,
        stats: Arc::clone(getter),
        packrat,
    };
    let probe = Probe {
        name: "term",
        events: Arc::clone(events),
    };
    let term = Parser::with_id(ParserId::from_raw(0x4000_0010), move |state| {
        probe.record(format!("parse:term:{}", state.input().byte_offset()));
        let start = state.input().clone();
        let later = start.byte_offset() > 0;
        if mode == 7 || mode == 12 || (later && (mode == 9 || mode == 10 || mode == 14)) {
            let rest = start.advance(1);
            state.set_input(rest);
            return Reply::Err {
                error: ParseError::new("要素の拒否", start.position()),
                consumed: mode != 10 && mode != 12,
                committed: mode != 14,
            };
        }
        if let Some(digit) = start
            .remaining()
            .chars()
            .next()
            .and_then(|ch| ch.to_digit(10))
        {
            let mut value = base.clone();
            value.number = digit as i32;
            let bytes = if mode == 6 || (later && mode == 8) {
                0
            } else {
                1
            };
            let rest = start.advance(bytes);
            state.set_input(rest.clone());
            if later && mode == 3 {
                panic!("後続要素のpanic");
            }
            Reply::Ok {
                value,
                span: start.span_to(&rest),
                consumed: bytes > 0,
                committed: mode == 15,
                rest,
            }
        } else {
            Reply::Err {
                error: ParseError::new("要素", start.position()),
                consumed: false,
                committed: false,
            }
        }
    });
    let probe = Probe {
        name: "sep",
        events: Arc::clone(events),
    };
    let base = Separator(Value {
        number: 99,
        serial: 100000,
        events: Arc::clone(events),
        clones: Arc::clone(&clones),
        panic_at,
        stats: Arc::clone(getter),
        packrat,
    });
    let sep = Parser::with_id(ParserId::from_raw(0x4000_0020), move |state| {
        probe.record(format!("parse:sep:{}", state.input().byte_offset()));
        let start = state.input().clone();
        if mode == 5 {
            return Reply::Ok {
                value: base.clone(),
                span: empty_span(&start),
                consumed: false,
                committed: false,
                rest: start,
            };
        }
        if start.remaining().starts_with(',') {
            if mode == 4 {
                return Reply::Err {
                    error: ParseError::new("区切り", start.position()),
                    consumed: false,
                    committed: false,
                };
            }
            let rest = start.advance(1);
            state.set_input(rest.clone());
            if mode == 2 {
                panic!("区切りのpanic");
            }
            if mode == 1 || mode == 11 || mode == 13 {
                return Reply::Err {
                    error: ParseError::new("区切りの拒否", start.position()),
                    consumed: mode != 11,
                    committed: mode != 13,
                };
            }
            Reply::Ok {
                value: base.clone(),
                span: start.span_to(&rest),
                consumed: true,
                committed: mode == 15,
                rest,
            }
        } else {
            Reply::Err {
                error: ParseError::new("区切り", start.position()),
                consumed: false,
                committed: false,
            }
        }
    });
    (term, sep, clones)
}
fn observe(
    text: &str,
    case: (usize, usize, bool, bool, LeftRecursionStrategy),
    before: bool,
) -> (String, Vec<String>) {
    let (mode, panic_at, packrat, cst, strategy) = case;
    let events: Events = Arc::new(Mutex::new(Vec::new()));
    let source: Arc<str> = Arc::from(text);
    let getter: Stats = Arc::new(Mutex::new(None));
    let (term, op, clones) = fixture(mode, panic_at, packrat, &events, &getter);
    let tw = Arc::downgrade(&term.f);
    let ow = Arc::downgrade(&op.f);
    let sw = Arc::downgrade(&source);
    *getter.lock().unwrap() = Some(Arc::new(move |include_source| {
        vec![
            if include_source { sw.strong_count() } else { 0 },
            tw.strong_count(),
            ow.strong_count(),
        ]
    }));
    let base = ParserId::fresh().as_u32();
    let parser = if before {
        before_separated(term.clone(), op.clone())
    } else {
        term.clone().sep_by(op.clone())
    };
    let after = ParserId::fresh().as_u32();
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
    let mut state = ParseState::new_shared(Arc::clone(&source), cfg);
    let mut replies = Vec::new();
    for _ in 0..2 {
        let reply = catch_unwind(AssertUnwindSafe(|| parser.parse(&mut state)));
        let shown = match reply {
            Ok(Reply::Ok {
                value,
                span,
                consumed,
                committed,
                rest,
            }) => format!(
                "ok:{:?}:{span:?}:{consumed}:{committed}:{rest:?}:refs={}",
                value.iter().map(|v| v.number).collect::<Vec<_>>(),
                Arc::strong_count(&source)
            ),
            Ok(Reply::Err {
                error,
                consumed,
                committed,
            }) => format!("err:{error:?}:{consumed}:{committed}"),
            Err(payload) => format!(
                "panic:{}",
                payload
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| payload.downcast_ref::<&str>().copied())
                    .unwrap_or("other")
            ),
        };
        replies.push(shown);
        state.set_input(Input::from_arc_str(Arc::clone(&source)));
    }
    let mut keys: Vec<_> = state
        .memo
        .keys()
        .map(|k| {
            let id = k.0.as_u32();
            (
                if id >= 0x4000_0000 {
                    (true, id)
                } else {
                    (false, id.wrapping_sub(base))
                },
                k.1,
            )
        })
        .collect();
    keys.sort();
    let tree = state.take_cst();
    let projection=format!("{replies:?}:fresh={}:root={}:termrefs={}:oprefs={}:{:?}:{:?}:{:?}:{keys:?}:{tree:?}:{}:{}:clones={}:source_refs={}",after.wrapping_sub(base)-1,parser.id().as_u32().wrapping_sub(base),Arc::strong_count(&term.f),Arc::strong_count(&op.f),state.input(),state.observer,state.diagnostics,state.parser_invocations,state.backtrack_count,clones.load(Ordering::SeqCst),Arc::strong_count(&source));
    let memo_phase_start = events.lock().unwrap().len();
    drop(state);
    let memo_phase_end = events.lock().unwrap().len();
    assert_eq!(Arc::strong_count(&source), 1);
    drop(term);
    drop(op);
    drop(parser);
    let owners = Arc::strong_count(&events);
    let log = events.lock().unwrap().clone();
    // HashMap teardown with RandomState has no guaranteed order, even in the original implementation. Preserve the values and their counts.
    let mut memo_drops = log[memo_phase_start..memo_phase_end].to_vec();
    assert!(memo_drops.iter().all(|event| event.starts_with("drop:")));
    memo_drops.sort();
    let mut comparison = log[..memo_phase_start].to_vec();
    comparison.push(format!("memo-drop:{memo_drops:?}"));
    comparison.extend_from_slice(&log[memo_phase_end..]);
    (format!("{projection}:owners={owners}"), comparison)
}

#[test]
fn separated_sequence_preserves_accumulation_unused_value_drop_and_failure_restore() {
    let inputs = [
        "", "1", "1,2", "1,2,3", "1,2,3,4", "1,", ",1", "1,x", "x", "12", "1+2", "1,2tail", "1,2,",
        ",", "β", "1,,2",
    ];
    let mut cases = 0;
    for text in inputs {
        for mode in 0..16 {
            for panic_at in [0, 1, 2, 3, 6, 12, 20] {
                for packrat in [false, true] {
                    for cst in [false, true] {
                        for strategy in [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto] {
                            let case = (mode, panic_at, packrat, cst, strategy);
                            assert_eq!(
                                observe(text, case, true),
                                observe(text, case, false),
                                "text={text:?} case={case:?}"
                            );
                            cases += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(cases, 14336);
    for (text, want) in [
        ("", Some(vec![])),
        ("1", Some(vec![1])),
        ("1,2,3", Some(vec![1, 2, 3])),
        ("1,", None),
    ] {
        let events: Events = Arc::new(Mutex::new(Vec::new()));
        let getter: Stats = Arc::new(Mutex::new(None));
        let (term, sep, _) = fixture(0, 0, false, &events, &getter);
        let parser = term.sep_by(sep);
        let mut state = ParseState::new(
            text,
            RunConfig {
                packrat: false,
                left_recursion: LeftRecursionStrategy::Auto,
                ..RunConfig::default()
            },
        );
        match parser.parse(&mut state) {
            Reply::Ok {
                value, span, rest, ..
            } => {
                assert_eq!(Some(value.iter().map(|v| v.number).collect()), want);
                assert_eq!(span.start.byte, 0);
                assert_eq!(span.end.byte, text.len());
                assert_eq!(rest.byte_offset(), text.len());
            }
            Reply::Err { .. } => assert_eq!(want, None),
        }
    }
}
