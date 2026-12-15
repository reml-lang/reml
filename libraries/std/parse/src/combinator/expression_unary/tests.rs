//! Compares clone, drop, capture, and ordering behavior against the original unary and choice implementations.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::AtomicUsize;

fn before_choice<T: Clone + Send + Sync + 'static>(ops: &[Parser<T>]) -> Option<Parser<T>> {
    match ops.len() {
        0 => None,
        1 => Some(ops[0].clone()),
        _ => Some(choice(ops.to_vec())),
    }
}

fn before_unary<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    prefix: Option<Parser<UnaryOp<T>>>,
    postfix: Option<Parser<UnaryOp<T>>>,
) -> Parser<T> {
    let prefix_many = prefix.map(|p| p.many()).unwrap_or_else(|| ok(Vec::new()));
    let postfix_many = postfix.map(|p| p.many()).unwrap_or_else(|| ok(Vec::new()));
    prefix_many.and_then(move |pres| {
        let postfix_many = postfix_many.clone();
        let term = term.clone();
        term.and_then(move |core| {
            let pres_clone = pres.clone();
            postfix_many.clone().map(move |posts| {
                let with_prefix = pres_clone
                    .iter()
                    .rev()
                    .fold(core.clone(), |acc, f| (**f)(acc));
                posts.into_iter().fold(with_prefix, |acc, f| (*f)(acc))
            })
        })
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

type Fixture = (
    Parser<Value>,
    Option<Parser<UnaryOp<Value>>>,
    Option<Parser<UnaryOp<Value>>>,
    Arc<AtomicUsize>,
);

fn fixture(mask: usize, mode: usize, panic_at: usize, events: &Events) -> Fixture {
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
    let make = |name: &'static str, want: char, id: u32, factor: i32, tag: i32| {
        let effect = Probe {
            name,
            events: Arc::clone(events),
        };
        let value = Value {
            number: 0,
            serial: 100000 + id as usize,
            events: Arc::clone(events),
            clones: Arc::clone(&clones),
            panic_at,
        };
        let op: UnaryOp<Value> = Arc::new(move |x| {
            effect.record(format!("apply:{}:{}", effect.name, x.number));
            if mode == 3 {
                panic!("fixture unary build panic");
            }
            let mut out = value.clone();
            out.number = x.number * factor + tag;
            out
        });
        let parser_probe = Probe {
            name,
            events: Arc::clone(events),
        };
        Parser::with_id(ParserId::from_raw(id), move |state| {
            parser_probe.record(format!(
                "parse:{}:{}",
                parser_probe.name,
                state.input().byte_offset()
            ));
            let start = state.input().clone();
            if start.remaining().starts_with(want) {
                let rest = start.advance(want.len_utf8());
                state.set_input(rest.clone());
                if mode == 2 {
                    panic!("fixture unary parser panic");
                }
                if mode == 1 {
                    return Reply::Err {
                        error: ParseError::new(name, start.position()),
                        consumed: true,
                        committed: true,
                    };
                }
                Reply::Ok {
                    value: op.clone(),
                    span: start.span_to(&rest),
                    consumed: true,
                    committed: false,
                    rest,
                }
            } else {
                Reply::Err {
                    error: ParseError::new(name, start.position()),
                    consumed: false,
                    committed: false,
                }
            }
        })
    };
    let prefix = if mask & 1 != 0 {
        choice_ops(&[
            make("prefix+", '+', 0x4000_0020, 2, 1),
            make("prefix~", '~', 0x4000_0030, 3, 2),
        ])
    } else {
        None
    };
    let postfix = if mask & 2 != 0 {
        choice_ops(&[
            make("postfix!", '!', 0x4000_0040, 4, 3),
            make("postfix#", '#', 0x4000_0050, 5, 4),
        ])
    } else {
        None
    };
    (term, prefix, postfix, clones)
}
fn observe(
    text: &str,
    case: (usize, usize, usize, bool, bool, LeftRecursionStrategy),
    before: bool,
) -> (String, Vec<String>) {
    let (mask, mode, panic_at, packrat, cst, strategy) = case;
    let events: Events = Arc::new(Mutex::new(Vec::new()));
    let (term, prefix, postfix, clones) = fixture(mask, mode, panic_at, &events);
    let base = ParserId::fresh().as_u32();
    let parser = if before {
        before_unary(term.clone(), prefix.clone(), postfix.clone())
    } else {
        apply_prefix_postfix(term.clone(), prefix.clone(), postfix.clone())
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
    let projection=format!("{replies:?}:fresh={}:root={}:termrefs={}:prefixrefs={}:{:?}:{:?}:{:?}:{keys:?}:{tree:?}:{}:{}:clones={}:source_refs={}",after.wrapping_sub(base)-1,parser.id().as_u32().wrapping_sub(base),Arc::strong_count(&term.f),prefix.as_ref().map(|p| Arc::strong_count(&p.f)).unwrap_or(0),state.input(),state.observer,state.diagnostics,state.parser_invocations,state.backtrack_count,clones.load(Ordering::SeqCst),Arc::strong_count(&source));
    let memo_phase_start = events.lock().unwrap().len();
    drop(state);
    let memo_phase_end = events.lock().unwrap().len();
    assert_eq!(Arc::strong_count(&source), 1);
    drop(term);
    drop(prefix);
    drop(postfix);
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
fn unary_operators_preserve_reverse_prefix_order_postfix_order_and_capture_lifetimes() {
    let inputs = [
        "", "1", "+1", "~1", "+~1", "~+1", "1!", "1#", "1!#", "1#!", "+~1!#", "+", "+~", "β",
        "+1!tail", "1!!",
    ];
    let mut cases = 0;
    for text in inputs {
        for mask in 0..4 {
            for mode in 0..4 {
                for panic_at in [0, 1, 2, 3, 6, 12, 20] {
                    for packrat in [false, true] {
                        for cst in [false, true] {
                            for strategy in
                                [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto]
                            {
                                let case = (mask, mode, panic_at, packrat, cst, strategy);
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
    }
    assert_eq!(cases, 14336);
    // Independent numeric expectations verify operator order: prefix ~ then +, and postfix ! then #.
    let events: Events = Arc::new(Mutex::new(Vec::new()));
    let (term, prefix, postfix, _) = fixture(3, 0, 0, &events);
    let parser = apply_prefix_postfix(term, prefix, postfix);
    let mut state = ParseState::new(
        "+~1!#",
        RunConfig {
            packrat: false,
            left_recursion: LeftRecursionStrategy::Auto,
            ..RunConfig::default()
        },
    );
    match parser.parse(&mut state) {
        Reply::Ok { value, rest, .. } => {
            assert_eq!(value.number, 239);
            assert_eq!(rest.byte_offset(), 5);
        }
        _ => panic!("expected unary success"),
    }
}

fn observe_choice(len: usize, before: bool) -> (String, Vec<String>) {
    let events: Events = Arc::new(Mutex::new(Vec::new()));
    let parsers: Vec<_> = (0..len)
        .map(|index| {
            let name = ["choice0", "choice1", "choice2"][index];
            let probe = Probe {
                name,
                events: Arc::clone(&events),
            };
            Parser::with_id(
                ParserId::from_raw(0x4000_0100 + index as u32),
                move |state| {
                    probe.record(format!("parse:{}", probe.name));
                    if index < 2 {
                        Reply::Err {
                            error: ParseError::new(name, state.input().position()),
                            consumed: false,
                            committed: false,
                        }
                    } else {
                        Reply::Ok {
                            value: index as i32,
                            span: empty_span(state.input()),
                            consumed: false,
                            committed: false,
                            rest: state.input().clone(),
                        }
                    }
                },
            )
        })
        .collect();
    let base = ParserId::fresh().as_u32();
    let selected = if before {
        before_choice(&parsers)
    } else {
        choice_ops(&parsers)
    };
    let after = ParserId::fresh().as_u32();
    let mut state = ParseState::new(
        "x",
        RunConfig {
            packrat: false,
            left_recursion: LeftRecursionStrategy::Auto,
            ..RunConfig::default()
        },
    );
    let result = selected
        .as_ref()
        .map(|p| format!("{:?}", p.parse(&mut state)));
    let ids = selected.as_ref().map(|p| {
        if p.id().as_u32() >= 0x4000_0000 {
            (true, p.id().as_u32())
        } else {
            (false, p.id().as_u32().wrapping_sub(base))
        }
    });
    let refs: Vec<_> = parsers.iter().map(|p| Arc::strong_count(&p.f)).collect();
    let projection = format!(
        "{result:?}:{ids:?}:{refs:?}:fresh={}:{:?}:{:?}",
        after.wrapping_sub(base) - 1,
        state.input(),
        state.diagnostics
    );
    drop(state);
    drop(parsers);
    drop(selected);
    let log = events.lock().unwrap().clone();
    (projection, log)
}
#[test]
fn operator_choice_preserves_empty_single_and_multiple_parser_contracts() {
    for len in 0..=3 {
        assert_eq!(observe_choice(len, true), observe_choice(len, false));
    }
}
