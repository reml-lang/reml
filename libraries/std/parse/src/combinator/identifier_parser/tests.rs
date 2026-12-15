//! Compares Unicode validation priority, rejection position, consumption, CST, memoization, and input ownership with the original.
use super::super::*;

/// Reads an identifier and returns the matching text.
fn before_identifier_value() -> Parser<String> {
    let id = parser_id_from_name("identifier");
    Parser::with_id(id, move |state| {
        let start_input = state.input().clone();
        let remaining = start_input.remaining();
        let mut chars = remaining.char_indices();
        let Some((_, first)) = chars.next() else {
            return Reply::Err {
                error: ParseError::new("識別子がありません", start_input.position()),
                consumed: false,
                committed: false,
            };
        };
        if let Err(msg) = state.identifier_profile().validate_char(first) {
            return Reply::Err {
                error: ParseError::new(msg, start_input.position()),
                consumed: false,
                committed: false,
            };
        }
        if !is_ident_start(first, state.identifier_profile()) {
            return Reply::Err {
                error: ParseError::new("識別子の先頭が不正です", start_input.position()),
                consumed: false,
                committed: false,
            };
        }
        let mut end = first.len_utf8();
        for (idx, ch) in chars {
            if let Err(msg) = state.identifier_profile().validate_char(ch) {
                return Reply::Err {
                    error: ParseError::new(msg, start_input.position()),
                    consumed: end > 0,
                    committed: false,
                };
            }
            if is_ident_continue(ch, state.identifier_profile()) {
                end = idx + ch.len_utf8();
            } else {
                break;
            }
        }
        let rest = start_input.advance(end);
        let span = start_input.span_to(&rest);
        let value = remaining[..end].to_string();
        state.set_input(rest.clone());
        if state.cst_enabled() {
            state.record_cst_token(
                TextString::from("identifier"),
                TextString::from(value.clone()),
                span.clone(),
            );
        }
        Reply::Ok {
            value,
            span,
            consumed: true,
            committed: false,
            rest,
        }
    })
}

fn execute(before: bool, input: &str, flags: (bool, bool, bool, bool)) -> (String, String, usize) {
    let (ascii, cst, packrat, prefix) = flags;
    let prefix_text = if prefix { "γ\n" } else { "" };
    let source: Arc<str> = format!("{prefix_text}{input}").into();
    let mut cfg = RunConfig {
        packrat,
        profile: true,
        require_eof: false,
        left_recursion: LeftRecursionStrategy::Off,
        ..RunConfig::default()
    };
    cfg.extensions.insert(
        "lex".into(),
        json!({"identifier_profile":if ascii {"ascii-compat"}else{"unicode"}})
            .as_object()
            .unwrap()
            .clone(),
    );
    cfg.extensions.insert(
        "parse".into(),
        json!({"cst":cst}).as_object().unwrap().clone(),
    );
    let mut state = ParseState::new_shared(Arc::clone(&source), cfg);
    state.set_input(state.input().advance(prefix_text.len()));
    let parser = if before {
        before_identifier_value()
    } else {
        identifier_value()
    };
    assert_eq!(parser.id(), parser_id_from_name("identifier"));
    let mut replies = Vec::new();
    for _ in 0..2 {
        let reply = parser.parse(&mut state);
        replies.push(format!("{reply:?}:refs={}", Arc::strong_count(&source)));
        drop(reply);
        state.set_input(Input::from_arc_str(Arc::clone(&source)).advance(prefix_text.len()));
    }
    let mut memo: Vec<_> = state
        .memo
        .keys()
        .map(|k| {
            (
                k.0.as_u32(),
                k.1,
                format!("{:?}", state.memo_get::<String>(*k)),
            )
        })
        .collect();
    memo.sort();
    let tree = state.take_cst();
    let projection = format!(
        "{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{}:{}:{:?}",
        state.input(),
        state.observer,
        state.diagnostics,
        state.observed_tokens,
        tree,
        memo,
        state.parser_invocations,
        state.backtrack_count,
        state.budget_error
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
fn identifier_parser_preserves_validation_priority_rejection_offset_and_cst_memo() {
    let inputs = [
        "",
        "a",
        "_",
        "ab12",
        "a b",
        "a!b",
        "a\nβ",
        "β",
        "β1_",
        "😀",
        "😀a",
        "1a",
        "-a",
        "\u{202E}a",
        "a\u{202E}",
        "a!\u{202E}",
        "\u{212B}",
        "a\u{212B}",
        "a!\u{212B}",
        "e\u{301}",
        "é",
        "a\u{200D}",
        "a\u{200C}",
        "a\u{FE0F}",
        "a\u{2066}",
        "a\u{0340}",
        "a\r\n!",
        "a\t!",
        "あ1_",
        "a🙂",
    ];
    let mut count = 0;
    for input in inputs {
        for ascii in [false, true] {
            for cst in [false, true] {
                for packrat in [false, true] {
                    for prefix in [false, true] {
                        let flags = (ascii, cst, packrat, prefix);
                        assert_eq!(
                            execute(false, input, flags),
                            execute(true, input, flags),
                            "{input:?}:{flags:?}"
                        );
                        count += 1;
                    }
                }
            }
        }
    }
    assert_eq!(count, 480);
}
