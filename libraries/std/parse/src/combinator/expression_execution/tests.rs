//! Compares runtime options, captured fields, and ownership with the original implementation.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

fn before_expr<T: Clone + Send + Sync + 'static>(
    atom: Parser<T>,
    levels: Vec<ExprOpLevel<T>>,
    config: ExprBuilderConfig,
) -> Parser<T> {
    Parser::new(move |state| {
        let override_table = decode_operator_table_override(&state.run_config);
        let commit_style = match override_table.as_ref().and_then(|cfg| cfg.commit_operators) {
            Some(true) => ExprCommit::CommitOperators,
            Some(false) => ExprCommit::Preserve,
            None => config.commit_style,
        };

        let space = config.space.clone().or_else(|| state.space());
        let base_atom = match &space {
            Some(sp) => atom.clone().with_space(sp.clone()),
            None => atom.clone(),
        };

        let reordered = if let Some(cfg) = override_table {
            reorder_levels(&levels, &cfg.fixities)
        } else {
            levels.clone()
        };

        let spaced_levels: Vec<ExprOpLevel<T>> =
            reordered.iter().map(|lvl| lvl.with_space(&space)).collect();

        let mut parser = base_atom;
        for level in spaced_levels.iter() {
            parser = build_level(parser, level, commit_style);
        }
        parser.parse(state)
    })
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

fn override_json(variant: usize) -> Option<serde_json::Value> {
    let complete: Vec<_> = ["prefix", "postfix", "infixl", "infixr", "infixn", "ternary"]
        .into_iter()
        .cycle()
        .take(12)
        .map(|fixity| json!({"fixity":fixity}))
        .collect();
    match variant {
        0 => None,
        1 => Some(json!({"operator_table":[],"commit_operators":true})),
        2 => Some(json!({"operator_table":[],"commit_operators":false})),
        3 => Some(json!({"operator_table":{},"commit_operators":true})),
        4 => Some(json!({"operator_table":complete})),
        5 => Some(json!({"operator_table":complete,"commitOperators":true})),
        6 => Some(
            json!({"operator_table":complete,"commit_operators":"invalid","commitOperators":true}),
        ),
        7 => {
            Some(json!({"operator_table":complete,"commit_operators":false,"commitOperators":true}))
        }
        8 => Some(json!({"operator_table":[null,{"fixity":42},{"fixity":"unknown"}]})),
        9 => Some(json!({"operator_table":[],"commit_operators":"invalid"})),
        10 => Some(json!({"operator_table":complete,"commit_operators":false})),
        _ => Some(
            json!({"operator_table":[{"fixity":":prefix"},{"fixity":":postfix"},{"fixity":":infix_left"},{"fixity":":infix_right"},{"fixity":":infix_nonassoc"},{"fixity":":ternary"},{"fixity":":prefix"},{"fixity":":postfix"},{"fixity":":infix_left"},{"fixity":":infix_right"},{"fixity":":infix_nonassoc"},{"fixity":":ternary"}]}),
        ),
    }
}
fn observe(
    (mask, variant, mode, spaces): (usize, usize, usize, usize),
    commit: ExprCommit,
    packrat: bool,
    cst: bool,
    strategy: LeftRecursionStrategy,
    before: bool,
) -> (String, Vec<String>) {
    let events: Events = Arc::new(Mutex::new(Vec::new()));
    let atom = value_parser(0x2000_0000, "atom", &events, 3_i32, mode);
    let levels = vec![level(mask, 2, mode, &events), level(mask, 1, mode, &events)];
    let configured = (spaces & 1 != 0).then(|| unit_parser(9000, "configured-space", &events));
    let fallback = (spaces & 2 != 0).then(|| unit_parser(8000, "state-space", &events));
    let config = ExprBuilderConfig {
        space: configured.clone(),
        operand_label: (variant % 2 == 1).then(|| "未使用label".into()),
        commit_style: commit,
    };
    let base = ParserId::fresh().as_u32();
    let parser = if before {
        before_expr(atom.clone(), levels.clone(), config)
    } else {
        expr_builder(atom.clone(), levels.clone(), config)
    };
    let after = ParserId::fresh().as_u32();
    let source: Arc<str> = Arc::from(" βx");
    let mut cfg = RunConfig {
        packrat,
        profile: true,
        left_recursion: strategy,
        ..RunConfig::default()
    };
    let mut parse = override_json(variant)
        .unwrap_or_else(|| json!({}))
        .as_object()
        .unwrap()
        .clone();
    parse.insert("cst".into(), json!(cst));
    cfg.extensions.insert("parse".into(), parse);
    let mut state = ParseState::new_shared(Arc::clone(&source), cfg);
    state.set_space(fallback.clone());
    let mut replies = Vec::new();
    for round in 0..2 {
        let out = catch_unwind(AssertUnwindSafe(|| parser.parse(&mut state)));
        let shown = match out {
            Ok(Reply::Ok {
                value,
                span,
                consumed,
                committed,
                rest,
            }) => format!(
                "ok:{value}:{span:?}:{consumed}:{committed}:{rest:?}:refs={}",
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
        if round == 0 {
            let mut parse = override_json((variant + 1) % 12)
                .unwrap_or_else(|| json!({}))
                .as_object()
                .unwrap()
                .clone();
            parse.insert("cst".into(), json!(cst));
            state.run_config.extensions.insert("parse".into(), parse);
        }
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
    let projection=format!("{replies:?}:fresh={}:root={}:atomrefs={}:cfgrefs={:?}:fallbackrefs={:?}:{:?}:{:?}:{:?}:{:?}:{keys:?}:{tree:?}:{}:{}:source_refs={}",after.wrapping_sub(base)-1,parser.id().as_u32().wrapping_sub(base),Arc::strong_count(&atom.f),configured.as_ref().map(|p|Arc::strong_count(&p.f)),fallback.as_ref().map(|p|Arc::strong_count(&p.f)),state.input(),state.space().map(|p|p.id().as_u32()),state.observer,state.diagnostics,state.parser_invocations,state.backtrack_count,Arc::strong_count(&source));
    drop(state);
    assert_eq!(Arc::strong_count(&source), 1);
    drop(atom);
    drop(levels);
    drop(configured);
    drop(fallback);
    drop(parser);
    let owners = Arc::strong_count(&events);
    let log = events.lock().unwrap().clone();
    (format!("{projection}:owners={owners}"), log)
}
#[test]
fn expression_execution_preserves_runtime_overrides_space_capture_clones_and_ids() {
    for mask in [0, 1, 16, 32] {
        for variant in 0..12 {
            for mode in 0..3 {
                for spaces in 0..4 {
                    for commit in [ExprCommit::Preserve, ExprCommit::CommitOperators] {
                        for packrat in [false, true] {
                            for cst in [false, true] {
                                for strategy in
                                    [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto]
                                {
                                    assert_eq!(observe((mask, variant, mode, spaces),commit,packrat,cst,strategy,true),observe((mask, variant, mode, spaces),commit,packrat,cst,strategy,false),"mask={mask}/variant={variant}/mode={mode}/spaces={spaces}/commit={commit:?}/packrat={packrat}/cst={cst}/strategy={strategy:?}");
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
