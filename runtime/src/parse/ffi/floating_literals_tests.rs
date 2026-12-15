//! Compares float token scanning, diagnostics, consumption, and owned values with the original callback.
use super::super::{dec_ref, parser_from_ptr, reml_parse_parser_release, string_from_value};
use super::*;
use crate::run_config::RunConfig;
extern "C" fn before_reml_std_parse_float_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let remaining = start_input.remaining();
        let mut idx = if remaining.starts_with(['+', '-']) {
            1
        } else {
            0
        };
        let integer_start = idx;
        let mut saw_digit = false;
        for (pos, ch) in remaining[idx..].char_indices() {
            if ch.is_ascii_digit() {
                saw_digit = true;
                idx = integer_start + pos + ch.len_utf8();
            } else {
                break;
            }
        }
        if !saw_digit || !remaining[idx..].starts_with('.') {
            return Reply::Err {
                error: ParseError::new("float: 整数部が必要です", start_input.position()),
                consumed: false,
                committed: false,
            };
        }
        idx += 1;
        let mut frac_end = idx;
        for (pos, ch) in remaining[idx..].char_indices() {
            if ch.is_ascii_digit() {
                frac_end = idx + pos + ch.len_utf8();
            } else {
                break;
            }
        }
        if frac_end == idx {
            return Reply::Err {
                error: ParseError::new("float: 小数部が必要です", start_input.position()),
                consumed: false,
                committed: false,
            };
        }
        idx = frac_end;
        if remaining[idx..].starts_with(['e', 'E']) {
            let exponent_start = idx;
            idx += 1;
            if remaining[idx..].starts_with(['+', '-']) {
                idx += 1;
            }
            let digits_start = idx;
            for (pos, ch) in remaining[idx..].char_indices() {
                if ch.is_ascii_digit() {
                    idx = digits_start + pos + ch.len_utf8();
                } else {
                    break;
                }
            }
            if idx == digits_start {
                return Reply::Err {
                    error: ParseError::new("float: 指数部に数字が必要です", start_input.position()),
                    consumed: exponent_start > 0,
                    committed: false,
                };
            }
        }
        let token = &remaining[..idx];
        let boxed = box_string_from_str(token);
        let rest = start_input.advance(idx);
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
            let text = string_from_value(value.ptr()).unwrap();
            let shown = format!(
                "ok:{text}:{span:?}:{consumed}:{committed}:{:?}:{:?}:{:?}",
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
fn float_sign_parts_utf8_and_exponent_rejection_match_legacy() {
    let before = before_reml_std_parse_float_v1();
    let current = reml_std_parse_float_v1();
    let inputs = [
        "",
        "+",
        "-",
        ".",
        "1",
        "1.",
        ".1",
        "+.1",
        "-1.2",
        "+12.34",
        "001.02",
        "1.0e",
        "1.0E+",
        "1.0e-",
        "1.0e+2",
        "1.0E-2x",
        "1.0e2.3",
        "1.0 e2",
        "1_0.0",
        "1.0_2",
        "1.0.2",
        "１.２",
        "١.٢",
        "1.あ",
        "1.2あ",
        "1.2eあ",
        "1.2e+٣",
        "NaN",
        "inf",
        "Infinity",
        " 1.0",
        "1.0e99999999999999999999999",
    ];
    for mode in 0..4 {
        for input in inputs {
            assert_eq!(
                observe(before, input, config(mode), 0),
                observe(current, input, config(mode), 0),
                "mode={mode},input={input:?}"
            );
            let shifted = format!("あ\r\n{input}");
            assert_eq!(
                observe(before, &shifted, config(mode), 5),
                observe(current, &shifted, config(mode), 5)
            );
        }
    }
    // Preserve the reported consumption on exponent rejection without advancing the state's input offset.
    let parser = parser_from_ptr(current).unwrap();
    let mut state = ParseState::new("1.0e+", RunConfig::default());
    let Reply::Err {
        consumed,
        committed,
        ..
    } = parser.parse(&mut state)
    else {
        panic!("指数拒否が必要です")
    };
    assert!(consumed);
    assert!(!committed);
    assert_eq!(state.input().byte_offset(), 0);
    drop(parser);
    reml_parse_parser_release(before);
    reml_parse_parser_release(current);
}

#[test]
fn long_fraction_and_owned_token_match_legacy_after_parser_and_input_drop() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let input = format!(
                "+{}.{}e-{}x",
                "1".repeat(65536),
                "2".repeat(65536),
                "3".repeat(65536)
            );
            let before = before_reml_std_parse_float_v1();
            let current = reml_std_parse_float_v1();
            assert_eq!(
                observe(before, &input, RunConfig::default(), 0),
                observe(current, &input, RunConfig::default(), 0)
            );
            reml_parse_parser_release(before);
            reml_parse_parser_release(current);
        })
        .unwrap()
        .join()
        .unwrap();
    for create in [
        before_reml_std_parse_float_v1 as extern "C" fn() -> *mut reml_parse_parser_t,
        reml_std_parse_float_v1,
    ] {
        let input = String::from("-12.34e+567!");
        let pointer = create();
        let parser = parser_from_ptr(pointer).unwrap();
        let mut state = ParseState::new(&input, RunConfig::default());
        let Reply::Ok { value, .. } = parser.parse(&mut state) else {
            panic!("owned 字句が必要です")
        };
        drop(state);
        drop(input);
        drop(parser);
        reml_parse_parser_release(pointer);
        assert_eq!(string_from_value(value.ptr()), Some("-12.34e+567".into()));
        unsafe { dec_ref(value.ptr()) };
    }
}

#[test]
fn float_token_timing_comparison_preserves_owned_results() {
    use std::{hint::black_box, time::Instant};
    let before = before_reml_std_parse_float_v1();
    let current = reml_std_parse_float_v1();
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
                let mut state = ParseState::new("-1234.5678e+90x", RunConfig::default());
                let Reply::Ok { value, .. } = parsers[index].parse(&mut state) else {
                    panic!("固定の小数字句が必要です")
                };
                black_box(value);
                bytes[index] += state.input().byte_offset();
                unsafe { dec_ref(value.ptr()) };
            }
            times[index] = start.elapsed().as_nanos();
        }
        assert_eq!(bytes[0], bytes[1]);
        println!(
            "CMR_FLOAT_PERF round={round} before_ns={} current_ns={} bytes={}",
            times[0], times[1], bytes[0]
        );
    }
    drop(parsers);
    reml_parse_parser_release(before);
    reml_parse_parser_release(current);
}
