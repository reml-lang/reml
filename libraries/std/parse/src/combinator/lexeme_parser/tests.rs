//! Compares input restoration, CST, whitespace callbacks and drops, and memoization with the original.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Consumes trailing whitespace.
fn before_lexeme<A, S>(space: S, parser: Parser<A>) -> Parser<A>
where
    A: Clone + Send + Sync + 'static,
    S: Into<Option<Parser<()>>>,
{
    let space = space.into();
    Parser::new(move |state| {
        let start_input = state.input().clone();
        match parser.parse(state) {
            Reply::Ok {
                value,
                span,
                consumed,
                committed,
                rest,
            } => {
                state.set_input(rest.clone());
                let mut tail_input = rest.clone();
                let mut consumed_flag = consumed;
                let mut committed_flag = committed;
                if !state.layout_active() {
                    if let Some(space_parser) = space.clone().or_else(|| state.space()) {
                        state.set_input(tail_input.clone());
                        let space_start = tail_input.clone();
                        match space_parser.parse(state) {
                            Reply::Ok {
                                rest: space_rest,
                                consumed: space_consumed,
                                committed: space_committed,
                                ..
                            } => {
                                consumed_flag = consumed_flag || space_consumed;
                                committed_flag = committed_flag || space_committed;
                                tail_input = space_rest.clone();
                                state.set_input(space_rest);
                                if space_consumed && state.cst_enabled() {
                                    if let Some(text) = slice_input_text(&space_start, &tail_input)
                                    {
                                        let span = span_from_inputs(&space_start, &tail_input);
                                        state.record_cst_trivia(
                                            TriviaKind::Whitespace,
                                            text,
                                            span,
                                            true,
                                        );
                                    }
                                }
                            }
                            Reply::Err {
                                error,
                                consumed: space_consumed,
                                committed,
                            } => {
                                if space_consumed || committed {
                                    state.set_input(start_input);
                                    return Reply::Err {
                                        error,
                                        consumed: true,
                                        committed: committed_flag || committed,
                                    };
                                } else {
                                    state.set_input(tail_input.clone());
                                }
                            }
                        }
                    }
                }
                Reply::Ok {
                    value,
                    span,
                    consumed: consumed_flag,
                    committed: committed_flag,
                    rest: tail_input,
                }
            }
            Reply::Err {
                error,
                consumed,
                committed,
            } => Reply::Err {
                error,
                consumed,
                committed,
            },
        }
    })
}

struct Probe {
    source: Arc<str>,
    events: Arc<Mutex<Vec<String>>>,
    label: &'static str,
}
impl Drop for Probe {
    fn drop(&mut self) {
        self.events.lock().unwrap().push(format!(
            "drop:{}:{}",
            self.label,
            Arc::strong_count(&self.source)
        ));
    }
}
struct ValueProbe {
    source: Arc<str>,
    events: Arc<Mutex<Vec<String>>>,
}
impl std::fmt::Debug for ValueProbe {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ValueProbe")
    }
}
impl Clone for ValueProbe {
    fn clone(&self) -> Self {
        self.events
            .lock()
            .unwrap()
            .push(format!("value-clone:{}", Arc::strong_count(&self.source)));
        Self {
            source: Arc::clone(&self.source),
            events: Arc::clone(&self.events),
        }
    }
}
impl Drop for ValueProbe {
    fn drop(&mut self) {
        self.events
            .lock()
            .unwrap()
            .push(format!("value-drop:{}", Arc::strong_count(&self.source)));
    }
}

#[derive(Clone, Copy, Debug)]
struct Case<'a> {
    input: &'a str,
    child: usize,
    response: usize,
    source: usize,
    packrat: bool,
    cst: bool,
    layout: bool,
    ascii: bool,
}

