//! Compares selection, application, restoration, panic, deregistration, and ownership with the original implementation.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Shares whitespace and layout handling with RunConfig and the lex profile.
fn before_auto<T>(parser: Parser<T>, cfg: AutoWhitespaceConfig) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    Parser::new(move |state| {
        let run_space = match cfg.strategy {
            AutoWhitespaceStrategy::ForceProfile | AutoWhitespaceStrategy::NoLexBridge => None,
            _ => decode_lex_space(&state.run_config),
        };
        let chosen_space = match cfg.strategy {
            AutoWhitespaceStrategy::PreferRunConfig => run_space.or_else(|| cfg.profile.clone()),
            AutoWhitespaceStrategy::ForceProfile => cfg.profile.clone(),
            AutoWhitespaceStrategy::NoLexBridge => None,
        };
        let prev_space = state.space();
        let applied_space = chosen_space.clone().or_else(|| prev_space.clone());
        if let Some(sp) = applied_space {
            state.set_space(Some(sp));
        } else {
            state.set_space(None);
        }

        let run_layout = match cfg.strategy {
            AutoWhitespaceStrategy::ForceProfile | AutoWhitespaceStrategy::NoLexBridge => None,
            _ => decode_layout_profile(&state.run_config),
        };
        let chosen_layout = match cfg.strategy {
            AutoWhitespaceStrategy::PreferRunConfig => {
                run_layout.clone().or_else(|| cfg.layout.clone())
            }
            AutoWhitespaceStrategy::ForceProfile => cfg.layout.clone(),
            AutoWhitespaceStrategy::NoLexBridge => None,
        };
        let prev_layout = state.layout_profile();
        let applied_layout = chosen_layout.clone().or_else(|| prev_layout.clone());
        state.set_layout_profile(applied_layout);

        let reply = parser.parse(state);
        state.set_space(prev_space);
        state.set_layout_profile(prev_layout);
        reply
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
    strategy: usize,
    run: usize,
    run_layout: usize,
    cfg_space: bool,
    prev_space: bool,
    cfg_layout: usize,
    prev_layout: usize,
    response: usize,
    packrat: bool,
    cst: bool,
}
fn layout(label: &str, mode: usize) -> Option<LayoutProfile> {
    (mode != 0).then(|| LayoutProfile {
        indent_token: format!("{label}-indent"),
        dedent_token: format!("{label}-dedent"),
        newline_token: format!("{label}-newline"),
        offside: mode == 2,
        allow_mixed_tabs: true,
    })
}
fn labelled_space(
    source: &Arc<str>,
    events: &Arc<Mutex<Vec<String>>>,
    label: &'static str,
    id: ParserId,
) -> Parser<()> {
    let probe = Probe {
        source: Arc::clone(source),
        events: Arc::clone(events),
        label,
    };
    Parser::with_id(id, move |state| {
        probe.events.lock().unwrap().push(format!(
            "space:{}:{}:{:?}:{:?}:{:?}",
            probe.label,
            Arc::strong_count(&probe.source),
            state.input(),
            state.layout_profile,
            state.layout_stack
        ));
        let start = state.input().clone();
        let step = start
            .remaining()
            .chars()
            .take_while(|c| c.is_whitespace())
            .map(char::len_utf8)
            .sum();
        let rest = start.advance(step);
        state.set_input(rest.clone());
        state.push_diagnostic(ParseError::new("空白観測", rest.position()));
        state.set_space(None);
        Reply::Ok {
            value: (),
            span: span_from_inputs(&start, &rest),
            consumed: step > 0,
            committed: false,
            rest,
        }
    })
}
fn execute(before: bool, case: Case<'_>, ids: [ParserId; 5]) -> (String, String, Vec<String>) {
    let source: Arc<str> = format!("γ\n{}", case.input).into();
    let events = Arc::new(Mutex::new(Vec::new()));
    if case.run == 2 {
        register_typed_lex_space(labelled_space(&source, &events, "run", ids[4]));
    }
    let mut config = RunConfig {
        packrat: case.packrat,
        require_eof: false,
        profile: true,
        left_recursion: LeftRecursionStrategy::Off,
        ..RunConfig::default()
    };
    if case.run != 0 {
        let mut lex = json!({"space_id":ids[4].as_u32(),"identifier_profile":"unicode"})
            .as_object()
            .unwrap()
            .clone();
        if case.run_layout == 1 {
            lex.insert("layout_profile".into(), json!("不正layout"));
        }
        if case.run_layout == 2 {
            lex.insert("layout_profile".into(),json!({"offside":true,"indent_token":"run-indent","dedent_token":"run-dedent","newline_token":"run-newline"}));
        }
        config.extensions.insert("lex".into(), lex);
    }
    config.extensions.insert(
        "parse".into(),
        json!({"cst":case.cst}).as_object().unwrap().clone(),
    );
    let mut state = ParseState::new_shared(Arc::clone(&source), config);
    state.set_input(state.input().advance("γ\n".len()));
    state.set_space(
        case.prev_space
            .then(|| labelled_space(&source, &events, "prev", ids[2])),
    );
    state.set_layout_profile(layout("prev", case.prev_layout));
    state.layout_pending.push_back("既存pending".into());
    state.layout_stack.push(31);
    let cfg = AutoWhitespaceConfig {
        profile: case
            .cfg_space
            .then(|| labelled_space(&source, &events, "cfg", ids[1])),
        layout: layout("cfg", case.cfg_layout),
        strategy: match case.strategy {
            0 => AutoWhitespaceStrategy::PreferRunConfig,
            1 => AutoWhitespaceStrategy::ForceProfile,
            _ => AutoWhitespaceStrategy::NoLexBridge,
        },
    };
    let guard = Probe {
        source: Arc::clone(&source),
        events: Arc::clone(&events),
        label: "child",
    };
    let child_source = Arc::clone(&source);
    let child_events = Arc::clone(&events);
    let response = case.response;
    let child = Parser::with_id(ids[3], move |state| {
        let _ = &guard;
        child_events.lock().unwrap().push(format!(
            "child:{}:{:?}:{:?}:{:?}:{:?}:{:?}",
            Arc::strong_count(&child_source),
            state.space.as_ref().map(Parser::id),
            state.layout_profile,
            state.layout_pending,
            state.layout_stack,
            state.input()
        ));
        let start = state.input().clone();
        if let Some(space) = state.space() {
            let reply = space.parse(state);
            child_events
                .lock()
                .unwrap()
                .push(format!("space-reply:{reply:?}"));
        }
        state.set_space(None);
        state.set_layout_profile(layout("child", 2));
        state.layout_pending.push_back("子pending".into());
        state.layout_stack.push(77);
        state.push_diagnostic(ParseError::new("子観測", state.input().position()));
        if response == 2 {
            panic!("固定子panic");
        }
        if response == 1 {
            return Reply::Err {
                error: ParseError::new("子拒否", state.input().position()),
                consumed: true,
                committed: true,
            };
        }
        Reply::Ok {
            value: ValueProbe {
                source: Arc::clone(&child_source),
                events: Arc::clone(&child_events),
            },
            span: span_from_inputs(&start, state.input()),
            consumed: true,
            committed: false,
            rest: state.input().clone(),
        }
    });
    let mut parser = if before {
        before_auto(child, cfg)
    } else {
        auto_whitespace(child, cfg)
    };
    parser.id = ids[0];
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
    // Fix key order only in the test's memo projection and teardown. Preserve the original observation order during parsing.
    let mut keys: Vec<_> = state.memo.keys().copied().collect();
    keys.sort_by_key(|k| (k.0.as_u32(), k.1));
    let memo: Vec<_> = keys
        .iter()
        .map(|k| {
            (
                k.0.as_u32(),
                k.1,
                format!("{:?}", state.memo_get::<ValueProbe>(*k)),
            )
        })
        .collect();
    let mut active: Vec<_> = state.active_parsers.iter().copied().collect();
    active.sort_by_key(|k| (k.0.as_u32(), k.1));
    let cst = state.take_cst();
    let projection = format!(
        "{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{}:{}:{:?}:{:?}:{:?}",
        state.input(),
        state.space.as_ref().map(Parser::id),
        state.layout_profile,
        state.layout_pending,
        state.layout_stack,
        state.diagnostics,
        state.observer,
        state.parser_invocations,
        state.backtrack_count,
        memo,
        active,
        cst
    );
    for key in keys {
        drop(state.memo.remove(&key));
    }
    drop(state);
    drop(parser);
    if case.run == 2 {
        drop(TYPED_LEX_SPACES.lock().unwrap().remove(&ids[4].as_u32()));
    }
    events
        .lock()
        .unwrap()
        .push(format!("end:{}", Arc::strong_count(&source)));
    let trace = events.lock().unwrap().clone();
    (format!("{replies:?}"), projection, trace)
}
#[test]
fn automatic_whitespace_preserves_selection_restoration_panic_and_owner_release() {
    let mut count = 0;
    for input in [" \tα", " \n😀"] {
        for strategy in 0..3 {
            for run in 0..3 {
                for run_layout in 0..3 {
                    if run == 0 && run_layout != 0 {
                        continue;
                    }
                    for cfg_space in [false, true] {
                        for prev_space in [false, true] {
                            for cfg_layout in 0..3 {
                                for prev_layout in 0..3 {
                                    for response in 0..3 {
                                        for packrat in [false, true] {
                                            for cst in [false, true] {
                                                let case = Case {
                                                    input,
                                                    strategy,
                                                    run,
                                                    run_layout,
                                                    cfg_space,
                                                    prev_space,
                                                    cfg_layout,
                                                    prev_layout,
                                                    response,
                                                    packrat,
                                                    cst,
                                                };
                                                let ids =
                                                    std::array::from_fn(|_| ParserId::fresh());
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
            }
        }
    }
    assert_eq!(count, 18144);
}
