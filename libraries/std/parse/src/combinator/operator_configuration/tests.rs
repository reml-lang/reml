//! Keeps independent copies of the original decoder and queue code. Shares the RandomState seed only when comparing queues.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

fn before_decode(run_config: &RunConfig) -> Option<OperatorTableOverride> {
    let parse = run_config.extensions.get("parse")?;
    let levels = parse.get("operator_table")?.as_array()?;
    let mut fixities = Vec::new();
    for level in levels {
        if let Some(label) = level.get("fixity").and_then(Value::as_str) {
            let symbol = match label {
                ":prefix" | "prefix" => FixitySymbol::Prefix,
                ":postfix" | "postfix" => FixitySymbol::Postfix,
                ":infix_left" | "infixl" | "infix_left" => FixitySymbol::InfixLeft,
                ":infix_right" | "infixr" | "infix_right" => FixitySymbol::InfixRight,
                ":infix_nonassoc" | "infixn" | "infix_nonassoc" => FixitySymbol::InfixNonassoc,
                ":ternary" | "ternary" => FixitySymbol::Ternary,
                _ => continue,
            };
            fixities.push(symbol);
        }
    }
    let commit_operators = parse
        .get("commit_operators")
        .and_then(Value::as_bool)
        .or_else(|| parse.get("commitOperators").and_then(Value::as_bool));

    Some(OperatorTableOverride {
        fixities,
        commit_operators,
    })
}