fn space_parser(
    source: &Arc<str>,
    events: &Arc<Mutex<Vec<String>>>,
    label: &'static str,
    response: usize,
    id: ParserId,
) -> Parser<()> {
    let probe = Probe {
        source: Arc::clone(source),
        events: Arc::clone(events),
        label,
    };
    Parser::with_id(id, move |state| {
        probe.events.lock().unwrap().push(format!(
            "callback:{}:{}:{:?}:{:?}:{:?}",
            probe.label,
            Arc::strong_count(&probe.source),
            state.input().position(),
            state.observed_tokens,
            state.cst_builder
        ));
        // Include the case where the local selected parser holds the last owner of the fallback closure.
        state.set_space(None);
        state.push_diagnostic(ParseError::new("空白観測", state.input().position()));
        if response == 7 {
            panic!("固定空白panic");
        }
        let start = state.input().clone();
        let step = start
            .remaining()
            .chars()
            .take_while(|ch| ch.is_whitespace())
            .map(char::len_utf8)
            .sum();
        let rest = start.advance(step);
        state.set_input(rest.clone());
        if (2..=5).contains(&response) || response == 8 {
            if response == 8 {
                state.cst_builder = None;
            }
            Reply::Err {
                error: ParseError::new("固定空白拒否", rest.position())
                    .with_expected_tokens(["空白"]),
                consumed: response == 3 || response == 5,
                committed: response == 4 || response == 5,
            }
        } else {
            Reply::Ok {
                value: (),
                span: span_from_inputs(&start, &rest),
                consumed: response != 0,
                committed: response == 6,
                rest,
            }
        }
    })
}

