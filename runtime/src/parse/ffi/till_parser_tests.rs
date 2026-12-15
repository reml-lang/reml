//! Compares input restoration, commit, and owned tokens with the original terminator scanning callback.
use super::super::{dec_ref, reml_parse_parser_release, string_from_value, unit_value};
use super::*;
use crate::run_config::RunConfig;
extern "C" fn before_reml_std_parse_till_v1(
    _end: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_end);
    let end = match parser_from_ptr(_end) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let end_lookahead = end.lookahead();
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let mut current_input = start_input.clone();
        let mut consumed_any = false;

        loop {
            state.set_input(current_input.clone());
            match end_lookahead.parse(state) {
                Reply::Ok { .. } => {
                    let span = start_input.span_to(&current_input);
                    let token = &start_input.remaining()
                        [..current_input.byte_offset() - start_input.byte_offset()];
                    return Reply::Ok {
                        value: box_string_from_str(token),
                        span,
                        consumed: consumed_any,
                        committed: false,
                        rest: current_input,
                    };
                }
                Reply::Err {
                    committed, error, ..
                } => {
                    if committed {
                        state.set_input(start_input.clone());
                        return Reply::Err {
                            error,
                            consumed: false,
                            committed: true,
                        };
                    }
                }
            }

            if current_input.is_empty() {
                state.set_input(start_input);
                return Reply::Err {
                    error: ParseError::new("till: 終端が見つかりません", current_input.position()),
                    consumed: consumed_any,
                    committed: false,
                };
            }

            let mut iter = current_input.remaining().char_indices();
            let Some((_, ch)) = iter.next() else {
                state.set_input(start_input);
                return Reply::Err {
                    error: ParseError::new("till: 終端が見つかりません", current_input.position()),
                    consumed: consumed_any,
                    committed: false,
                };
            };
            current_input = current_input.advance(ch.len_utf8());
            consumed_any = true;
        }
    });
    match shared {
        Some(plan) => parser_into_ptr_with_plan(
            parser,
            unary_runtime_plan(plan, |end| PlanNode::Till { end }),
        ),
        None => parser_into_ptr(parser),
    }
}
type Trace = std::sync::Arc<std::sync::Mutex<Vec<usize>>>;
fn pair(
    end_text: &str,
    committed: bool,
    shared: bool,
    record: bool,
) -> ([*mut reml_parse_parser_t; 2], [Trace; 2]) {
    let traces: [Trace; 2] = std::array::from_fn(|_| Default::default());
    let pointers = std::array::from_fn(|index| {
        let text = end_text.to_owned();
        let trace = traces[index].clone();
        let end = Parser::new(move |state| {
            let start = state.input().clone();
            if record {
                trace.lock().unwrap().push(start.byte_offset());
            }
            // Modify the input on failure as well to verify restoration by lookahead and till.
            let rest = start.advance(start.remaining().chars().next().map_or(0, char::len_utf8));
            state.set_input(rest.clone());
            if start.remaining().starts_with(&text) {
                Reply::Ok {
                    value: unit_value(),
                    span: start.span_to(&rest),
                    consumed: true,
                    committed: true,
                    rest,
                }
            } else {
                Reply::Err {
                    error: ParseError::new("終端拒否", start.position())
                        .with_expected_tokens([text.clone()]),
                    consumed: true,
                    committed,
                }
            }
        });
        let end = if shared {
            parser_into_ptr_with_plan(
                end,
                super::super::primitive_runtime_plan(PlanNode::Literal {
                    text: end_text.to_owned(),
                }),
            )
        } else {
            parser_into_ptr(end)
        };
        let result = if index == 0 {
            before_reml_std_parse_till_v1(end)
        } else {
            reml_std_parse_till_v1(end)
        };
        reml_parse_parser_release(end);
        result
    });
    (pointers, traces)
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
    if mode & 4 != 0 {
        cfg.extensions.insert(
            "limits".into(),
            serde_json::json!({"max_backtracks":0,"max_memo_entries":0,"max_ast_nodes":0})
                .as_object()
                .unwrap()
                .clone(),
        );
    }
    cfg
}
fn observe(pointer: *mut reml_parse_parser_t, text: &str, offset: usize, cfg: RunConfig) -> String {
    let parser = parser_from_ptr(pointer).unwrap();
    let mut state = ParseState::new(text, cfg);
    state.set_input(state.input().advance(offset));
    let shown = match parser.parse(&mut state) {
        Reply::Ok {
            value,
            rest,
            span,
            consumed,
            committed,
        } => {
            let text = string_from_value(value.ptr()).unwrap();
            unsafe { dec_ref(value.ptr()) };
            format!(
                "ok:{text:?}:{span:?}:{:?}:{consumed}:{committed}",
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
fn till_lookahead_matches_legacy_call_order_utf8_commit_and_restoration() {
    assert!(before_reml_std_parse_till_v1(std::ptr::null_mut()).is_null());
    assert!(reml_std_parse_till_v1(std::ptr::null_mut()).is_null());
    for end in ["", "x", "あ", "\r\n", "😀", "\0"] {
        for committed in [false, true] {
            for shared in [false, true] {
                let (pointers, traces) = pair(end, committed, shared, true);
                let plans = pointers.map(runtime_plan_from_ptr);
                assert_eq!(plans[0].is_some(), shared);
                assert_eq!(
                    format!("{:?}", plans[0].as_ref().map(|p| p.plan())),
                    format!("{:?}", plans[1].as_ref().map(|p| p.plan()))
                );
                for mode in 0..8 {
                    for text in [
                        "",
                        "x",
                        "abcxZ",
                        "あいx",
                        "😀あ",
                        "\r\nあx",
                        "\0x",
                        "e\u{301}x",
                        "\u{10ffff}x",
                    ] {
                        for offset in text
                            .char_indices()
                            .map(|(i, _)| i)
                            .chain(std::iter::once(text.len()))
                        {
                            for trace in &traces {
                                trace.lock().unwrap().clear();
                            }
                            assert_eq!(observe(pointers[0],text,offset,config(mode)),observe(pointers[1],text,offset,config(mode)),"end={end:?},commit={committed},shared={shared},mode={mode},text={text:?},offset={offset}");
                            assert_eq!(*traces[0].lock().unwrap(), *traces[1].lock().unwrap());
                        }
                    }
                }
                for p in pointers {
                    reml_parse_parser_release(p);
                }
            }
        }
    }
}
#[test]
fn till_preserves_nonconsuming_terminator_missing_input_flags_and_commit() {
    for (committed, input, expected_prefix, expected_calls) in [
        (false, "あxZ", "ok:\"あ\"", vec![0, 3]),
        (false, "あ", "err:", vec![0, 3]),
        (true, "あx", "err:", vec![0]),
        (false, "x", "ok:\"\"", vec![0]),
    ] {
        let (pointers, traces) = pair("x", committed, false, true);
        for (i, p) in pointers.into_iter().enumerate() {
            let shown = observe(p, input, 0, RunConfig::default());
            assert!(shown.starts_with(expected_prefix), "{shown}");
            assert_eq!(*traces[i].lock().unwrap(), expected_calls);
            let parser = parser_from_ptr(p).unwrap();
            let mut state = ParseState::new(input, RunConfig::default());
            match parser.parse(&mut state) {
                Reply::Ok {
                    value,
                    rest,
                    consumed,
                    committed,
                    ..
                } => {
                    assert!(!committed);
                    assert_eq!(consumed, input.starts_with('あ'));
                    assert_eq!(
                        rest.remaining(),
                        if input.starts_with('あ') { "xZ" } else { "x" }
                    );
                    assert_eq!(state.input().remaining(), rest.remaining());
                    unsafe { dec_ref(value.ptr()) };
                }
                Reply::Err {
                    consumed,
                    committed: actual,
                    ..
                } => {
                    assert_eq!(actual, committed);
                    assert_eq!(consumed, !committed);
                    assert_eq!(state.input().remaining(), input);
                }
            }
            reml_parse_parser_release(p);
        }
    }
}
#[test]
fn long_till_scan_owns_token_after_input_and_parser_drop_on_small_stack() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let input = "あ".repeat(65536) + "x";
            let (pointers, _) = pair("x", false, false, false);
            for p in pointers {
                let parser = parser_from_ptr(p).unwrap();
                reml_parse_parser_release(p);
                let mut state = ParseState::new(&input, RunConfig::default());
                let Reply::Ok {
                    value,
                    rest,
                    consumed,
                    committed,
                    ..
                } = parser.parse(&mut state)
                else {
                    panic!("終端成功必要")
                };
                assert!(consumed);
                assert!(!committed);
                assert_eq!(rest.remaining(), "x");
                drop(rest);
                drop(state);
                drop(parser);
                assert_eq!(string_from_value(value.ptr()).unwrap(), "あ".repeat(65536));
                unsafe { dec_ref(value.ptr()) };
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
#[test]
fn till_timing_comparison_preserves_legacy_tokens_and_consumption() {
    use std::{hint::black_box, time::Instant};
    for end in ["x", "あ", ""] {
        let (pointers, _) = pair(end, false, false, false);
        let parsers = pointers.map(|p| parser_from_ptr(p).unwrap());
        for round in 0..5 {
            let mut elapsed = [0u128; 2];
            let mut widths = [0usize; 2];
            for i in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..2000 {
                    let mut state = ParseState::new(black_box("abcあx"), RunConfig::default());
                    if let Reply::Ok { value, rest, .. } = parsers[i].parse(&mut state) {
                        widths[i] += rest.byte_offset();
                        unsafe { dec_ref(value.ptr()) };
                    }
                }
                elapsed[i] = start.elapsed().as_nanos();
            }
            assert_eq!(widths[0], widths[1]);
            println!(
                "CMR_TILL_PERF end={end:?} round={round} before_ns={} current_ns={} widths={}",
                elapsed[0], elapsed[1], widths[0]
            );
        }
        drop(parsers);
        for p in pointers {
            reml_parse_parser_release(p);
        }
    }
}
