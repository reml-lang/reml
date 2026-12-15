//! Compares cloning, ownership, the six operator fields, ordering, and callback failures with the original.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

fn before_split<T: Clone + Send + Sync + 'static>(
    level: &ExprOpLevel<T>,
) -> Vec<(FixitySymbol, ExprOpLevel<T>)> {
    let mut parts = Vec::new();
    if !level.prefix.is_empty() {
        parts.push((
            FixitySymbol::Prefix,
            ExprOpLevel {
                prefix: level.prefix.clone(),
                postfix: Vec::new(),
                infixl: Vec::new(),
                infixr: Vec::new(),
                infixn: Vec::new(),
                ternary: Vec::new(),
            },
        ));
    }
    if !level.postfix.is_empty() {
        parts.push((
            FixitySymbol::Postfix,
            ExprOpLevel {
                prefix: Vec::new(),
                postfix: level.postfix.clone(),
                infixl: Vec::new(),
                infixr: Vec::new(),
                infixn: Vec::new(),
                ternary: Vec::new(),
            },
        ));
    }
    if !level.infixl.is_empty() {
        parts.push((
            FixitySymbol::InfixLeft,
            ExprOpLevel {
                prefix: Vec::new(),
                postfix: Vec::new(),
                infixl: level.infixl.clone(),
                infixr: Vec::new(),
                infixn: Vec::new(),
                ternary: Vec::new(),
            },
        ));
    }
    if !level.infixr.is_empty() {
        parts.push((
            FixitySymbol::InfixRight,
            ExprOpLevel {
                prefix: Vec::new(),
                postfix: Vec::new(),
                infixl: Vec::new(),
                infixr: level.infixr.clone(),
                infixn: Vec::new(),
                ternary: Vec::new(),
            },
        ));
    }
    if !level.infixn.is_empty() {
        parts.push((
            FixitySymbol::InfixNonassoc,
            ExprOpLevel {
                prefix: Vec::new(),
                postfix: Vec::new(),
                infixl: Vec::new(),
                infixr: Vec::new(),
                infixn: level.infixn.clone(),
                ternary: Vec::new(),
            },
        ));
    }
    if !level.ternary.is_empty() {
        parts.push((
            FixitySymbol::Ternary,
            ExprOpLevel {
                prefix: Vec::new(),
                postfix: Vec::new(),
                infixl: Vec::new(),
                infixr: Vec::new(),
                infixn: Vec::new(),
                ternary: level.ternary.clone(),
            },
        ));
    }
    parts
}

