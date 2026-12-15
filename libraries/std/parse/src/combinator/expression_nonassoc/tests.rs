//! Compares failure, fallback, captures, clones, and drops with the original implementation.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::AtomicUsize;

fn before_nonassoc<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    op: Parser<BinaryOp<T>>,
) -> Parser<T> {
    term.clone().and_then(move |lhs| {
        let lhs_for_ok = lhs.clone();
        let op = op.clone();
        let trailing_op = op.clone();
        let term = term.clone();
        op.and_then(move |f| {
            let term = term.clone();
            let lhs_for_map = lhs.clone();
            term.map(move |rhs| (*f)(lhs_for_map.clone(), rhs))
        })
        .and_then(move |value| {
            let value = value.clone();
            trailing_op
                .clone()
                .not_followed_by()
                .map(move |_| value.clone())
        })
        .or(ok(lhs_for_ok))
    })
}

type Events = Arc<Mutex<Vec<String>>>;
struct Value {
    number: i32,
    serial: usize,
    events: Events,
    clones: Arc<AtomicUsize>,
    panic_at: usize,
}
impl Clone for Value {
    fn clone(&self) -> Self {
        let serial = self.clones.fetch_add(1, Ordering::SeqCst) + 1;
        self.events
            .lock()
            .unwrap()
            .push(format!("clone:{}->{serial}", self.serial));
        if serial == self.panic_at {
            panic!("fixture value clone panic");
        }
        Self {
            number: self.number,
            serial,
            events: Arc::clone(&self.events),
            clones: Arc::clone(&self.clones),
            panic_at: self.panic_at,
        }
    }
}
impl Drop for Value {
    fn drop(&mut self) {
        self.events
            .lock()
            .unwrap()
            .push(format!("drop:{}", self.serial));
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

type Fixture = (Parser<Value>, Parser<BinaryOp<Value>>, Arc<AtomicUsize>);
fn fixture(mode: usize, panic_at: usize, events: &Events) -> Fixture {
    let clones = Arc::new(AtomicUsize::new(0));
    let base = Value {
        number: 0,
        serial: 0,
        events: Arc::clone(events),
        clones: Arc::clone(&clones),
        panic_at,
    };
    let term_probe = Probe {
        name: "term",
        events: Arc::clone(events),
    };
    let term = Parser::with_id(ParserId::from_raw(0x4000_0010), move |state| {
        term_probe.record(format!("parse:term:{}", state.input().byte_offset()));
        let start = state.input().clone();
        if let Some(digit) = start
            .remaining()
            .chars()
            .next()
            .and_then(|ch| ch.to_digit(10))
        {
            let mut value = base.clone();
            value.number = digit as i32;
            let rest = start.advance(1);
            state.set_input(rest.clone());
            Reply::Ok {
                value,
                span: start.span_to(&rest),
                consumed: true,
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
    };
    let value: BinaryOp<Value> = Arc::new(move |lhs, rhs| {
        effect.record(format!(
            "apply:{}:{}:{}",
            effect.name, lhs.number, rhs.number
        ));
        if mode == 3 {
            panic!("fixture binary build panic");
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
                panic!("fixture binary parser panic");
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
    let (term, op, clones) = fixture(mode, panic_at, &events);
    let base = ParserId::fresh().as_u32();
    let parser = if before {
        before_nonassoc(term.clone(), op.clone())
    } else {
        infix_nonassoc(term.clone(), op.clone())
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
    let source: Arc<str> = Arc::from(text);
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
fn nonassociative_operators_preserve_fallback_rejection_capture_clone_and_drop() {
    let inputs = [
        "",
        "1",
        "1+2",
        "1+2+3",
        "1+",
        "+1",
        "1+x",
        "x",
        "12",
        "1*2",
        "1+2tail",
        "1+2+",
        "+",
        "β",
        "1++2",
        "1+2+3tail",
    ];
    let mut cases = 0;
    for text in inputs {
        for mode in 0..6 {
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
    assert_eq!(cases, 5376);
    let events: Events = Arc::new(Mutex::new(Vec::new()));
    let (term, op, _) = fixture(0, 0, &events);
    let parser = infix_nonassoc(term, op);
    for (text, expected, offset) in [("1", 1, 1), ("1+2", 12, 3), ("1+2tail", 12, 3)] {
        let mut state = ParseState::new(
            text,
            RunConfig {
                packrat: false,
                left_recursion: LeftRecursionStrategy::Auto,
                ..RunConfig::default()
            },
        );
        match parser.parse(&mut state) {
            Reply::Ok { value, rest, .. } => {
                assert_eq!(value.number, expected);
                assert_eq!(rest.byte_offset(), offset);
            }
            _ => panic!("expected nonassoc success"),
        }
    }
    let mut state = ParseState::new(
        "1+2+3",
        RunConfig {
            packrat: false,
            left_recursion: LeftRecursionStrategy::Auto,
            ..RunConfig::default()
        },
    );
    assert!(matches!(parser.parse(&mut state), Reply::Err { .. }));
}
