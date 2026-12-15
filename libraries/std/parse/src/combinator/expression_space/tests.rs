//! Compares all six fields, clone and release order, and callbacks with the original constructor.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

fn before_decorate<T: Clone + Send + Sync + 'static>(
    level: &ExprOpLevel<T>,
    space: &Option<Parser<()>>,
) -> ExprOpLevel<T> {
    let apply_unary = |ops: &Vec<Parser<UnaryOp<T>>>| {
        if let Some(sp) = space.clone() {
            ops.iter()
                .cloned()
                .map(|p| p.with_space(sp.clone()))
                .collect::<Vec<_>>()
        } else {
            ops.clone()
        }
    };
    let apply_binary = |ops: &Vec<Parser<BinaryOp<T>>>| {
        if let Some(sp) = space.clone() {
            ops.iter()
                .cloned()
                .map(|p| p.with_space(sp.clone()))
                .collect::<Vec<_>>()
        } else {
            ops.clone()
        }
    };
    let apply_ternary = |ops: &Vec<TernaryOp<T>>| {
        if let Some(sp) = space.clone() {
            ops.iter()
                .map(|op| TernaryOp {
                    head: op.head.clone().with_space(sp.clone()),
                    mid: op.mid.clone().with_space(sp.clone()),
                    build: op.build.clone(),
                })
                .collect::<Vec<_>>()
        } else {
            ops.clone()
        }
    };
    ExprOpLevel {
        prefix: apply_unary(&level.prefix),
        postfix: apply_unary(&level.postfix),
        infixl: apply_binary(&level.infixl),
        infixr: apply_binary(&level.infixr),
        infixn: apply_binary(&level.infixn),
        ternary: apply_ternary(&level.ternary),
    }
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
fn case(
    before: bool,
    mask: usize,
    len: usize,
    space_enabled: bool,
    mode: usize,
    packrat: bool,
    cst: bool,
) -> (String, Vec<String>, usize) {
    let events = Arc::new(Mutex::new(Vec::new()));
    let input = level(mask, len, mode, &events);
    let previous = unit_parser(8000, "previous", &events);
    let space = space_enabled.then(|| unit_parser(9000, "selected", &events));
    let output = if before {
        before_decorate(&input, &space)
    } else {
        input.with_space(&space)
    };
    let mut projection = format!(
        "{:?}:{:?}:{:?}:{:?}:{:?}:space={:?}",
        shape(&input.prefix, &output.prefix),
        shape(&input.postfix, &output.postfix),
        shape(&input.infixl, &output.infixl),
        shape(&input.infixr, &output.infixr),
        shape(&input.infixn, &output.infixn),
        space.as_ref().map(|p| Arc::strong_count(&p.f))
    );
    for (raw, out) in input.ternary.iter().zip(&output.ternary) {
        projection += &format!(
            "ternary:{:?}:{:?}:build={}",
            shape(
                std::slice::from_ref(&raw.head),
                std::slice::from_ref(&out.head)
            ),
            shape(
                std::slice::from_ref(&raw.mid),
                std::slice::from_ref(&out.mid)
            ),
            Arc::strong_count(&raw.build)
        );
    }
    for parser in output.prefix.iter().chain(output.postfix.iter()) {
        projection += &execute(parser, &previous, packrat, cst, |f| f(3));
    }
    for parser in output
        .infixl
        .iter()
        .chain(output.infixr.iter())
        .chain(output.infixn.iter())
    {
        projection += &execute(parser, &previous, packrat, cst, |f| f(3, 4));
    }
    for op in &output.ternary {
        projection += &execute(&op.head, &previous, packrat, cst, |_| 0);
        projection += &execute(&op.mid, &previous, packrat, cst, |_| 0);
        projection += &format!("build={}", (op.build)(3, 4, 5));
    }
    drop(input);
    drop(space);
    drop(output);
    drop(previous);
    let log = events.lock().unwrap().clone();
    let owners = Arc::strong_count(&events);
    (projection, log, owners)
}
#[test]
fn expression_whitespace_preserves_ids_references_callbacks_and_clone_release_order() {
    let mut count = 0;
    for mask in 0..64 {
        for len in [1, 2] {
            for space in [false, true] {
                for mode in 0..3 {
                    for packrat in [false, true] {
                        for cst in [false, true] {
                            assert_eq!(
                                case(false, mask, len, space, mode, packrat, cst),
                                case(true, mask, len, space, mode, packrat, cst),
                                "{mask}/{len}/{space}/{mode}/{packrat}/{cst}"
                            );
                            count += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(count, 3072);
}
