//! Compares whitespace selection, rejection, ownership, and unchanged CST and memoization with the original.
use super::super::*;

/// Consumes whitespace.
fn before_space() -> Parser<()> {
    let id = parser_id_from_name("space");
    Parser::with_id(id, move |state| {
        let ascii_only = lex_uses_ascii_compat(&state.run_config);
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
            Reply::Err {
                error: ParseError::new("空白を1文字以上要求します", start.position()),
                consumed: false,
                committed: false,
            }
        }
    })
}

fn execute_case(
    before: bool,
    text: &str,
    lex: usize,
    cst: bool,
    packrat: bool,
    prefix: bool,
    layout: usize,
) -> (String, String, usize) {
    let prefix_text = if prefix { "γ\n" } else { "" };
    let source: Arc<str> = format!("{prefix_text}{text}").into();
    let mut cfg = RunConfig {
        packrat,
        profile: true,
        require_eof: false,
        left_recursion: LeftRecursionStrategy::Off,
        ..RunConfig::default()
    };
    let choices = [
        json!({}),
        json!({"profile":"ascii-compat","identifier_profile":"unicode"}),
        json!({"profile":"unicode","identifier_profile":"ascii-compat"}),
        json!({"identifier_profile":"ascii-compat"}),
        json!({"identifier_profile":"unicode"}),
        json!({"profile":12,"identifier_profile":"ascii-compat"}),
        json!({"profile":"unknown"}),
    ];
    if lex > 0 {
        let mut selected = choices[lex].as_object().unwrap().clone();
        selected.insert("space_id".into(), json!(4000000021u32));
        cfg.extensions.insert("lex".into(), selected);
    }
    cfg.extensions.insert(
        "parse".into(),
        json!({"cst":cst}).as_object().unwrap().clone(),
    );
    let mut state = ParseState::new_shared(Arc::clone(&source), cfg);
    state.set_input(state.input().advance(prefix_text.len()));
    state.set_layout_profile(match layout {
        0 => None,
        1 => Some(LayoutProfile::default()),
        _ => Some(LayoutProfile {
            offside: false,
            ..LayoutProfile::default()
        }),
    });
    state.layout_pending.extend(["queued".into(), "".into()]);
    state.layout_stack.extend([2, 4]);
    let parser = if before { before_space() } else { space() };
    assert_eq!(parser.id(), parser_id_from_name("space"));
    let selected_space = state.space().map(|p| p.id());
    let mut replies = Vec::new();
    for _ in 0..2 {
        let reply = parser.parse(&mut state);
        replies.push(format!("{reply:?}:refs={}", Arc::strong_count(&source)));
        drop(reply);
        assert_eq!(state.space().map(|p| p.id()), selected_space);
        state.set_input(Input::from_arc_str(Arc::clone(&source)).advance(prefix_text.len()));
    }
    let mut memo: Vec<_> = state
        .memo
        .keys()
        .map(|k| (k.0.as_u32(), k.1, format!("{:?}", state.memo_get::<()>(*k))))
        .collect();
    memo.sort();
    let tree = state.take_cst();
    let projection = format!(
        "{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{}:{}:{:?}:{:?}:{:?}:{:?}",
        state.input(),
        state.observer,
        state.diagnostics,
        state.observed_tokens,
        tree,
        memo,
        state.parser_invocations,
        state.backtrack_count,
        state.budget_error,
        state.layout_profile,
        state.layout_pending,
        state.layout_stack
    );
    drop(state);
    drop(parser);
    (
        format!("{replies:?}"),
        projection,
        Arc::strong_count(&source),
    )
}

#[test]
fn required_whitespace_preserves_selection_prefix_rejection_and_input_ownership() {
    let inputs = [
        "",
        "x",
        " ",
        "  x",
        "\t",
        "\t x",
        "\n",
        "\r\n",
        "\r",
        "\u{b}",
        "\u{c}",
        "\0",
        "\u{85}",
        "\u{a0}",
        "\u{1680}",
        "\u{2000}",
        "\u{2003}",
        "\u{200b}",
        "\u{2028}",
        "\u{2029}",
        "\u{202f}",
        "\u{205f}",
        "\u{3000}",
        "\u{feff}",
        "\t\n\r x",
        " \u{3000}β",
        "\u{a0} \t😀",
        "\u{200b} ",
        " \u{200b}\t",
        "\u{2028}x",
        " \r\n \nβ",
        "β ",
    ];
    let mut count = 0;
    for input in inputs {
        for lex in 0..7 {
            for cst in [false, true] {
                for packrat in [false, true] {
                    for prefix in [false, true] {
                        for layout in 0..3 {
                            assert_eq!(
                                execute_case(false, input, lex, cst, packrat, prefix, layout),
                                execute_case(true, input, lex, cst, packrat, prefix, layout),
                                "{input:?}/{lex}/{cst}/{packrat}/{prefix}/{layout}"
                            );
                            count += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(count, 5376);
}
