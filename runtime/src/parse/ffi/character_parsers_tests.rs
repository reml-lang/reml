//! Compares scalar, set, and peek callbacks for rejection, positions, owned values, and sentinels.
use super::super::{dec_ref, parser_from_ptr, reml_parse_parser_release, runtime_plan_from_ptr};
use super::*;
use crate::run_config::RunConfig;
extern "C" fn before_reml_parse_char(value: u32) -> *mut reml_parse_parser_t {
    let Some(expected) = char::from_u32(value) else {
        return std::ptr::null_mut();
    };
    let parser = Parser::new(move |state| {
        let start = state.input().clone();
        let Some(actual) = start.remaining().chars().next() else {
            return Reply::Err {
                error: ParseError::new(
                    format!("expected character `{expected}`"),
                    start.position(),
                )
                .with_expected_tokens([expected.to_string()]),
                consumed: false,
                committed: false,
            };
        };
        if actual != expected {
            return Reply::Err {
                error: ParseError::new(
                    format!("expected character `{expected}`"),
                    start.position(),
                )
                .with_expected_tokens([expected.to_string()]),
                consumed: false,
                committed: false,
            };
        }
        let rest = start.advance(actual.len_utf8());
        let span = start.span_to(&rest);
        state.set_input(rest.clone());
        Reply::Ok {
            value: ParseValue(unsafe { reml_box_char(actual as u32) }),
            span,
            consumed: true,
            committed: false,
            rest,
        }
    });
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::CharSet {
            chars: expected.to_string(),
            negated: false,
        }),
    )
}

extern "C" fn before_reml_std_parse_one_of_v1(
    _chars: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let chars = string_from_ptr(_chars);
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let mut iter = start_input.remaining().char_indices();
        let Some((_, ch)) = iter.next() else {
            return Reply::Err {
                error: ParseError::new("oneOf: 入力がありません", start_input.position()),
                consumed: false,
                committed: false,
            };
        };
        if chars.chars().any(|c| c == ch) {
            let rest = start_input.advance(ch.len_utf8());
            let span = start_input.span_to(&rest);
            state.set_input(rest.clone());
            Reply::Ok {
                value: ParseValue(unsafe { reml_box_char(ch as u32) }),
                span,
                consumed: true,
                committed: false,
                rest,
            }
        } else {
            Reply::Err {
                error: ParseError::new(
                    format!("oneOf: 許可されていない文字: {}", ch),
                    start_input.position(),
                ),
                consumed: false,
                committed: false,
            }
        }
    });
    parser_into_ptr(parser)
}

extern "C" fn before_reml_std_parse_none_of_v1(
    _chars: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let chars = string_from_ptr(_chars);
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let mut iter = start_input.remaining().char_indices();
        let Some((_, ch)) = iter.next() else {
            return Reply::Err {
                error: ParseError::new("noneOf: 入力がありません", start_input.position()),
                consumed: false,
                committed: false,
            };
        };
        if chars.chars().any(|c| c == ch) {
            Reply::Err {
                error: ParseError::new(
                    format!("noneOf: 許可されていない文字: {}", ch),
                    start_input.position(),
                ),
                consumed: false,
                committed: false,
            }
        } else {
            let rest = start_input.advance(ch.len_utf8());
            let span = start_input.span_to(&rest);
            state.set_input(rest.clone());
            Reply::Ok {
                value: ParseValue(unsafe { reml_box_char(ch as u32) }),
                span,
                consumed: true,
                committed: false,
                rest,
            }
        }
    });
    parser_into_ptr(parser)
}

extern "C" fn before_reml_std_parse_peek_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let span = start_input.span_to(&start_input);
        let value = start_input
            .remaining()
            .chars()
            .next()
            .map(|ch| ParseValue(unsafe { reml_box_char(ch as u32) }))
            .unwrap_or_else(|| ParseValue(unsafe { reml_box_char(OPTION_NONE_CHAR_SENTINEL) }));
        Reply::Ok {
            value,
            span,
            consumed: false,
            committed: false,
            rest: start_input,
        }
    });
    parser_into_ptr(parser)
}

extern "C" fn before_reml_option_is_none_value(value: *mut c_void) -> bool {
    if value.is_null() {
        return true;
    }
    unsafe {
        reml_get_type_tag(value) == REML_TAG_CHAR
            && reml_unbox_char(value) == OPTION_NONE_CHAR_SENTINEL
    }
}