fn execute(
    before: bool,
    case: Case<'_>,
    ids: (ParserId, ParserId, ParserId, ParserId),
) -> (String, String, Vec<String>) {
    let source: Arc<str> = format!("γ\n{}", case.input).into();
    let events = Arc::new(Mutex::new(Vec::new()));
    let mut config = RunConfig {
        packrat: case.packrat,
        require_eof: false,
        profile: true,
        left_recursion: LeftRecursionStrategy::Off,
        ..RunConfig::default()
    };
    config.extensions.insert("lex".into(),json!({"identifier_profile":if case.ascii {"ascii-compat"}else{"unicode"},"layout_profile":{"offside":case.layout}}).as_object().unwrap().clone());
    config.extensions.insert(
        "parse".into(),
        json!({"cst":case.cst}).as_object().unwrap().clone(),
    );
    let mut state = ParseState::new_shared(Arc::clone(&source), config);
    if let Some(space) = state.space.as_mut() {
        space.id = ids.2;
    }
    state.set_input(state.input().advance("γ\n".len()));
    let explicit = if case.source == 1 || case.source == 3 {
        Some(space_parser(
            &source,
            &events,
            "explicit",
            case.response,
            ids.1,
        ))
    } else {
        None
    };
    if case.source == 2 || case.source == 3 {
        state.set_space(Some(space_parser(
            &source,
            &events,
            "fallback",
            case.response,
            ids.2,
        )));
    }
    let child_source = Arc::clone(&source);
    let child_events = Arc::clone(&events);
    let guard = Probe {
        source: Arc::clone(&source),
        events: Arc::clone(&events),
        label: "child-closure",
    };
    let child = Parser::with_id(ids.3, move |state| {
        let _ = &guard;
        child_events.lock().unwrap().push(format!(
            "child:{}:{}:{:?}",
            case.child,
            Arc::strong_count(&child_source),
            state.input()
        ));
        state.push_diagnostic(ParseError::new("子観測", state.input().position()));
        if case.child == 5 {
            panic!("固定子panic");
        }
        let start = state.input().clone();
        let step = start
            .remaining()
            .chars()
            .next()
            .map(char::len_utf8)
            .unwrap_or(0);
        let rest = start.advance(step);
        // Compare the legacy case where a failing child advances the input, with no unconditional reset by the wrapper.
        state.set_input(rest.clone());
        if case.child == 3 || case.child == 4 {
            return Reply::Err {
                error: ParseError::new("固定子拒否", rest.position()),
                consumed: case.child == 4,
                committed: case.child == 4,
            };
        }
        Reply::Ok {
            value: ValueProbe {
                source: Arc::clone(&child_source),
                events: Arc::clone(&child_events),
            },
            span: span_from_inputs(&start, &rest),
            consumed: case.child != 0,
            committed: case.child == 2,
            rest,
        }
    });
    let mut parser = if before {
        before_lexeme(explicit, child)
    } else {
        lexeme(explicit, child)
    };
    // Compare memoization with the same root ID and project out fresh metadata IDs captured by the constructor.
    parser.id = ids.0;
    let mut replies = Vec::new();
    for _ in 0..2 {
        let reply = catch_unwind(AssertUnwindSafe(|| parser.parse(&mut state)));
        replies.push(match &reply {
            Ok(r) => format!("{r:?}"),
            Err(_) => "panic".into(),
        });
        drop(reply);
        if replies.last().unwrap() == "panic" {
            break;
        }
        state.set_input(Input::from_arc_str(Arc::clone(&source)).advance("γ\n".len()));
    }
    let metas: Vec<_> = state
        .meta_registry
        .values()
        .map(|m| {
            format!(
                "{:?}:{}:{:?}:{:?}:{}",
                m.kind,
                m.name,
                m.doc,
                m.token_kind,
                m.children.len()
            )
        })
        .collect();
    // Use a fixed order for the test's memo projection and HashMap teardown.
    // Compare parse-time clone, drop, and callback events in their original order.
    let mut memo_keys: Vec<_> = state.memo.keys().copied().collect();
    memo_keys.sort_by_key(|key| (key.0.as_u32(), key.1));
    let memo: Vec<_> = memo_keys
        .iter()
        .map(|key| {
            (
                key.0.as_u32(),
                key.1,
                format!("{:?}", state.memo_get::<ValueProbe>(*key)),
            )
        })
        .collect();
    let cst = state.take_cst();
    let mut active: Vec<_> = state.active_parsers.iter().copied().collect();
    active.sort_by_key(|k| (k.0.as_u32(), k.1));
    let projection = format!(
        "{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{}:{}:{:?}:{:?}:{:?}:{:?}",
        state.input(),
        state.observer,
        state.diagnostics,
        state.observed_tokens,
        cst,
        metas,
        memo,
        state.parser_invocations,
        state.backtrack_count,
        state.layout_pending,
        state.layout_stack,
        active,
        state.budget_error
    );
    for key in memo_keys {
        drop(state.memo.remove(&key));
    }
    drop(state);
    drop(parser);
    events
        .lock()
        .unwrap()
        .push(format!("end:{}", Arc::strong_count(&source)));
    let recorded = events.lock().unwrap().clone();
    (format!("{replies:?}"), projection, recorded)
}

#[test]
fn lexeme_preserves_child_failure_value_clone_release_and_whitespace_restoration() {
    let mut count = 0;
    for input in ["", "α \nβ", "x!", "😀\t!", "z\u{00a0}!", "!tail"] {
        for child in 0..6 {
            for response in 0..9 {
                for source in 0..4 {
                    for packrat in [false, true] {
                        for cst in [false, true] {
                            for layout in [false, true] {
                                for ascii in [false, true] {
                                    let case = Case {
                                        input,
                                        child,
                                        response,
                                        source,
                                        packrat,
                                        cst,
                                        layout,
                                        ascii,
                                    };
                                    let ids = (
                                        ParserId::fresh(),
                                        ParserId::fresh(),
                                        ParserId::fresh(),
                                        ParserId::fresh(),
                                    );
                                    assert_eq!(
                                        execute(false, case, ids),
                                        execute(true, case, ids),
                                        "{case:?}"
                                    );
                                    count += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(count, 20736);
}