type Events = Arc<Mutex<Vec<String>>>;
struct Probe {
    label: String,
    events: Events,
}
impl Probe {
    fn record(&self, message: impl Into<String>) {
        self.events.lock().unwrap().push(message.into());
    }
}
impl Drop for Probe {
    fn drop(&mut self) {
        self.record(format!("drop:{}", self.label));
    }
}
fn probe(label: &str, events: &Events) -> Probe {
    Probe {
        label: label.into(),
        events: Arc::clone(events),
    }
}
fn unit_parser(id: u32, label: &str, events: &Events) -> Parser<()> {
    let probe = probe(label, events);
    Parser::with_id(ParserId::from_raw(id), move |state| {
        probe.record(format!("parse:{}", probe.label));
        let start = state.input().clone();
        let bytes = if start.remaining().starts_with(' ') {
            1
        } else {
            0
        };
        let rest = start.advance(bytes);
        state.set_input(rest.clone());
        Reply::Ok {
            value: (),
            span: start.span_to(&rest),
            consumed: bytes > 0,
            committed: false,
            rest,
        }
    })
}
fn value_parser<V: Clone + Send + Sync + 'static>(
    id: u32,
    label: &str,
    events: &Events,
    value: V,
    mode: usize,
) -> Parser<V> {
    let probe = probe(label, events);
    Parser::with_id(ParserId::from_raw(id), move |state| {
        probe.record(format!(
            "parse:{}:space={:?}",
            probe.label,
            state.space().map(|p| p.id().as_u32())
        ));
        let start = state.input().clone();
        if let Some(space) = state.space() {
            let _ = space.parse(state);
        }
        let bytes = state
            .input()
            .remaining()
            .chars()
            .next()
            .map(char::len_utf8)
            .unwrap_or(0);
        let rest = state.input().advance(bytes);
        state.set_input(rest.clone());
        if mode == 2 {
            panic!("fixture panic");
        }
        if mode == 1 {
            return Reply::Err {
                error: ParseError::new("fixture rejection", start.position()),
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
    })
}
fn level(mask: usize, len: usize, mode: usize, events: &Events) -> ExprOpLevel<i32> {
    let mut level = ExprOpLevel::default();
    for family in 0..6 {
        if mask & (1 << family) == 0 {
            continue;
        }
        for index in 0..len {
            let label = format!("{family}.{index}");
            let id = 100 + family as u32 * 10 + index as u32;
            if family < 2 {
                let effect = probe(&format!("value:{label}"), events);
                let value: UnaryOp<i32> = Arc::new(move |x| {
                    effect.record(format!("apply:{}", effect.label));
                    x + id as i32
                });
                let parser = value_parser(id, &label, events, value, mode);
                if family == 0 {
                    level.prefix.push(parser)
                } else {
                    level.postfix.push(parser)
                }
            } else if family < 5 {
                let effect = probe(&format!("value:{label}"), events);
                let value: BinaryOp<i32> = Arc::new(move |x, y| {
                    effect.record(format!("apply:{}", effect.label));
                    x * 100 + y + id as i32
                });
                let parser = value_parser(id, &label, events, value, mode);
                match family {
                    2 => level.infixl.push(parser),
                    3 => level.infixr.push(parser),
                    _ => level.infixn.push(parser),
                }
            } else {
                let effect = probe(&format!("build:{label}"), events);
                let build: TernaryBuild<i32> = Arc::new(move |x, y, z| {
                    effect.record(format!("apply:{}", effect.label));
                    x + y * 10 + z * 100 + id as i32
                });
                level.ternary.push(TernaryOp {
                    head: value_parser(id, &format!("head:{label}"), events, (), mode),
                    mid: value_parser(id + 2, &format!("mid:{label}"), events, (), mode),
                    build,
                });
            }
        }
    }
    level
}
fn shape<V: Clone + Send + Sync + 'static>(
    raw: &[Parser<V>],
    out: &[Parser<V>],
) -> Vec<(u32, usize, bool)> {
    assert_eq!(raw.len(), out.len());
    raw.iter()
        .zip(out)
        .map(|(r, o)| {
            assert_eq!(r.id(), o.id());
            (
                o.id().as_u32(),
                Arc::strong_count(&r.f),
                Arc::ptr_eq(&r.f, &o.f),
            )
        })
        .collect()
}
fn execute<V: Clone + Send + Sync + 'static>(
    parser: &Parser<V>,
    previous: &Parser<()>,
    packrat: bool,
    cst: bool,
    eval: impl Fn(&V) -> i32,
) -> String {
    let source: Arc<str> = Arc::from(" βx");
    let mut cfg = RunConfig {
        packrat,
        profile: true,
        left_recursion: LeftRecursionStrategy::Off,
        ..RunConfig::default()
    };
    cfg.extensions.insert(
        "parse".into(),
        json!({"cst":cst}).as_object().unwrap().clone(),
    );
    let mut state = ParseState::new_shared(Arc::clone(&source), cfg);
    state.set_space(Some(previous.clone()));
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
                eval(&value),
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
        .map(|key| (key.0.as_u32(), key.1))
        .collect();
    keys.sort();
    let tree = state.take_cst();
    let projection = format!(
        "{replies:?}:{:?}:{:?}:{:?}:{:?}:{keys:?}:{tree:?}:{}:{}:{}",
        state.input(),
        state.space().map(|p| p.id().as_u32()),
        state.observer,
        state.diagnostics,
        state.parser_invocations,
        state.backtrack_count,
        Arc::strong_count(&source)
    );
    drop(state);
    assert_eq!(Arc::strong_count(&source), 1);
    projection
}

