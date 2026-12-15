//! Compares radix, separators, token ownership, rejection diagnostics, and input state with the original entry points.
use super::super::{
    parser_from_ptr, reml_parse_parser_release, reml_tuple_get, reml_unbox_i64, string_from_value,
};
use super::*;
use crate::run_config::RunConfig;
extern "C" fn before_reml_std_parse_int10_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let mut end = 0usize;
        for (idx, ch) in start_input.remaining().char_indices() {
            if ch.is_ascii_digit() {
                end = idx + ch.len_utf8();
            } else {
                break;
            }
        }
        if end == 0 {
            return Reply::Err {
                error: ParseError::new("int10: 1 文字以上の数字が必要です", start_input.position()),
                consumed: false,
                committed: false,
            };
        }
        let token = &start_input.remaining()[..end];
        let boxed = box_string_from_str(token);
        let rest = start_input.advance(end);
        let span = start_input.span_to(&rest);
        state.set_input(rest.clone());
        Reply::Ok {
            value: boxed,
            span,
            consumed: true,
            committed: false,
            rest,
        }
    });
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::Integer {
            radix: 10,
            output: IntegerOutput::Text,
        }),
    )
}

extern "C" fn before_reml_std_parse_int_auto_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let remaining = start_input.remaining();
        let (radix, prefix_len) = if remaining.starts_with("0x") || remaining.starts_with("0X") {
            (16i64, 2usize)
        } else if remaining.starts_with("0b") || remaining.starts_with("0B") {
            (2i64, 2usize)
        } else if remaining.starts_with("0o") || remaining.starts_with("0O") {
            (8i64, 2usize)
        } else {
            (10i64, 0usize)
        };

        let mut end = prefix_len;
        let mut saw_digit = false;
        let mut previous_underscore = false;
        let mut malformed_separator = false;
        for (idx, ch) in remaining[prefix_len..].char_indices() {
            let ok = if radix == 10 {
                ch.is_ascii_digit()
            } else {
                ch.is_digit(radix as u32)
            };
            if ok {
                saw_digit = true;
                previous_underscore = false;
                end = prefix_len + idx + ch.len_utf8();
            } else if ch == '_' {
                if !saw_digit || previous_underscore {
                    malformed_separator = true;
                    break;
                }
                previous_underscore = true;
            } else if prefix_len > 0 && ch.is_ascii_digit() {
                return Reply::Err {
                    error: ParseError::new(
                        format!("intAuto: 基数{radix}の範囲外の数字です (actual={ch})"),
                        start_input.position(),
                    ),
                    consumed: false,
                    committed: false,
                };
            } else {
                break;
            }
        }
        if end == prefix_len || previous_underscore || malformed_separator {
            return Reply::Err {
                error: ParseError::new(
                    if previous_underscore || malformed_separator {
                        "intAuto: separatorは数字の間に1つだけ必要です"
                    } else {
                        "intAuto: 1 文字以上の数字が必要です"
                    },
                    start_input.position(),
                ),
                consumed: false,
                committed: false,
            };
        }

        let digits = &remaining[prefix_len..end];
        let digits_boxed = box_string_from_str(digits);
        let radix_boxed = unsafe { reml_box_i64(radix) };
        let mut items = vec![radix_boxed, digits_boxed.ptr()];
        let tuple_ptr = unsafe { reml_tuple_from(items.len() as i64, items.as_mut_ptr()) };
        unsafe {
            // tuple_from retained both fields, so release the owners held locally during construction.
            dec_ref(radix_boxed);
            dec_ref(digits_boxed.ptr());
        }
        let value = ParseValue(tuple_ptr);

        let rest = start_input.advance(end);
        let span = start_input.span_to(&rest);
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