fn before_reorder<T: Clone + Send + Sync + 'static>(
    levels: &[ExprOpLevel<T>],
    override_fixities: &[FixitySymbol],
    seed: std::collections::hash_map::RandomState,
) -> Vec<ExprOpLevel<T>> {
    let mut buckets: HashMap<FixitySymbol, VecDeque<ExprOpLevel<T>>> = HashMap::with_hasher(seed);
    for level in levels {
        for (fixity, part) in level.split_by_fixity() {
            buckets.entry(fixity).or_default().push_back(part);
        }
    }
    let mut reordered = Vec::new();
    for fixity in override_fixities {
        if let Some(queue) = buckets.get_mut(fixity) {
            if let Some(level) = queue.pop_front() {
                reordered.push(level);
            }
        }
    }
    for queue in buckets.values_mut() {
        while let Some(level) = queue.pop_front() {
            reordered.push(level);
        }
    }
    reordered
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
fn level(mask: usize, len: usize, mode: usize, cohort: usize, events: &Events) -> ExprOpLevel<i32> {
    let mut level = ExprOpLevel::default();
    for family in 0..6 {
        if mask & (1 << family) == 0 {
            continue;
        }
        for index in 0..len {
            let label = format!("{cohort}.{family}.{index}");
            let id = 100 + cohort as u32 * 100 + family as u32 * 10 + index as u32;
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

#[test]
fn decode_matches_original_shapes_aliases_and_bool_priority() {
    let labels = [
        ":prefix",
        "prefix",
        ":postfix",
        "postfix",
        ":infix_left",
        "infixl",
        "infix_left",
        ":infix_right",
        "infixr",
        "infix_right",
        ":infix_nonassoc",
        "infixn",
        "infix_nonassoc",
        ":ternary",
        "ternary",
        "unknown",
        "PREFIX",
        "",
        " prefix",
    ];
    let values = [
        Value::Null,
        json!(true),
        json!(false),
        json!(0),
        json!("true"),
        json!([]),
        json!({}),
    ];
    let mut cases = 0;
    for primary in 0..=values.len() {
        for alias in 0..=values.len() {
            for shape in 0..6 {
                let mut cfg = RunConfig::default();
                if shape != 0 {
                    let mut parse = Map::new();
                    match shape {
                        1 => {}
                        2 => {
                            parse.insert("operator_table".into(), Value::Null);
                        }
                        3 => {
                            parse.insert("operator_table".into(), json!({}));
                        }
                        4 => {
                            parse.insert("operator_table".into(), json!([]));
                        }
                        _ => {
                            let mut table: Vec<_> =
                                labels.iter().map(|label| json!({"fixity":label})).collect();
                            table.extend([
                                Value::Null,
                                json!(true),
                                json!({}),
                                json!({"fixity":null}),
                                json!({"fixity":2}),
                                json!({"fixity":"prefix"}),
                            ]);
                            parse.insert("operator_table".into(), Value::Array(table));
                        }
                    }
                    if let Some(value) = values.get(primary) {
                        parse.insert("commit_operators".into(), value.clone());
                    }
                    if let Some(value) = values.get(alias) {
                        parse.insert("commitOperators".into(), value.clone());
                    }
                    cfg.extensions.insert("parse".into(), parse);
                }
                let before = before_decode(&cfg).map(|x| (x.fixities, x.commit_operators));
                let current =
                    decode_operator_table_override(&cfg).map(|x| (x.fixities, x.commit_operators));
                assert_eq!(
                    before, current,
                    "primary={primary} alias={alias} shape={shape}"
                );
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 384);
}

fn current_seeded(
    levels: &[ExprOpLevel<i32>],
    request: &[FixitySymbol],
    seed: std::collections::hash_map::RandomState,
) -> Vec<ExprOpLevel<i32>> {
    let mut buckets = HashMap::with_hasher(seed);
    super::populate(&mut buckets, levels);
    let mut reordered = Vec::new();
    super::requested(&mut buckets, request, &mut reordered);
    super::remaining(&mut buckets, &mut reordered);
    reordered
}

fn observe(
    case: (usize, usize, usize, usize, bool, bool),
    request: &[FixitySymbol],
    seed: std::collections::hash_map::RandomState,
    before: bool,
) -> (Vec<String>, Vec<String>) {
    let (mask, len, count, mode, packrat, cst) = case;
    let events: Events = Arc::new(Mutex::new(Vec::new()));
    let raw: Vec<_> = (0..count)
        .map(|cohort| level(mask, len, mode, cohort, &events))
        .collect();
    let previous = unit_parser(8000, "previous", &events);
    let parts = if before {
        before_reorder(&raw, request, seed)
    } else {
        current_seeded(&raw, request, seed)
    };
    let mut shown = Vec::new();
    for part in &parts {
        let lengths = [
            part.prefix.len(),
            part.postfix.len(),
            part.infixl.len(),
            part.infixr.len(),
            part.infixn.len(),
            part.ternary.len(),
        ];
        assert_eq!(lengths.iter().filter(|n| **n > 0).count(), 1);
        shown.push(format!("{lengths:?}"));
        for (family, out) in [(0, &part.prefix), (1, &part.postfix)] {
            if !out.is_empty() {
                let source = raw
                    .iter()
                    .map(|r| if family == 0 { &r.prefix } else { &r.postfix })
                    .find(|r| r.first().map(|p| p.id()) == out.first().map(|p| p.id()))
                    .unwrap();
                shown.push(format!("{:?}", shape(source, out)));
                for p in out {
                    shown.push(execute(p, &previous, packrat, cst, |f| f(3)));
                }
            }
        }
        for (family, out) in [(2, &part.infixl), (3, &part.infixr), (4, &part.infixn)] {
            if !out.is_empty() {
                let source = raw
                    .iter()
                    .map(|r| match family {
                        2 => &r.infixl,
                        3 => &r.infixr,
                        _ => &r.infixn,
                    })
                    .find(|r| r.first().map(|p| p.id()) == out.first().map(|p| p.id()))
                    .unwrap();
                shown.push(format!("{:?}", shape(source, out)));
                for p in out {
                    shown.push(execute(p, &previous, packrat, cst, |f| f(3, 4)));
                }
            }
        }
        if !part.ternary.is_empty() {
            let source = raw
                .iter()
                .map(|r| &r.ternary)
                .find(|r| {
                    r.first().map(|p| p.head.id()) == part.ternary.first().map(|p| p.head.id())
                })
                .unwrap();
            for (a, b) in source.iter().zip(&part.ternary) {
                shown.push(format!(
                    "{:?}:{:?}:{}:{}:{}:{}",
                    b.head.id(),
                    b.mid.id(),
                    Arc::strong_count(&a.build),
                    Arc::ptr_eq(&a.build, &b.build),
                    Arc::ptr_eq(&a.head.f, &b.head.f),
                    Arc::ptr_eq(&a.mid.f, &b.mid.f)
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
    assert_eq!(parts.len(), mask.count_ones() as usize * count);
    drop(raw);
    drop(previous);
    drop(parts);
    let log = events.lock().unwrap().clone();
    (shown, log)
}

#[test]
fn queue_matches_original_order_sharing_callbacks_and_drop() {
    let fixes = [
        FixitySymbol::Prefix,
        FixitySymbol::Postfix,
        FixitySymbol::InfixLeft,
        FixitySymbol::InfixRight,
        FixitySymbol::InfixNonassoc,
        FixitySymbol::Ternary,
    ];
    let requests = [
        Vec::new(),
        fixes.to_vec(),
        fixes.iter().rev().copied().collect(),
        vec![FixitySymbol::Ternary; 4],
        vec![
            FixitySymbol::Prefix,
            FixitySymbol::InfixRight,
            FixitySymbol::Prefix,
            FixitySymbol::Postfix,
        ],
        fixes.repeat(4),
    ];
    let mut cases = 0;
    for mask in 0..64 {
        for len in [1, 2] {
            for count in [0, 1, 3] {
                for mode in 0..3 {
                    for packrat in [false, true] {
                        for cst in [false, true] {
                            for request in &requests {
                                let seed = std::collections::hash_map::RandomState::new();
                                let case = (mask, len, count, mode, packrat, cst);
                                assert_eq!(
                                    observe(case, request, seed.clone(), true),
                                    observe(case, request, seed, false),
                                    "case={case:?} request={request:?}"
                                );
                                cases += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(cases, 27648);
    // Also compare the public entry point with every queue supplied, which is independent of RandomState.
    for mask in 0..64 {
        let events: Events = Arc::new(Mutex::new(Vec::new()));
        let levels = vec![level(mask, 2, 0, 0, &events), level(mask, 2, 0, 1, &events)];
        let complete = fixes.repeat(2);
        let actual = reorder_levels(&levels, &complete);
        let expected = before_reorder(
            &levels,
            &complete,
            std::collections::hash_map::RandomState::new(),
        );
        let ids = |items: &[ExprOpLevel<i32>]| {
            items
                .iter()
                .flat_map(|p| {
                    p.prefix
                        .iter()
                        .map(|x| x.id())
                        .chain(p.postfix.iter().map(|x| x.id()))
                        .chain(p.infixl.iter().map(|x| x.id()))
                        .chain(p.infixr.iter().map(|x| x.id()))
                        .chain(p.infixn.iter().map(|x| x.id()))
                        .chain(p.ternary.iter().flat_map(|x| [x.head.id(), x.mid.id()]))
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&actual), ids(&expected));
    }
}
