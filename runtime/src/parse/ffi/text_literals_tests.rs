//! Compares empty tokens, normalization, owned values, and diagnostics with the original text literal callbacks.
use super::super::{
    dec_ref, parser_from_ptr, reml_parse_parser_release, runtime_plan_from_ptr, string_from_value,
};
use super::*;
use crate::run_config::RunConfig;
extern "C" fn before_reml_std_parse_string_v1(
    _text: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let text = string_from_ptr(_text);
    let plan_text = text.clone();
    let return_text = text.clone();
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let remaining = start_input.remaining();
        if remaining.starts_with(&text) {
            let rest = start_input.advance(text.len());
            let span = start_input.span_to(&rest);
            state.set_input(rest.clone());
            Reply::Ok {
                value: box_string_from_str(&return_text),
                span,
                consumed: !text.is_empty(),
                committed: false,
                rest,
            }
        } else {
            let position = start_input.position();
            let diagnostic =
                PlanDiagnostic::expected_text(remaining, position.byte, [text.clone()]);
            Reply::Err {
                error: project_diagnostic_at(&diagnostic, position),
                consumed: false,
                committed: false,
            }
        }
    });
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::Literal { text: plan_text }),
    )
}

fn before_runtime_nfkc_casefold(input: &str) -> String {
    let normalized = input.nfkc().collect::<String>();
    let mut folded = String::with_capacity(normalized.len());
    for ch in normalized.chars() {
        match ch {
            'ß' | 'ẞ' => folded.push_str("ss"),
            _ => folded.extend(ch.to_lowercase()),
        }
    }
    folded
}

extern "C" fn before_reml_parse_string_case_insensitive(
    text: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let text = string_from_ptr(text);
    let expected = before_runtime_nfkc_casefold(&text);
    let plan_text = text.clone();
    let parser = Parser::new(move |state| {
        let start = state.input().clone();
        if expected.is_empty() {
            return Reply::Ok {
                value: box_string_from_str(""),
                span: start.span_to(&start),
                consumed: false,
                committed: false,
                rest: start,
            };
        }
        let remaining = start.remaining();
        let mut matched_end = None;
        for (index, ch) in remaining.char_indices() {
            let end = index + ch.len_utf8();
            let folded = before_runtime_nfkc_casefold(&remaining[..end]);
            if folded == expected {
                matched_end = Some(end);
                break;
            }
            // NFKC may compose a later combining mark with the preceding scalar
            // (for example `e` + U+0301 -> `é`), so a temporarily non-prefix
            // folded value is not sufficient evidence for early rejection.
            if folded.len() > expected.len() {
                break;
            }
        }
        let Some(end) = matched_end else {
            return Reply::Err {
                error: ParseError::new("case-insensitive literal mismatch", start.position())
                    .with_expected_tokens([expected.clone()]),
                consumed: false,
                committed: false,
            };
        };
        let matched = &remaining[..end];
        let rest = start.advance(end);
        let span = start.span_to(&rest);
        state.set_input(rest.clone());
        Reply::Ok {
            value: box_string_from_str(matched),
            span,
            consumed: end > 0,
            committed: false,
            rest,
        }
    });
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::CaseInsensitiveLiteral { text: plan_text }),
    )
}

fn before_exact_unit_parser(text: String, expected: String) -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| {
        let start = state.input().clone();
        if !start.remaining().starts_with(&text) {
            return Reply::Err {
                error: ParseError::new(format!("expected {expected}"), start.position())
                    .with_expected_tokens([expected.clone()]),
                consumed: false,
                committed: false,
            };
        }
        let rest = start.advance(text.len());
        let span = start.span_to(&rest);
        state.set_input(rest.clone());
        Reply::Ok {
            value: unit_value(),
            span,
            consumed: !text.is_empty(),
            committed: false,
            rest,
        }
    });
    parser_into_ptr(parser)
}

extern "C" fn before_reml_parse_expect_keyword(
    text: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let text = string_from_ptr(text);
    before_exact_unit_parser(text.clone(), format!("keyword `{text}`"))
}

extern "C" fn before_reml_parse_expect_symbol(
    text: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let text = string_from_ptr(text);
    before_exact_unit_parser(text.clone(), format!("symbol `{text}`"))
}