fn observe(
    mask: usize,
    len: usize,
    mode: usize,
    packrat: bool,
    cst: bool,
    before: bool,
) -> (Vec<String>, Vec<String>) {
    let events: Events = Arc::new(Mutex::new(Vec::new()));
    let raw = level(mask, len, mode, &events);
    let previous = unit_parser(8000, "previous", &events);
    let parts = if before {
        before_split(&raw)
    } else {
        raw.split_by_fixity()
    };
    let mut shown = Vec::new();
    let expected = [
        FixitySymbol::Prefix,
        FixitySymbol::Postfix,
        FixitySymbol::InfixLeft,
        FixitySymbol::InfixRight,
        FixitySymbol::InfixNonassoc,
        FixitySymbol::Ternary,
    ];
    let mut index = 0;
    for family in 0..6 {
        if mask & (1 << family) == 0 {
            continue;
        }
        let (fix, part) = &parts[index];
        assert_eq!(*fix, expected[family]);
        index += 1;
        let lengths = [
            part.prefix.len(),
            part.postfix.len(),
            part.infixl.len(),
            part.infixr.len(),
            part.infixn.len(),
            part.ternary.len(),
        ];
        assert_eq!(lengths[family], len);
        assert!(lengths
            .iter()
            .enumerate()
            .all(|(i, n)| i == family || *n == 0));
        shown.push(format!("{fix:?}:{lengths:?}"));
        for (a, b) in [(&raw.prefix, &part.prefix), (&raw.postfix, &part.postfix)] {
            if !b.is_empty() {
                shown.push(format!("{:?}", shape(a, b)));
                for p in b {
                    shown.push(execute(p, &previous, packrat, cst, |f| f(3)));
                }
            }
        }
        for (a, b) in [
            (&raw.infixl, &part.infixl),
            (&raw.infixr, &part.infixr),
            (&raw.infixn, &part.infixn),
        ] {
            if !b.is_empty() {
                shown.push(format!("{:?}", shape(a, b)));
                for p in b {
                    shown.push(execute(p, &previous, packrat, cst, |f| f(3, 4)));
                }
            }
        }
        if !part.ternary.is_empty() {
            for (a, b) in raw.ternary.iter().zip(&part.ternary) {
                shown.push(format!(
                    "{:?}:{:?}:{}:{}:{}",
                    b.head.id(),
                    b.mid.id(),
                    Arc::strong_count(&a.build),
                    Arc::ptr_eq(&a.build, &b.build),
                    Arc::ptr_eq(&a.head.f, &b.head.f)
                ));
                shown.push(execute(&b.head, &previous, packrat, cst, |_| {
                    (b.build)(3, 4, 5)
                }));
                shown.push(execute(&b.mid, &previous, packrat, cst, |_| {
                    (b.build)(3, 4, 5)
                }));
            }
        }
    }
    assert_eq!(parts.len(), index);
    drop(raw);
    drop(previous);
    drop(parts);
    let log = events.lock().unwrap().clone();
    (shown, log)
}
#[test]
fn all_six_expression_fixities_preserve_legacy_execution_ownership() {
    for mask in 0..64 {
        for len in [1, 2] {
            for mode in 0..3 {
                for packrat in [false, true] {
                    for cst in [false, true] {
                        assert_eq!(
                            observe(mask, len, mode, packrat, cst, true),
                            observe(mask, len, mode, packrat, cst, false),
                            "mask={mask}/len={len}/mode={mode}/packrat={packrat}/cst={cst}"
                        );
                    }
                }
            }
        }
    }
}
