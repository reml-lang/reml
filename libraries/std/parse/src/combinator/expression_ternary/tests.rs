//! Compares recursion, captures, clones, and drops with the original implementation.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::AtomicUsize;

fn before_ternary<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    op: Parser<TernaryOp<T>>,
) -> Parser<T> {
    let parser_cell: Arc<OnceLock<Parser<T>>> = Arc::new(OnceLock::new());
    let parser = Parser::new({
        let parser_cell = Arc::clone(&parser_cell);
        let term = term.clone();
        let op = op.clone();
        move |state| {
            let branch_parser = parser_cell
                .get()
                .expect("ternary parser not initialized")
                .clone();
            term.clone()
                .and_then({
                    let op = op.clone();
                    let term_for_then = term.clone();
                    let branch_parser = branch_parser.clone();
                    move |cond| {
                        let cond_for_ok = cond.clone();
                        let cond_shared = Arc::new(cond.clone());
                        let op_parser = op.clone();
                        let branch_for_op = branch_parser.clone();
                        let term_for_then = term_for_then.clone();
                        op_parser
                            .and_then(move |op| {
                                let t_branch = term_for_then.clone();
                                let f_branch = branch_for_op.clone();
                                op.head
                                    .clone()
                                    .then(t_branch)
                                    .then(op.mid.clone())
                                    .then(f_branch)
                                    .map({
                                        let cond_shared = cond_shared.clone();
                                        let build = op.build.clone();
                                        move |((((), t_val), ()), f_val)| {
                                            (*build)((*cond_shared).clone(), t_val, f_val)
                                        }
                                    })
                            })
                            .or(ok(cond_for_ok))
                    }
                })
                .parse(state)
        }
    });
    let _ = parser_cell.set(parser.clone());
    parser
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
fn token(name: &'static str, id: u32, want: char, mode: usize, events: &Events) -> Parser<()> {
    let probe = Probe {
        name,
        events: Arc::clone(events),
    };
    Parser::with_id(ParserId::from_raw(id), move |state| {
        probe.record(format!(
            "parse:{}:{}",
            probe.name,
            state.input().byte_offset()
        ));
        let start = state.input().clone();
        if start.remaining().starts_with(want) && mode != 1 {
            let rest = start.advance(want.len_utf8());
            state.set_input(rest.clone());
            Reply::Ok {
                value: (),
                span: start.span_to(&rest),
                consumed: true,
                committed: false,
                rest,
            }
        } else {
            Reply::Err {
                error: ParseError::new(name, start.position()),
                consumed: false,
                committed: mode == 1,
            }
        }
    })
}
fn fixture(
    mode: usize,
    panic_at: usize,
    events: &Events,
) -> (Parser<Value>, Parser<TernaryOp<Value>>, Arc<AtomicUsize>) {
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
    let head = token("head", 0x4000_0020, '?', mode, events);
    let mid = token("mid", 0x4000_0030, ':', 0, events);
    let result = Value {
        number: 0,
        serial: 100000,
        events: Arc::clone(events),
        clones: Arc::clone(&clones),
        panic_at,
    };
    let build_probe = Probe {
        name: "build",
        events: Arc::clone(events),
    };
    let build: TernaryBuild<Value> = Arc::new(move |c, t, f| {
        build_probe.record(format!("build:{}/{}/{}", c.number, t.number, f.number));
        let mut output = result.clone();
        output.number = c.number * 100 + t.number * 10 + f.number;
        output
    });
    let selected = TernaryOp { head, mid, build };
    let op_probe = Probe {
        name: "selector",
        events: Arc::clone(events),
    };
    let op = Parser::with_id(ParserId::from_raw(0x4000_0040), move |state| {
        op_probe.record(format!("parse:selector:{}", state.input().byte_offset()));
        let start = state.input().clone();
        if mode == 3 {
            let rest = start.advance(
                start
                    .remaining()
                    .chars()
                    .next()
                    .map(char::len_utf8)
                    .unwrap_or(0),
            );
            state.set_input(rest);
            panic!("fixture selector panic");
        }
        if mode == 2 {
            return Reply::Err {
                error: ParseError::new("selector", start.position()),
                consumed: false,
                committed: false,
            };
        }
        Reply::Ok {
            value: selected.clone(),
            span: empty_span(&start),
            consumed: false,
            committed: false,
            rest: start,
        }
    });
    (term, op, clones)
}
fn observe(
    text: &str,
    mode: usize,
    panic_at: usize,
    packrat: bool,
    cst: bool,
    strategy: LeftRecursionStrategy,
    before: bool,
) -> (String, Vec<String>) {
    let events: Events = Arc::new(Mutex::new(Vec::new()));
    let (term, op, clones) = fixture(mode, panic_at, &events);
    let base = ParserId::fresh().as_u32();
    let parser = if before {
        before_ternary(term.clone(), op.clone())
    } else {
        apply_ternary(term.clone(), op.clone())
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
fn ternary_parser_preserves_recursion_captures_clones_drops_and_ids() {
    let inputs = [
        "",
        "1",
        "1?2:3",
        "1?2:3?4:5",
        "1?2:3?4:5?6:7",
        "?",
        "1?",
        "1?2",
        "1?2:",
        "1?2:!",
        "x",
        "12",
        "1?2?3:4:5",
        "1:2",
        "1??2:3",
        "1?2:3tail",
    ];
    for text in inputs {
        for mode in 0..4 {
            for panic_at in [0, 1, 2, 3, 6, 12, 20] {
                for packrat in [false, true] {
                    for cst in [false, true] {
                        for strategy in [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto] {
                            assert_eq!(observe(text,mode,panic_at,packrat,cst,strategy,true),observe(text,mode,panic_at,packrat,cst,strategy,false),"text={text:?}/mode={mode}/panic_at={panic_at}/packrat={packrat}/cst={cst}/strategy={strategy:?}");
                        }
                    }
                }
            }
        }
    }
}
