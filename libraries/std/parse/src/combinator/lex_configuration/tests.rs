//! Compares configuration, selection, and registration with the original code. Compares the order of fresh IDs without requiring identical numbers.
use super::super::*;

fn before_register(parser: Parser<()>) -> ParserId {
    let id = parser.id();
    TYPED_LEX_SPACES
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(id.as_u32(), parser);
    id
}

fn before_ascii(run_config: &RunConfig) -> bool {
    run_config
        .extensions
        .get("lex")
        .and_then(|lex| lex.get("profile").or_else(|| lex.get("identifier_profile")))
        .and_then(Value::as_str)
        .map(|label| label == "ascii-compat")
        .unwrap_or(false)
}

fn before_decode(run_config: &RunConfig) -> Option<Parser<()>> {
    let lex = run_config.extensions.get("lex")?;
    let ascii_only = before_ascii(run_config);
    let parser_id = lex
        .get("space_id")
        .and_then(Value::as_u64)
        .map(|raw| ParserId::from_raw(raw as u32))
        .unwrap_or_else(ParserId::fresh);
    if let Some(parser) = TYPED_LEX_SPACES
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .get(&parser_id.as_u32())
        .cloned()
    {
        return Some(parser);
    }
    let space = Parser::with_id(parser_id, move |state| {
        let start = state.input().clone();
        let mut last = None;
        for (idx, ch) in start.remaining().char_indices() {
            let is_ws = if ascii_only {
                ch.is_ascii_whitespace()
            } else {
                ch.is_whitespace()
            };
            if is_ws {
                last = Some(idx + ch.len_utf8());
            } else {
                break;
            }
        }

        if let Some(boundary) = last {
            let rest = start.advance(boundary);
            state.set_input(rest.clone());
            Reply::Ok {
                value: (),
                span: span_from_inputs(&start, &rest),
                consumed: true,
                committed: false,
                rest,
            }
        } else {
            Reply::Ok {
                value: (),
                span: empty_span(&start),
                consumed: false,
                committed: false,
                rest: start,
            }
        }
    });
    Some(space)
}

fn config(profile: usize, raw_id: Option<Value>) -> RunConfig {
    let mut cfg = RunConfig {
        profile: true,
        left_recursion: LeftRecursionStrategy::Off,
        ..RunConfig::default()
    };
    let mut lex = [
        json!({}),
        json!({"profile":"ascii-compat","identifier_profile":"unicode"}),
        json!({"profile":"unicode","identifier_profile":"ascii-compat"}),
        json!({"identifier_profile":"ascii-compat"}),
        json!({"identifier_profile":"unicode"}),
        json!({"profile":12,"identifier_profile":"ascii-compat"}),
        json!({"profile":"unknown"}),
    ][profile]
        .as_object()
        .unwrap()
        .clone();
    if let Some(id) = raw_id {
        lex.insert("space_id".into(), id);
    }
    cfg.extensions.insert("lex".into(), lex);
    cfg
}
#[test]
fn lex_config_matches_legacy_profile_priority_types_id_narrowing_and_single_fresh_id() {
    let mut count = 0;
    for profile in 0..7 {
        for raw in [
            None,
            Some(json!(0)),
            Some(json!(u64::MAX)),
            Some(json!(4_294_967_303u64)),
            Some(json!(-1)),
            Some(json!(1.5)),
            Some(json!("3")),
            Some(Value::Null),
        ] {
            let cfg = config(profile, raw.clone());
            assert_eq!(lex_uses_ascii_compat(&cfg), before_ascii(&cfg));
            let first = ParserId::fresh().as_u32();
            let before = before_decode(&cfg).unwrap();
            let current = decode_lex_space(&cfg).unwrap();
            let after = ParserId::fresh().as_u32();
            if let Some(value) = raw.as_ref().and_then(Value::as_u64) {
                assert_eq!(before.id().as_u32(), value as u32);
                assert_eq!(current.id(), before.id());
                assert_eq!(after, first.wrapping_add(1));
            } else {
                assert_eq!(before.id().as_u32(), first.wrapping_add(1));
                assert_eq!(current.id().as_u32(), first.wrapping_add(2));
                assert_eq!(after, first.wrapping_add(3));
            }
            count += 1;
        }
    }
    assert_eq!(count, 56);
    let cfg = RunConfig::default();
    let first = ParserId::fresh().as_u32();
    assert!(before_decode(&cfg).is_none());
    assert!(decode_lex_space(&cfg).is_none());
    assert_eq!(ParserId::fresh().as_u32(), first.wrapping_add(1));
}

