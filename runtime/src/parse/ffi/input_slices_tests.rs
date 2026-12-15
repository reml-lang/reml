//! Compares width checks and owned text tokens with the original callbacks at UTF-8 boundaries and after input release.
use super::super::{dec_ref, parser_from_ptr, reml_parse_parser_release, string_from_value};
use super::*;
use crate::run_config::RunConfig;
fn before_invalid_text_parser(message: &'static str) -> *mut reml_parse_parser_t {
    let parser: FfiParser = Parser::new(move |state| Reply::Err {
        error: ParseError::new(message, state.input().position()),
        consumed: false,
        committed: false,
    });
    parser_into_ptr(parser)
}

extern "C" fn before_reml_std_parse_take_v1(_bytes: i64) -> *mut reml_parse_parser_t {
    let Ok(bytes) = usize::try_from(_bytes) else {
        return before_invalid_text_parser("take: バイト数は0以上でなければなりません");
    };
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        if bytes == 0 {
            let span = start_input.span_to(&start_input);
            return Reply::Ok {
                value: box_string_from_str(""),
                span,
                consumed: false,
                committed: false,
                rest: start_input,
            };
        }
        let remaining = start_input.remaining();
        if remaining.len() < bytes {
            return Reply::Err {
                error: ParseError::new("take: 入力が足りません", start_input.position()),
                consumed: false,
                committed: false,
            };
        }
        if !remaining.is_char_boundary(bytes) {
            return Reply::Err {
                error: ParseError::new(
                    "take: UTF-8 境界でないため取得できません",
                    start_input.position(),
                ),
                consumed: false,
                committed: false,
            };
        }
        let rest = start_input.advance(bytes);
        let span = start_input.span_to(&rest);
        let value = box_string_from_str(&remaining[..bytes]);
        state.set_input(rest.clone());
        Reply::Ok {
            value,
            span,
            consumed: true,
            committed: false,
            rest,
        }
    });
    parser_into_ptr(parser)
}

extern "C" fn before_reml_std_parse_take_codepoints_v1(_count: i64) -> *mut reml_parse_parser_t {
    let Ok(count) = usize::try_from(_count) else {
        return before_invalid_text_parser("takeCodepoints: 個数は0以上でなければなりません");
    };
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        if count == 0 {
            let span = start_input.span_to(&start_input);
            return Reply::Ok {
                value: box_string_from_str(""),
                span,
                consumed: false,
                committed: false,
                rest: start_input,
            };
        }
        let mut end = 0usize;
        let mut seen = 0usize;
        for (idx, ch) in start_input.remaining().char_indices() {
            end = idx + ch.len_utf8();
            seen += 1;
            if seen >= count {
                break;
            }
        }
        if seen < count {
            return Reply::Err {
                error: ParseError::new("takeCodepoints: 入力が足りません", start_input.position()),
                consumed: false,
                committed: false,
            };
        }
        let rest = start_input.advance(end);
        let span = start_input.span_to(&rest);
        let token = &start_input.remaining()[..end];
        let boxed = box_string_from_str(token);
        state.set_input(rest.clone());
        Reply::Ok {
            value: boxed,
            span,
            consumed: true,
            committed: false,
            rest,
        }
    });
    parser_into_ptr(parser)
}

extern "C" fn before_reml_std_parse_grapheme_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let remaining = start_input.remaining();
        let remaining_str = UnicodeStr::from(remaining);
        let mut iter = remaining_str.iter_graphemes();
        let Some(first) = iter.next() else {
            return Reply::Err {
                error: ParseError::new("grapheme: 入力がありません", start_input.position()),
                consumed: false,
                committed: false,
            };
        };
        let rest = start_input.advance(first.len());
        let span = start_input.span_to(&rest);
        let value = box_string_from_str(first);
        state.set_input(rest.clone());
        Reply::Ok {
            value,
            span,
            consumed: true,
            committed: false,
            rest,
        }
    });
    parser_into_ptr(parser)
}

