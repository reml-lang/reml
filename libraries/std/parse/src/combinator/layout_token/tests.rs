//! Compares the queue, stack, rejection, consumption, CST, input, and memoization with the original implementation.
use super::super::*;

/// Consumes an indent, dedent, or newline layout token.
fn before_layout(text: impl AsRef<str>) -> Parser<()> {
    let expected = text.as_ref().to_string();
    Parser::new(move |state| {
        if !state.layout_active() {
            return Reply::Err {
                error: ParseError::new(
                    format!("レイアウトが無効の状態で {} を要求しました", expected),
                    state.input().position(),
                )
                .with_expected_tokens([expected.clone()]),
                consumed: false,
                committed: false,
            };
        }
        state.produce_layout_tokens();
        if let Some(token) = state.layout_pop_token() {
            if token == expected {
                if state.cst_enabled() {
                    let span = empty_span(state.input());
                    state.record_cst_trivia(
                        TriviaKind::Layout,
                        TextString::from(token),
                        span,
                        true,
                    );
                }
                return Reply::Ok {
                    value: (),
                    span: empty_span(state.input()),
                    consumed: false,
                    committed: false,
                    rest: state.input().clone(),
                };
            } else {
                return Reply::Err {
                    error: ParseError::new(
                        format!("期待したレイアウトトークン: {}", expected),
                        state.input().position(),
                    )
                    .with_expected_tokens([expected.clone()]),
                    consumed: false,
                    committed: false,
                };
            }
        }
        Reply::Err {
            error: ParseError::new(
                format!("レイアウトトークンが不足しています: {}", expected),
                state.input().position(),
            )
            .with_expected_tokens([expected.clone()]),
            consumed: false,
            committed: false,
        }
    })
}

struct TextProbe {
    text: Arc<str>,
    events: Arc<Mutex<Vec<String>>>,
}
impl AsRef<str> for TextProbe {
    fn as_ref(&self) -> &str {
        self.events
            .lock()
            .unwrap()
            .push(format!("as-ref:{}", Arc::strong_count(&self.text)));
        &self.text
    }
}
impl Drop for TextProbe {
    fn drop(&mut self) {
        self.events
            .lock()
            .unwrap()
            .push(format!("text-drop:{}", Arc::strong_count(&self.text)));
    }
}
#[derive(Clone, Copy, Debug)]
struct Case<'a> {
    input: &'a str,
    expected: &'a str,
    layout: usize,
    pending: usize,
    stack: usize,
    offset: bool,
    packrat: bool,
    cst: bool,
}
fn execute(before: bool, case: Case<'_>, id: ParserId) -> (String, String, Vec<String>) {
    let source: Arc<str> = if case.offset {
        format!("γ\n{}", case.input)
    } else {
        case.input.to_owned()
    }
    .into();
    let config = RunConfig {
        packrat: case.packrat,
        require_eof: false,
        profile: true,
        left_recursion: LeftRecursionStrategy::Off,
        ..RunConfig::default()
    }
    .with_extension("parse", |mut e| {
        e.insert("cst".into(), json!(case.cst));
        e
    });
    let mut state = ParseState::new_shared(Arc::clone(&source), config);
    if case.offset {
        state.set_input(state.input().advance("γ\n".len()));
    }
    state.set_layout_profile((case.layout != 0).then(|| LayoutProfile {
        indent_token: if case.layout == 3 { "⤴" } else { "<indent>" }.into(),
        dedent_token: "<dedent>".into(),
        newline_token: "<newline>".into(),
        offside: case.layout >= 2,
        allow_mixed_tabs: case.layout == 3,
    }));
    state.layout_pending = match case.pending {
        0 => VecDeque::new(),
        1 => ["<indent>", "tail"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        2 => ["⤴", ""].into_iter().map(str::to_owned).collect(),
        _ => ["", "<newline>"].into_iter().map(str::to_owned).collect(),
    };
    state.layout_stack = match case.stack {
        0 => vec![],
        1 => vec![0],
        _ => vec![0, 2, 4],
    };
    let events = Arc::new(Mutex::new(Vec::new()));
    let text: Arc<str> = case.expected.into();
    let arg = TextProbe {
        text: Arc::clone(&text),
        events: Arc::clone(&events),
    };
    let mut parser = if before {
        before_layout(arg)
    } else {
        layout_token(arg)
    };
    parser.id = id;
    let mut replies = Vec::new();
    for _ in 0..2 {
        let reply = parser.parse(&mut state);
        replies.push(format!("{reply:?}:arc={}", Arc::strong_count(&source)));
        drop(reply);
        state.set_input(
            Input::from_arc_str(Arc::clone(&source)).advance(if case.offset {
                "γ\n".len()
            } else {
                0
            }),
        );
    }
    let mut keys: Vec<_> = state.memo.keys().copied().collect();
    keys.sort_by_key(|k| (k.0.as_u32(), k.1));
    let memo: Vec<_> = keys
        .iter()
        .map(|k| (k.0.as_u32(), k.1, format!("{:?}", state.memo_get::<()>(*k))))
        .collect();
    let cst = state.take_cst();
    let projection = format!(
        "{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{}:{}:{:?}:{:?}:{:?}",
        state.input(),
        state.layout_profile,
        state.layout_pending,
        state.layout_stack,
        state.diagnostics,
        state.observer,
        state.parser_invocations,
        state.backtrack_count,
        memo,
        cst,
        state.observed_tokens
    );
    for key in keys {
        drop(state.memo.remove(&key));
    }
    drop(state);
    drop(parser);
    events.lock().unwrap().push(format!(
        "end:{}:{}",
        Arc::strong_count(&source),
        Arc::strong_count(&text)
    ));
    let trace = events.lock().unwrap().clone();
    (format!("{replies:?}"), projection, trace)
}
#[test]
fn layout_token_preserves_rejection_pop_cst_nonconsumption_and_borrow_lifetime() {
    let mut count = 0;
    for input in [
        "",
        "x",
        "  x",
        "\n  β",
        "\r\n\t😀",
        "\n \tx",
        "\n  ",
        " \t",
        "😀",
        " \n",
    ] {
        for expected in ["<indent>", "<dedent>", "<newline>", "⤴", "wrong", ""] {
            for layout in 0..4 {
                for pending in 0..4 {
                    for stack in 0..3 {
                        for offset in [false, true] {
                            for packrat in [false, true] {
                                for cst in [false, true] {
                                    let case = Case {
                                        input,
                                        expected,
                                        layout,
                                        pending,
                                        stack,
                                        offset,
                                        packrat,
                                        cst,
                                    };
                                    let id = ParserId::fresh();
                                    assert_eq!(
                                        execute(false, case, id),
                                        execute(true, case, id),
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
    assert_eq!(count, 23040);
}