fn string_arg(text: &str) -> reml_string_t {
    reml_string_t {
        data: text.as_ptr().cast(),
        length: text.len() as i64,
    }
}
fn set_pair(chars: &str, exclude: bool) -> (*mut reml_parse_parser_t, *mut reml_parse_parser_t) {
    let chars = chars.to_owned();
    let arg = string_arg(&chars);
    if exclude {
        (
            before_reml_std_parse_none_of_v1(&arg),
            reml_std_parse_none_of_v1(&arg),
        )
    } else {
        (
            before_reml_std_parse_one_of_v1(&arg),
            reml_std_parse_one_of_v1(&arg),
        )
    }
}
fn config(mode: usize) -> RunConfig {
    let mut cfg = RunConfig {
        packrat: mode & 1 != 0,
        ..RunConfig::default()
    };
    if mode & 2 != 0 {
        cfg.extensions.insert(
            "limits".into(),
            serde_json::json!({"max_depth":0})
                .as_object()
                .unwrap()
                .clone(),
        );
    }
    cfg
}
fn observe(pointer: *mut reml_parse_parser_t, text: &str, offset: usize, cfg: RunConfig) -> String {
    if pointer.is_null() {
        return "null".into();
    }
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
            let scalar = unsafe { reml_unbox_char(value.ptr()) };
            let old_none = before_reml_option_is_none_value(value.ptr());
            let new_none = reml_option_is_none_value(value.ptr());
            assert_eq!(old_none, new_none);
            unsafe { dec_ref(value.ptr()) };
            format!(
                "ok:{scalar}:{old_none}:{span:?}:{:?}:{consumed}:{committed}",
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
fn scalar_set_and_peek_match_legacy_empty_utf8_rejection_and_consumption() {
    let mut pairs = vec![(before_reml_std_parse_peek_v1(), reml_std_parse_peek_v1())];
    for value in [
        0,
        65,
        0x3042,
        0x1f600,
        0xd7ff,
        0xd800,
        0xdfff,
        0xe000,
        0x10ffff,
        0x110000,
        u32::MAX,
    ] {
        pairs.push((before_reml_parse_char(value), reml_parse_char(value)));
    }
    for chars in ["", "a", "ab", "aab", "あ😀", "\0", "\r\n", "\u{10ffff}"] {
        for exclude in [false, true] {
            pairs.push(set_pair(chars, exclude));
        }
    }
    for (old, new) in pairs {
        let before = runtime_plan_from_ptr(old);
        let current = runtime_plan_from_ptr(new);
        assert_eq!(before.is_some(), current.is_some());
        if let (Some(before), Some(current)) = (before, current) {
            assert_eq!(
                format!("{:?}", before.plan()),
                format!("{:?}", current.plan())
            );
        }
        for mode in 0..4 {
            for text in [
                "",
                "a",
                "b",
                "x",
                "あ",
                "😀",
                "\0x",
                "a\r\nあ",
                "😀あx",
                "\u{d7ff}",
                "\u{e000}",
                "\u{10ffff}",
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
    for (old, new) in [
        (
            before_reml_std_parse_one_of_v1(std::ptr::null()),
            reml_std_parse_one_of_v1(std::ptr::null()),
        ),
        (
            before_reml_std_parse_none_of_v1(std::ptr::null()),
            reml_std_parse_none_of_v1(std::ptr::null()),
        ),
    ] {
        assert_eq!(
            observe(old, "a", 0, RunConfig::default()),
            observe(new, "a", 0, RunConfig::default())
        );
        reml_parse_parser_release(old);
        reml_parse_parser_release(new);
    }
}
#[test]
fn peek_and_nullable_char_preserve_borrowed_values_and_sentinels() {
    assert!(before_reml_option_is_none_value(std::ptr::null_mut()));
    assert!(reml_option_is_none_value(std::ptr::null_mut()));
    for scalar in [0, 65, 0x3042, OPTION_NONE_CHAR_SENTINEL] {
        let value = unsafe { reml_box_char(scalar) };
        assert_eq!(
            before_reml_option_is_none_value(value),
            scalar == OPTION_NONE_CHAR_SENTINEL
        );
        assert_eq!(
            reml_option_is_none_value(value),
            scalar == OPTION_NONE_CHAR_SENTINEL
        );
        assert_eq!(unsafe { reml_unbox_char(value) }, scalar);
        unsafe { dec_ref(value) };
    }
    for value in [
        unsafe { super::super::reml_box_i64(OPTION_NONE_CHAR_SENTINEL as i64) },
        unsafe { super::super::reml_box_bool(0) },
        super::super::box_string_from_str("").ptr(),
    ] {
        assert!(!before_reml_option_is_none_value(value));
        assert!(!reml_option_is_none_value(value));
        unsafe { dec_ref(value) };
    }
    for pointer in [before_reml_std_parse_peek_v1(), reml_std_parse_peek_v1()] {
        for (input, scalar) in [
            ("", OPTION_NONE_CHAR_SENTINEL),
            ("あ", 0x3042),
            ("\u{10ffff}", 0x10ffff),
        ] {
            let parser = parser_from_ptr(pointer).unwrap();
            let mut state = ParseState::new(input, RunConfig::default());
            let Reply::Ok {
                value,
                rest,
                span,
                consumed,
                committed,
            } = parser.parse(&mut state)
            else {
                panic!("peekが拒否された")
            };
            assert_eq!(unsafe { reml_unbox_char(value.ptr()) }, scalar);
            assert!(!consumed);
            assert!(!committed);
            assert_eq!(rest.position().byte, 0);
            assert_eq!(span.start, span.end);
            assert_eq!(state.input().position().byte, 0);
            unsafe { dec_ref(value.ptr()) };
        }
        reml_parse_parser_release(pointer);
    }
}
#[test]
fn character_and_set_snapshots_outlive_parser_and_input_on_a_small_stack() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let long_set = "あ".repeat(65536) + "😀";
            let input = "😀".to_owned() + &"あ".repeat(65536);
            for (old, new) in [
                set_pair(&long_set, false),
                set_pair("x", true),
                (before_reml_parse_char(0x1f600), reml_parse_char(0x1f600)),
                (before_reml_std_parse_peek_v1(), reml_std_parse_peek_v1()),
            ] {
                let mut held = Vec::new();
                for pointer in [old, new] {
                    let parser = parser_from_ptr(pointer).unwrap();
                    let mut state = ParseState::new(&input, RunConfig::default());
                    let Reply::Ok { value, .. } = parser.parse(&mut state) else {
                        panic!("文字が拒否された")
                    };
                    held.push(value.ptr());
                    drop(state);
                    drop(parser);
                    reml_parse_parser_release(pointer);
                }
                for value in held {
                    assert_eq!(unsafe { reml_unbox_char(value) }, 0x1f600);
                    unsafe { dec_ref(value) };
                }
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
#[test]
fn scalar_set_and_peek_timing_comparison_matches_legacy_results() {
    use std::{hint::black_box, time::Instant};
    let pairs = [
        (before_reml_parse_char(0x3042), reml_parse_char(0x3042)),
        set_pair("aあ😀", false),
        set_pair("x", true),
        (before_reml_std_parse_peek_v1(), reml_std_parse_peek_v1()),
    ];
    for (face, (old, new)) in pairs.into_iter().enumerate() {
        let parsers = [parser_from_ptr(old).unwrap(), parser_from_ptr(new).unwrap()];
        for round in 0..5 {
            let mut elapsed = [0u128; 2];
            let mut sums = [0u64; 2];
            for index in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..2000 {
                    let mut state = ParseState::new(black_box("あx"), RunConfig::default());
                    if let Reply::Ok { value, .. } = parsers[index].parse(&mut state) {
                        sums[index] += unsafe { reml_unbox_char(value.ptr()) } as u64;
                        unsafe { dec_ref(value.ptr()) };
                    }
                }
                elapsed[index] = start.elapsed().as_nanos();
            }
            assert_eq!(sums[0], sums[1]);
            println!(
                "CMR_CHARACTER_PERF face={face} round={round} before_ns={} current_ns={} sum={}",
                elapsed[0], elapsed[1], sums[0]
            );
        }
        drop(parsers);
        reml_parse_parser_release(old);
        reml_parse_parser_release(new);
    }
}
