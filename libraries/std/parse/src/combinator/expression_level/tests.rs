//! Compares construction, callbacks, and ownership with the original build_level implementation.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

fn before_build<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    level: &ExprOpLevel<T>,
    commit: ExprCommit,
) -> Parser<T> {
    let mut prefix = level.prefix.clone();
    let mut postfix = level.postfix.clone();
    let mut infixl = level.infixl.clone();
    let mut infixr = level.infixr.clone();
    let mut infixn = level.infixn.clone();
    if commit == ExprCommit::CommitOperators {
        prefix = prefix
            .into_iter()
            .map(|p| p.then(cut_here()).map(|(f, _)| f))
            .collect();
        postfix = postfix
            .into_iter()
            .map(|p| p.then(cut_here()).map(|(f, _)| f))
            .collect();
        infixl = infixl
            .into_iter()
            .map(|p| p.then(cut_here()).map(|(f, _)| f))
            .collect();
        infixr = infixr
            .into_iter()
            .map(|p| p.then(cut_here()).map(|(f, _)| f))
            .collect();
        infixn = infixn
            .into_iter()
            .map(|p| p.then(cut_here()).map(|(f, _)| f))
            .collect();
    }

    let prefix_choice = choice_ops(&prefix);
    let postfix_choice = choice_ops(&postfix);
    let infixl_choice = choice_ops(&infixl);
    let infixr_choice = choice_ops(&infixr);
    let infixn_choice = choice_ops(&infixn);
    let ternary_choice = if level.ternary.is_empty() {
        None
    } else {
        // Ternary operators at the same level have equal precedence. Use the first that matches.
        let ops = level.ternary.clone();
        let parser = Parser::new(move |state| {
            for op in ops.iter() {
                let op_parser = Parser::new({
                    let op = op.clone();
                    move |state| Reply::Ok {
                        value: op.clone(),
                        span: empty_span(state.input()),
                        consumed: false,
                        committed: false,
                        rest: state.input().clone(),
                    }
                });
                match op_parser.parse(state) {
                    ok @ Reply::Ok { .. } => return ok,
                    Reply::Err { .. } => continue,
                }
            }
            Reply::Err {
                error: ParseError::new("ternary operator not matched", state.input().position()),
                consumed: false,
                committed: false,
            }
        });
        Some(parser)
    };

    let term = apply_prefix_postfix(term, prefix_choice, postfix_choice);

    let term = if let Some(ternary) = ternary_choice {
        apply_ternary(term, ternary)
    } else {
        term
    };

    if let Some(op) = infixl_choice {
        chainl1(term, op)
    } else if let Some(op) = infixr_choice {
        chainr1(term, op)
    } else if let Some(op) = infixn_choice {
        infix_nonassoc(term, op)
    } else {
        term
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
    Parser::with_id(ParserId::from_raw(id | 0x4000_0000), move |state| {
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
    Parser::with_id(ParserId::from_raw(id | 0x4000_0000), move |state| {
        probe.record(format!(
            "parse:{}:space={:?}",
            probe.label,
            state.space().map(|p| p.id().as_u32())
        ));
        let start = state.input().clone();
        if start.remaining().is_empty() {
            return Reply::Err {
                error: ParseError::new("fixture eof", start.position()),
                consumed: false,
                committed: false,
            };
        }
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

fn execute<V: Clone + Send + Sync + 'static>(
    parser: &Parser<V>,
    previous: &Parser<()>,
    packrat: bool,
    cst: bool,
    eval: impl Fn(&V) -> i32,
    fresh_base: u32,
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
        .map(|key| {
            let id = key.0.as_u32();
            (
                if id >= 0x4000_0000 {
                    (true, id)
                } else {
                    (false, id.wrapping_sub(fresh_base))
                },
                key.1,
            )
        })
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
    commit: ExprCommit,
    packrat: bool,
    cst: bool,
    before: bool,
) -> (Vec<String>, Vec<String>) {
    let events: Events = Arc::new(Mutex::new(Vec::new()));
    let raw = level(mask, len, mode, &events);
    let previous = unit_parser(8000, "previous", &events);
    let term = value_parser(0x2000_0000, "term", &events, 3_i32, mode);
    let base = ParserId::fresh().as_u32();
    let parser = if before {
        before_build(term.clone(), &raw, commit)
    } else {
        build_level(term.clone(), &raw, commit)
    };
    let after = ParserId::fresh().as_u32();
    let actual_id = parser.id().as_u32();
    let mut shown = vec![format!(
        "fresh_count={}:parser_id={:?}:term_refs={}",
        after.wrapping_sub(base) - 1,
        if actual_id >= 0x4000_0000 {
            (true, actual_id)
        } else {
            (false, actual_id.wrapping_sub(base))
        },
        Arc::strong_count(&term.f)
    )];
    shown.push(execute(&parser, &previous, packrat, cst, |v| *v, base));
    drop(raw);
    drop(term);
    drop(previous);
    drop(parser);
    let owners = Arc::strong_count(&events);
    shown.push(format!("remaining_event_owners={owners}"));
    let log = events.lock().unwrap().clone();
    (shown, log)
}
#[test]
fn expression_level_build_preserves_ids_ownership_and_callbacks_across_six_stages() {
    for mask in 0..64 {
        for len in [1, 2] {
            for mode in 0..3 {
                for commit in [ExprCommit::Preserve, ExprCommit::CommitOperators] {
                    for packrat in [false, true] {
                        for cst in [false, true] {
                            assert_eq!(observe(mask,len,mode,commit,packrat,cst,true),observe(mask,len,mode,commit,packrat,cst,false),"mask={mask}/len={len}/mode={mode}/commit={commit:?}/packrat={packrat}/cst={cst}");
                        }
                    }
                }
            }
        }
    }
}
