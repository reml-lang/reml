//! Compares progress, restoration, drops, and callbacks with the original chain implementation.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::AtomicUsize;

fn before_chain<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    op: Parser<BinaryOp<T>>,
) -> Parser<T> {
    Parser::new(move |state| {
        let start_input = state.input().clone();
        let mut current_input = start_input.clone();
        state.set_input(current_input.clone());
        let reply = match term.parse(state) {
            Reply::Ok {
                value,
                span,
                consumed,
                committed,
                rest,
            } => {
                current_input = rest.clone();
                (value, span, consumed, committed)
            }
            err @ Reply::Err { .. } => {
                state.set_input(start_input);
                return err;
            }
        };

        let mut acc = reply.0;
        let mut acc_span = reply.1;
        let mut any_consumed = reply.2;
        let mut any_committed = reply.3;

        loop {
            let iter_input = current_input.clone();
            state.set_input(iter_input.clone());
            let step = op
                .clone()
                .spanned()
                .then(cut_here())
                .and_then(|((operator, span), ())| {
                    if span.start.byte == span.end.byte {
                        fail("chain operator succeeded without consuming input")
                    } else {
                        ok(operator)
                    }
                })
                .then(term.clone());
            match step.parse(state) {
                Reply::Ok {
                    value: (f, rhs),
                    span: rhs_span,
                    consumed,
                    committed,
                    rest,
                } => {
                    if !consumed {
                        let err =
                            ParseError::new("繰り返し本体が空成功しました", iter_input.position());
                        state.set_input(start_input);
                        return Reply::Err {
                            error: err,
                            consumed: false,
                            committed: false,
                        };
                    }
                    acc = (*f)(acc, rhs);
                    acc_span = Span::new(acc_span.start, rhs_span.end);
                    any_consumed = true;
                    any_committed = any_committed || committed;
                    current_input = rest.clone();
                }
                Reply::Err {
                    consumed,
                    committed,
                    error,
                } => {
                    state.set_input(iter_input);
                    if consumed || committed {
                        state.set_input(start_input);
                        return Reply::Err {
                            error,
                            consumed,
                            committed: committed || any_committed,
                        };
                    } else {
                        state.set_input(current_input.clone());
                        let span = Span::new(acc_span.start, current_input.position());
                        return Reply::Ok {
                            value: acc,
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
type Fixture = (Parser<Value>, Parser<BinaryOp<Value>>, Arc<AtomicUsize>);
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
    let term_probe = Probe {
        name: "term",
        events: Arc::clone(events),
    };
    let term = Parser::with_id(ParserId::from_raw(0x4000_0010), move |state| {
        term_probe.record(format!("parse:term:{}", state.input().byte_offset()));
        let start = state.input().clone();
        if mode == 7 {
            let rest = start.advance(1);
            state.set_input(rest);
            return Reply::Err {
                error: ParseError::new("term consumed refusal", start.position()),
                consumed: true,
                committed: true,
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
            let bytes = if mode == 6 { 0 } else { 1 };
            let rest = start.advance(bytes);
            state.set_input(rest.clone());
            Reply::Ok {
                value,
                span: start.span_to(&rest),
                consumed: bytes > 0,
                committed: false,
                rest,
            }
        } else {
            Reply::Err {
                error: ParseError::new("term", start.position()),
                consumed: false,
                committed: false,
            }
        }
    });
    let effect = Probe {
        name: "binary",
        events: Arc::clone(events),
    };
    let output = Value {
        number: 0,
        serial: 100000,
        events: Arc::clone(events),
        clones: Arc::clone(&clones),
        panic_at,
        stats: Arc::clone(getter),
        packrat,
    };
    let value: BinaryOp<Value> = Arc::new(move |lhs, rhs| {
        effect.record(format!(
            "apply:{}:{}:{}",
            effect.name, lhs.number, rhs.number
        ));
        if mode == 3 {
            panic!("fixture left fold panic");
        }
        let mut out = output.clone();
        out.number = lhs.number * 10 + rhs.number;
        out
    });
    let probe = Probe {
        name: "op",
        events: Arc::clone(events),
    };
    let op = Parser::with_id(ParserId::from_raw(0x4000_0020), move |state| {
        probe.record(format!(
            "parse:{}:{}",
            probe.name,
            state.input().byte_offset()
        ));
        let start = state.input().clone();
        if mode == 5 {
            return Reply::Ok {
                value: value.clone(),
                span: empty_span(&start),
                consumed: false,
                committed: false,
                rest: start,
            };
        }
        if mode == 6 {
            return Reply::Ok {
                value: value.clone(),
                span: Span::new(
                    start.position(),
                    InputPosition {
                        byte: start.byte_offset() + 1,
                        ..start.position()
                    },
                ),
                consumed: false,
                committed: false,
                rest: start,
            };
        }
        if start.remaining().starts_with('+') {
            if mode == 4 {
                return Reply::Err {
                    error: ParseError::new("op", start.position()),
                    consumed: false,
                    committed: false,
                };
            }
            let rest = start.advance(1);
            state.set_input(rest.clone());
            if mode == 2 {
                panic!("fixture left operator panic");
            }
            if mode == 1 {
                return Reply::Err {
                    error: ParseError::new("op", start.position()),
                    consumed: true,
                    committed: true,
                };
            }
            Reply::Ok {
                value: value.clone(),
                span: start.span_to(&rest),
                consumed: true,
                committed: false,
                rest,
            }
        } else {
            Reply::Err {
                error: ParseError::new("op", start.position()),
                consumed: false,
                committed: false,
            }
        }
    });
    (term, op, clones)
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
        before_chain(term.clone(), op.clone())
    } else {
        chainl1(term.clone(), op.clone())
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
                "ok:{}:{span:?}:{consumed}:{committed}:{rest:?}:refs={}",
                value.number,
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
fn left_chain_preserves_accumulation_restoration_and_terminator_drop() {
    let inputs = [
        "", "1", "1+2", "1+2+3", "1+2+3+4", "1+", "+1", "1+x", "x", "12", "1*2", "1+2tail", "1+2+",
        "+", "β", "1++2",
    ];
    let mut cases = 0;
    for text in inputs {
        for mode in 0..8 {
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
    assert_eq!(cases, 7168);
    let events: Events = Arc::new(Mutex::new(Vec::new()));
    let getter: Stats = Arc::new(Mutex::new(None));
    let (term, op, _) = fixture(0, 0, false, &events, &getter);
    let parser = chainl1(term, op);
    let mut state = ParseState::new(
        "1+2+3",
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
            assert_eq!(value.number, 123);
            assert_eq!(span.start.byte, 0);
            assert_eq!(span.end.byte, 5);
            assert_eq!(rest.byte_offset(), 5);
        }
        _ => panic!("expected left association"),
    }
}