extern "C" fn before_reml_std_parse_int_v1(_radix: i64) -> *mut reml_parse_parser_t {
    let radix = _radix;
    if !(2..=36).contains(&radix) {
        return parser_into_ptr(combinator::fail(format!(
            "int: 基数は 2..=36 の範囲である必要があります (actual={radix})"
        )));
    }
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let mut end = 0usize;
        for (idx, ch) in start_input.remaining().char_indices() {
            let ok = if radix == 10 {
                ch.is_ascii_digit()
            } else {
                ch.is_digit(radix as u32)
            };
            if ok {
                end = idx + ch.len_utf8();
            } else {
                break;
            }
        }
        if end == 0 {
            return Reply::Err {
                error: ParseError::new("int: 1 文字以上の数字が必要です", start_input.position()),
                consumed: false,
                committed: false,
            };
        }
        let token = &start_input.remaining()[..end];
        let boxed = box_string_from_str(token);
        let rest = start_input.advance(end);
        let span = start_input.span_to(&rest);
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

fn observe(
    parser: *mut reml_parse_parser_t,
    input: &str,
    config: RunConfig,
    offset: usize,
) -> String {
    let parser = parser_from_ptr(parser).unwrap();
    let mut state = ParseState::new(input, config);
    state.set_input(state.input().advance(offset));
    match parser.parse(&mut state) {
        Reply::Ok {
            value,
            span,
            consumed,
            committed,
            rest,
        } => {
            let shown = if unsafe { super::super::reml_get_type_tag(value.ptr()) }
                == super::super::REML_TAG_TUPLE
            {
                let radix = unsafe { reml_unbox_i64(reml_tuple_get(value.ptr(), 0)) };
                let digits = string_from_value(unsafe { reml_tuple_get(value.ptr(), 1) }).unwrap();
                format!("tuple:{radix}:{digits}")
            } else {
                format!("text:{}", string_from_value(value.ptr()).unwrap())
            };
            let shown = format!(
                "ok:{shown}:{span:?}:{consumed}:{committed}:{:?}:{:?}:{:?}",
                rest.position(),
                state.input().position(),
                rest.remaining()
            );
            unsafe { dec_ref(value.ptr()) };
            shown
        }
        Reply::Err {
            error,
            consumed,
            committed,
        } => format!(
            "err:{error:?}:{consumed}:{committed}:{:?}:{:?}",
            state.input().position(),
            state.input().remaining()
        ),
    }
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

#[test]
fn integer_parsers_match_legacy_radices_prefixes_separators_utf8_and_rejection() {
    let inputs = [
        "", "0", "123x", "+123", "-123", "_1", "1_0", "1_", "1__0", "0x", "0XabCD", "0x_FF",
        "0xAB_CD", "0xG", "0x19", "0b2", "0b102", "0B10_01", "0o8", "0O77", "09", "１２", "١٢",
        "1あ", "abcZ", "zZ!", " \t1",
    ];
    let mut pairs = vec![
        (before_reml_std_parse_int10_v1(), reml_std_parse_int10_v1()),
        (
            before_reml_std_parse_int_auto_v1(),
            reml_std_parse_int_auto_v1(),
        ),
    ];
    for radix in [i64::MIN, -1, 0, 1, 2, 3, 8, 10, 16, 35, 36, 37, i64::MAX] {
        pairs.push((
            before_reml_std_parse_int_v1(radix),
            reml_std_parse_int_v1(radix),
        ));
    }
    for (before, current) in pairs {
        for mode in 0..4 {
            for input in inputs {
                assert_eq!(
                    observe(before, input, config(mode), 0),
                    observe(current, input, config(mode), 0),
                    "mode={mode},input={input:?}"
                );
                let shifted = format!("あ{input}");
                assert_eq!(
                    observe(before, &shifted, config(mode), 3),
                    observe(current, &shifted, config(mode), 3)
                );
            }
        }
        reml_parse_parser_release(before);
        reml_parse_parser_release(current);
    }
}

#[test]
fn long_integer_token_and_tuple_children_match_legacy_ownership() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let input = "9".repeat(65536);
            for (before, current) in [
                (before_reml_std_parse_int10_v1(), reml_std_parse_int10_v1()),
                (
                    before_reml_std_parse_int_auto_v1(),
                    reml_std_parse_int_auto_v1(),
                ),
                (before_reml_std_parse_int_v1(10), reml_std_parse_int_v1(10)),
            ] {
                assert_eq!(
                    observe(before, &input, RunConfig::default(), 0),
                    observe(current, &input, RunConfig::default(), 0)
                );
                reml_parse_parser_release(before);
                reml_parse_parser_release(current);
            }
        })
        .unwrap()
        .join()
        .unwrap();
    for create in [
        before_reml_std_parse_int_auto_v1 as extern "C" fn() -> *mut reml_parse_parser_t,
        reml_std_parse_int_auto_v1,
    ] {
        let input = String::from("0xAB_CD!");
        let pointer = create();
        let parser = parser_from_ptr(pointer).unwrap();
        let mut state = ParseState::new(&input, RunConfig::default());
        let Reply::Ok { value, .. } = parser.parse(&mut state) else {
            panic!("owned tuple が必要です")
        };
        let digits = unsafe { reml_tuple_get(value.ptr(), 1) };
        unsafe { super::super::inc_ref(digits) };
        drop(state);
        drop(input);
        drop(parser);
        reml_parse_parser_release(pointer);
        unsafe { dec_ref(value.ptr()) };
        assert_eq!(string_from_value(digits), Some("AB_CD".into()));
        unsafe { dec_ref(digits) };
    }
}

#[test]
fn integer_parser_timing_comparison_preserves_owned_results_across_three_entries() {
    use std::{hint::black_box, time::Instant};
    for (face, before, current, input) in [
        (
            0,
            before_reml_std_parse_int10_v1(),
            reml_std_parse_int10_v1(),
            "123456x",
        ),
        (
            1,
            before_reml_std_parse_int_auto_v1(),
            reml_std_parse_int_auto_v1(),
            "0xAB_CDx",
        ),
        (
            2,
            before_reml_std_parse_int_v1(16),
            reml_std_parse_int_v1(16),
            "AbCdEf!",
        ),
    ] {
        let parsers = [
            parser_from_ptr(before).unwrap(),
            parser_from_ptr(current).unwrap(),
        ];
        for round in 0..5 {
            let mut times = [0u128; 2];
            let mut bytes = [0usize; 2];
            for index in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..2000 {
                    let mut state = ParseState::new(input, RunConfig::default());
                    let Reply::Ok { value, .. } = parsers[index].parse(&mut state) else {
                        panic!("固定の整数成功値が必要です")
                    };
                    black_box(value);
                    bytes[index] += state.input().byte_offset();
                    unsafe { dec_ref(value.ptr()) };
                }
                times[index] = start.elapsed().as_nanos();
            }
            assert_eq!(bytes[0], bytes[1]);
            println!(
                "CMR_INTEGER_PERF face={face} round={round} before_ns={} current_ns={} bytes={}",
                times[0], times[1], bytes[0]
            );
        }
        drop(parsers);
        reml_parse_parser_release(before);
        reml_parse_parser_release(current);
    }
}