fn config(mode: usize) -> RunConfig {
    let mut cfg = RunConfig {
        packrat: mode & 1 != 0,
        ..RunConfig::default()
    };
    if mode & 6 != 0 {
        let mut limits = serde_json::Map::new();
        if mode & 2 != 0 {
            limits.insert("max_depth".into(), serde_json::json!(0));
        }
        if mode & 4 != 0 {
            limits.insert("max_ast_nodes".into(), serde_json::json!(0));
        }
        cfg.extensions.insert("limits".into(), limits);
    }
    cfg
}
fn observe(pointer: *mut reml_parse_parser_t, text: &str, offset: usize, cfg: RunConfig) -> String {
    let parser = parser_from_ptr(pointer).unwrap();
    let mut state = ParseState::new(text, cfg);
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
            let output = string_from_value(value.ptr()).expect("投影値がStrではない");
            unsafe { dec_ref(value.ptr()) };
            format!(
                "ok:{output:?}:{span:?}:{:?}:{consumed}:{committed}",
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
fn byte_scalar_and_grapheme_slices_match_legacy_widths_offsets_and_budgets() {
    let mut pairs = vec![(
        before_reml_std_parse_grapheme_v1(),
        reml_std_parse_grapheme_v1(),
    )];
    for width in [i64::MIN, -1, 0, 1, 2, 3, 4, 5, 8, i64::MAX] {
        pairs.push((
            before_reml_std_parse_take_v1(width),
            reml_std_parse_take_v1(width),
        ));
        pairs.push((
            before_reml_std_parse_take_codepoints_v1(width),
            reml_std_parse_take_codepoints_v1(width),
        ));
    }
    for message in [
        "symbol: space parserが必要です",
        "stringRawHash: hash level上限255を超えています",
        "拒否",
    ] {
        pairs.push((
            before_invalid_text_parser(message),
            invalid_text_parser(message),
        ));
    }
    for (old, new) in pairs {
        for mode in 0..8 {
            for text in [
                "",
                "x",
                "abc",
                "あx",
                "😀x",
                "あ😀x",
                "e\u{301}x",
                "👩‍💻x",
                "🇯🇵x",
                "\r\nx",
                "a\nあ",
                "\0x",
                "क\u{93f}x",
                "\u{10ffff}x",
            ] {
                for offset in text
                    .char_indices()
                    .map(|(i, _)| i)
                    .chain(std::iter::once(text.len()))
                {
                    assert_eq!(
                        observe(old, text, offset, config(mode)),
                        observe(new, text, offset, config(mode)),
                        "text={text:?},offset={offset},mode={mode}"
                    );
                }
            }
        }
        reml_parse_parser_release(old);
        reml_parse_parser_release(new);
    }
}
#[test]
fn slices_preserve_zero_width_success_rejection_order_and_owned_text() {
    for (old, new) in [
        (before_reml_std_parse_take_v1(0), reml_std_parse_take_v1(0)),
        (
            before_reml_std_parse_take_codepoints_v1(0),
            reml_std_parse_take_codepoints_v1(0),
        ),
    ] {
        for pointer in [old, new] {
            let parser = parser_from_ptr(pointer).unwrap();
            let mut state = ParseState::new("あ", RunConfig::default());
            let Reply::Ok {
                value,
                rest,
                span,
                consumed,
                committed,
            } = parser.parse(&mut state)
            else {
                panic!("零幅が拒否された")
            };
            assert_eq!(string_from_value(value.ptr()).as_deref(), Some(""));
            assert!(!consumed);
            assert!(!committed);
            assert_eq!(span.start, span.end);
            assert_eq!(rest.position().byte, 0);
            assert_eq!(state.input().remaining(), "あ");
            unsafe { dec_ref(value.ptr()) };
            reml_parse_parser_release(pointer);
        }
    }
    for (old, new, expected) in [
        (
            before_reml_std_parse_take_v1(2),
            reml_std_parse_take_v1(2),
            "take: UTF-8 境界でないため取得できません",
        ),
        (
            before_reml_std_parse_take_v1(4),
            reml_std_parse_take_v1(4),
            "take: 入力が足りません",
        ),
        (
            before_reml_std_parse_take_codepoints_v1(2),
            reml_std_parse_take_codepoints_v1(2),
            "takeCodepoints: 入力が足りません",
        ),
    ] {
        for pointer in [old, new] {
            let parser = parser_from_ptr(pointer).unwrap();
            let mut state = ParseState::new("あ", RunConfig::default());
            let Reply::Err {
                error,
                consumed,
                committed,
            } = parser.parse(&mut state)
            else {
                panic!("不正幅が受理された")
            };
            assert_eq!(error.message, expected);
            assert!(!consumed);
            assert!(!committed);
            assert_eq!(state.input().position().byte, 0);
            reml_parse_parser_release(pointer);
        }
    }
}
#[test]
fn long_scalar_scan_and_grapheme_result_own_text_after_drops_on_small_stack() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let long = "あ😀".repeat(32768);
            for (old, new, text, shown) in [
                (
                    before_reml_std_parse_take_v1(long.len() as i64),
                    reml_std_parse_take_v1(long.len() as i64),
                    long.clone() + "x",
                    long.clone(),
                ),
                (
                    before_reml_std_parse_take_codepoints_v1(65536),
                    reml_std_parse_take_codepoints_v1(65536),
                    long.clone() + "x",
                    long.clone(),
                ),
                (
                    before_reml_std_parse_grapheme_v1(),
                    reml_std_parse_grapheme_v1(),
                    "👩‍💻".to_owned() + &long,
                    "👩‍💻".into(),
                ),
            ] {
                let mut held = Vec::new();
                for pointer in [old, new] {
                    let parser = parser_from_ptr(pointer).unwrap();
                    let mut state = ParseState::new(&text, RunConfig::default());
                    let Reply::Ok { value, .. } = parser.parse(&mut state) else {
                        panic!("長い投影が拒否された")
                    };
                    held.push(value.ptr());
                    drop(state);
                    drop(parser);
                    reml_parse_parser_release(pointer);
                }
                drop(text);
                for value in held {
                    assert_eq!(string_from_value(value).as_deref(), Some(shown.as_str()));
                    unsafe { dec_ref(value) };
                }
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
#[test]
fn slice_and_grapheme_timing_comparison_matches_legacy_results() {
    use std::{hint::black_box, time::Instant};
    let pairs = [
        (before_reml_std_parse_take_v1(3), reml_std_parse_take_v1(3)),
        (
            before_reml_std_parse_take_codepoints_v1(2),
            reml_std_parse_take_codepoints_v1(2),
        ),
        (
            before_reml_std_parse_grapheme_v1(),
            reml_std_parse_grapheme_v1(),
        ),
    ];
    for (face, (old, new)) in pairs.into_iter().enumerate() {
        let parsers = [parser_from_ptr(old).unwrap(), parser_from_ptr(new).unwrap()];
        for round in 0..5 {
            let mut elapsed = [0u128; 2];
            let mut widths = [0usize; 2];
            for index in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..2000 {
                    let mut state = ParseState::new(black_box("あ😀x"), RunConfig::default());
                    if let Reply::Ok { value, rest, .. } = parsers[index].parse(&mut state) {
                        widths[index] += rest.position().byte;
                        unsafe { dec_ref(value.ptr()) };
                    }
                }
                elapsed[index] = start.elapsed().as_nanos();
            }
            assert_eq!(widths[0], widths[1]);
            println!("CMR_INPUT_SLICE_PERF face={face} round={round} before_ns={} current_ns={} widths={}",elapsed[0],elapsed[1],widths[0]);
        }
        drop(parsers);
        reml_parse_parser_release(old);
        reml_parse_parser_release(new);
    }
}