struct Slot(u32);
impl Drop for Slot {
    fn drop(&mut self) {
        let removed = TYPED_LEX_SPACES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.0);
        drop(removed);
    }
}
fn execute_case(
    before: bool,
    text: &str,
    profile: usize,
    registered: bool,
    cst: bool,
    packrat: bool,
    mutate: bool,
) -> (String, String, usize, usize) {
    let source: Arc<str> = format!("γ\n{text}").into();
    let id = ParserId::fresh();
    let slot = Slot(id.as_u32());
    let typed = Parser::with_id(id, |state| {
        let start = state.input().clone();
        let rest = start.advance(
            start
                .remaining()
                .chars()
                .next()
                .map(char::len_utf8)
                .unwrap_or(0),
        );
        state.set_input(rest.clone());
        Reply::Ok {
            value: (),
            span: start.span_to(&rest),
            consumed: rest.byte_offset() > start.byte_offset(),
            committed: true,
            rest,
        }
    });
    let target = if registered {
        id.as_u32()
    } else {
        id.as_u32().wrapping_add(1000000)
    };
    if registered {
        assert_eq!(
            if before {
                before_register(typed.clone())
            } else {
                register_typed_lex_space(typed.clone())
            },
            id
        );
    }
    let mut cfg = config(profile, Some(json!(target)));
    cfg.packrat = packrat;
    cfg.extensions.insert(
        "parse".into(),
        json!({"cst":cst}).as_object().unwrap().clone(),
    );
    let parser = if before {
        before_decode(&cfg)
    } else {
        decode_lex_space(&cfg)
    }
    .unwrap();
    assert_eq!(parser.id().as_u32(), target);
    assert_eq!(Arc::ptr_eq(&parser.f, &typed.f), registered);
    let mut state = ParseState::new_shared(Arc::clone(&source), cfg);
    state.set_input(state.input().advance("γ\n".len()));
    if mutate {
        let original = before_ascii(&state.run_config);
        state.run_config.extensions.get_mut("lex").unwrap().insert(
            "profile".into(),
            json!(if original { "unicode" } else { "ascii-compat" }),
        );
    }
    let initial_layout = format!(
        "{:?}:{:?}:{:?}",
        state.layout_profile, state.layout_pending, state.layout_stack
    );
    let mut replies = Vec::new();
    for _ in 0..2 {
        let reply = parser.parse(&mut state);
        replies.push(format!("{reply:?}:{}", Arc::strong_count(&source)));
        drop(reply);
        state.set_input(Input::from_arc_str(Arc::clone(&source)).advance("γ\n".len()));
    }
    let mut memo: Vec<_> = state
        .memo
        .keys()
        .map(|key| {
            (
                key.0 == parser.id(),
                key.1,
                format!("{:?}", state.memo_get::<()>(*key)),
            )
        })
        .collect();
    memo.sort();
    let tree = state.take_cst();
    let projection = format!(
        "{:?}:{:?}:{:?}:{:?}:{:?}:{memo:?}:{}:{}:{initial_layout}:{}",
        state.input(),
        state.observer,
        state.diagnostics,
        state.observed_tokens,
        tree,
        state.parser_invocations,
        state.backtrack_count,
        Arc::strong_count(&typed.f)
    );
    drop(state);
    drop(parser);
    drop(slot);
    let owners = Arc::strong_count(&typed.f);
    drop(typed);
    (
        format!("{replies:?}"),
        projection,
        Arc::strong_count(&source),
        owners,
    )
}
#[test]
fn lex_config_preserves_captures_empty_success_registry_priority_memo_and_ownership() {
    let inputs = [
        "",
        "x",
        " ",
        "  x",
        "\t",
        "\r\n",
        "\u{b}",
        "\u{85}",
        "\u{a0}",
        "\u{200b}",
        " \u{3000}β",
        "\u{2028}x",
        "\t\n\r x",
        "\u{feff}",
        "β ",
        "👩‍💻",
    ];
    let mut count = 0;
    for text in inputs {
        for profile in 0..7 {
            for registered in [false, true] {
                for cst in [false, true] {
                    for packrat in [false, true] {
                        for mutate in [false, true] {
                            assert_eq!(
                                execute_case(
                                    false, text, profile, registered, cst, packrat, mutate
                                ),
                                execute_case(true, text, profile, registered, cst, packrat, mutate),
                                "{text:?}/{profile}/{registered}/{cst}/{packrat}/{mutate}"
                            );
                            count += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(count, 1792);
}

struct DropProbe(Arc<Mutex<Vec<bool>>>);
impl Drop for DropProbe {
    fn drop(&mut self) {
        let held = TYPED_LEX_SPACES.try_lock().is_err();
        self.0.lock().unwrap().push(held);
    }
}
impl DropProbe {
    fn touch(&self) {
        let _ = self.0.lock().unwrap().len();
    }
}
fn tracked(id: ParserId, events: &Arc<Mutex<Vec<bool>>>) -> Parser<()> {
    let probe = DropProbe(Arc::clone(events));
    Parser::with_id(id, move |state| {
        probe.touch();
        let start = state.input().clone();
        Reply::Ok {
            value: (),
            span: empty_span(&start),
            consumed: false,
            committed: false,
            rest: start,
        }
    })
}
#[test]
fn lex_registry_replacement_releases_old_parser_once_under_lock() {
    for before in [true, false] {
        let events = Arc::new(Mutex::new(Vec::new()));
        let id = ParserId::fresh();
        let slot = Slot(id.as_u32());
        let old = tracked(id, &events);
        let returned = if before {
            before_register(old)
        } else {
            register_typed_lex_space(old)
        };
        assert_eq!(returned, id);
        let new = tracked(id, &events);
        let returned = if before {
            before_register(new)
        } else {
            register_typed_lex_space(new)
        };
        assert_eq!(returned, id);
        assert_eq!(*events.lock().unwrap(), vec![true]);
        drop(slot);
        assert_eq!(*events.lock().unwrap(), vec![true, false]);
        assert_eq!(Arc::strong_count(&events), 1);
    }
}