fn string_arg(text: &str) -> reml_string_t {
    reml_string_t {
        data: text.as_ptr().cast(),
        length: text.len() as i64,
    }
}
fn pair(face: usize, name: &str) -> (*mut reml_parse_parser_t, *mut reml_parse_parser_t) {
    let owned = name.to_owned();
    let arg = string_arg(&owned);
    let result = match face {
        0 => (
            before_reml_std_parse_string_v1(&arg),
            reml_std_parse_string_v1(&arg),
        ),
        1 => (
            before_reml_parse_string_case_insensitive(&arg),
            reml_parse_string_case_insensitive(&arg),
        ),
        2 => (
            before_reml_parse_expect_keyword(&arg),
            reml_parse_expect_keyword(&arg),
        ),
        _ => (
            before_reml_parse_expect_symbol(&arg),
            reml_parse_expect_symbol(&arg),
        ),
    };
    let before = runtime_plan_from_ptr(result.0);
    let current = runtime_plan_from_ptr(result.1);
    assert_eq!(before.is_some(), current.is_some());
    if let (Some(before), Some(current)) = (before, current) {
        assert_eq!(
            format!("{:?}", before.plan()),
            format!("{:?}", current.plan())
        );
    }
    result
}
fn config(mode: usize) -> RunConfig {
    let mut config = RunConfig {
        packrat: mode & 1 != 0,
        ..RunConfig::default()
    };
    if mode & 2 != 0 {
        config.extensions.insert(
            "limits".into(),
            serde_json::json!({"max_depth":0})
                .as_object()
                .unwrap()
                .clone(),
        );
    }
    config
}
fn observe(
    pointer: *mut reml_parse_parser_t,
    text: &str,
    offset: usize,
    config: RunConfig,
) -> String {
    let parser = parser_from_ptr(pointer).unwrap();
    let mut state = ParseState::new(text, config);
    let initial = state.input().advance(offset);
    state.set_input(initial);
    let shown = match parser.parse(&mut state) {
        Reply::Ok {
            value,
            rest,
            span,
            consumed,
            committed,
        } => {
            let output = if value.ptr() == unit_value().ptr() {
                "unit".to_owned()
            } else {
                let owned = string_from_value(value.ptr()).expect("literalがStr以外を返した");
                unsafe { dec_ref(value.ptr()) };
                format!("str:{owned:?}")
            };
            format!(
                "ok:{output}:{span:?}:{:?}:{consumed}:{committed}",
                rest.position()
            )
        }
        Reply::Err {
            error,
            consumed,
            committed,
        } => format!("err:{error:?}:{consumed}:{committed}"),
    };
    let diagnostics = state.take_diagnostics();
    format!(
        "{shown}|{:?}|{:?}|{diagnostics:?}",
        state.input().position(),
        state.input().remaining()
    )
}
#[test]
fn text_literals_match_legacy_utf8_empty_tokens_combining_chars_and_rejection() {
    for face in 0..4 {
        for name in [
            "", "x", "X", "Straße", "STRASSE", "ss", "é", "e\u{301}", "ﬀ", "ABC", "あ", "😀",
        ] {
            let (old, new) = pair(face, name);
            for mode in 0..4 {
                for text in [
                    "",
                    "x",
                    "y",
                    "xyz",
                    "X",
                    " XX",
                    "strasse!",
                    "Straße!",
                    "STRASSE!",
                    "ßx",
                    "ẞx",
                    "ssx",
                    "éx",
                    "e\u{301}x",
                    "ﬀx",
                    "FFx",
                    "ＦＦx",
                    "ＡＢＣx",
                    "あx",
                    "😀x",
                    "\r\néx",
                    "😀e\u{301}x",
                ] {
                    for offset in text
                        .char_indices()
                        .map(|(i, _)| i)
                        .chain(std::iter::once(text.len()))
                    {
                        assert_eq!(
                            observe(old, text, offset, config(mode)),
                            observe(new, text, offset, config(mode)),
                            "face={face},name={name},text={text:?},offset={offset},mode={mode}"
                        );
                    }
                }
            }
            reml_parse_parser_release(old);
            reml_parse_parser_release(new);
        }
    }
    for (old, new) in [
        (
            before_reml_std_parse_string_v1(std::ptr::null()),
            reml_std_parse_string_v1(std::ptr::null()),
        ),
        (
            before_reml_parse_string_case_insensitive(std::ptr::null()),
            reml_parse_string_case_insensitive(std::ptr::null()),
        ),
    ] {
        assert_eq!(
            observe(old, "x", 0, RunConfig::default()),
            observe(new, "x", 0, RunConfig::default())
        );
        reml_parse_parser_release(old);
        reml_parse_parser_release(new);
    }
}
#[test]
fn text_literals_preserve_empty_nonconsumption_nfkc_progress_and_source_spelling() {
    for face in 0..4 {
        let (old, new) = pair(face, "");
        for pointer in [old, new] {
            let parser = parser_from_ptr(pointer).unwrap();
            let mut state = ParseState::new("x", RunConfig::default());
            let Reply::Ok {
                value,
                rest,
                consumed,
                committed,
                ..
            } = parser.parse(&mut state)
            else {
                panic!("空字句が拒否された")
            };
            assert!(!consumed);
            assert!(!committed);
            assert_eq!(rest.position().byte, 0);
            assert_eq!(state.input().position().byte, 0);
            if value.ptr() != unit_value().ptr() {
                assert_eq!(string_from_value(value.ptr()).as_deref(), Some(""));
                unsafe { dec_ref(value.ptr()) };
            }
            reml_parse_parser_release(pointer);
        }
    }
    for (name, input, shown) in [
        ("é", "e\u{301}x", "e\u{301}"),
        ("SS", "ßx", "ß"),
        ("ff", "ﬀx", "ﬀ"),
        ("ABC", "ＡＢＣx", "ＡＢＣ"),
    ] {
        let (old, new) = pair(1, name);
        for pointer in [old, new] {
            let parser = parser_from_ptr(pointer).unwrap();
            let mut state = ParseState::new(input, RunConfig::default());
            let Reply::Ok { value, .. } = parser.parse(&mut state) else {
                panic!("NFKC接頭辞が拒否された")
            };
            assert_eq!(string_from_value(value.ptr()).as_deref(), Some(shown));
            unsafe { dec_ref(value.ptr()) };
            reml_parse_parser_release(pointer);
        }
    }
}
#[test]
fn long_literal_preserves_owned_text_after_input_and_parser_drop_on_small_stack() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let long = "あ".repeat(65536);
            for (face, name, input, shown) in [
                (0, long.as_str(), long.clone() + "x", long.as_str()),
                (1, "é", "e\u{301}".to_owned() + &long, "e\u{301}"),
            ] {
                let (old, new) = pair(face, name);
                let mut held = Vec::new();
                for pointer in [old, new] {
                    let parser = parser_from_ptr(pointer).unwrap();
                    let mut state = ParseState::new(&input, RunConfig::default());
                    let Reply::Ok { value, .. } = parser.parse(&mut state) else {
                        panic!("長いliteralが拒否された")
                    };
                    held.push(value.ptr());
                    drop(state);
                    drop(parser);
                    reml_parse_parser_release(pointer);
                }
                drop(input);
                for value in held {
                    assert_eq!(string_from_value(value).as_deref(), Some(shown));
                    unsafe { dec_ref(value) };
                }
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
#[test]
fn literal_casefold_and_expect_timing_comparison_matches_legacy_results() {
    use std::{hint::black_box, time::Instant};
    for (face, name, text) in [
        (0, "あ", "あx"),
        (1, "STRASSE", "Straße!"),
        (2, "x", "xyz"),
        (3, "=>", "=>x"),
    ] {
        let (old, new) = pair(face, name);
        let parsers = [parser_from_ptr(old).unwrap(), parser_from_ptr(new).unwrap()];
        for round in 0..5 {
            let mut elapsed = [0u128; 2];
            let mut bytes = [0usize; 2];
            for index in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..2000 {
                    let mut state = ParseState::new(black_box(text), RunConfig::default());
                    if let Reply::Ok { value, rest, .. } = parsers[index].parse(&mut state) {
                        bytes[index] += rest.position().byte;
                        if value.ptr() != unit_value().ptr() {
                            unsafe { dec_ref(value.ptr()) };
                        }
                    }
                }
                elapsed[index] = start.elapsed().as_nanos();
            }
            assert_eq!(bytes[0], bytes[1]);
            println!("CMR_TEXT_LITERAL_PERF face={face} round={round} before_ns={} current_ns={} bytes={}",elapsed[0],elapsed[1],bytes[0]);
        }
        drop(parsers);
        reml_parse_parser_release(old);
        reml_parse_parser_release(new);
    }
}
