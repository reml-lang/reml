//! Compares state, configuration, rejection, and shared plans with the original whitespace and line-ending parsers.
use super::super::{parser_from_ptr, reml_parse_parser_release};
use super::*;
use crate::run_config::RunConfig;
extern "C" fn before_reml_parse_space() -> *mut reml_parse_parser_t {
    parser_into_ptr_with_plan(
        before_one_or_more_space_parser("space"),
        primitive_runtime_plan(PlanNode::Whitespace {
            class: WhitespaceClass::Any,
            min: 1,
        }),
    )
}
extern "C" fn before_reml_std_parse_whitespace_v1() -> *mut reml_parse_parser_t {
    parser_into_ptr_with_plan(
        before_one_or_more_space_parser("whitespace"),
        primitive_runtime_plan(PlanNode::Whitespace {
            class: WhitespaceClass::Any,
            min: 1,
        }),
    )
}
fn before_one_or_more_space_parser(label: &'static str) -> Parser<ParseValue> {
    Parser::new(move |state| {
        let start_input = state.input().clone();
        let space = combinator::space();
        match space.parse(state) {
            Reply::Ok {
                rest,
                span,
                consumed,
                committed,
                ..
            } => {
                if !consumed {
                    state.set_input(start_input.clone());
                    return Reply::Err {
                        error: ParseError::new(
                            format!("{label}: 1 文字以上が必要です"),
                            start_input.position(),
                        ),
                        consumed: false,
                        committed: false,
                    };
                }
                Reply::Ok {
                    value: unit_value(),
                    span,
                    consumed,
                    committed,
                    rest,
                }
            }
            Reply::Err {
                error,
                consumed,
                committed,
            } => Reply::Err {
                error,
                consumed,
                committed,
            },
        }
    })
}
extern "C" fn before_reml_std_parse_spaces0_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| {
        let start = state.input().clone();
        let space = combinator::space();
        match space.parse(state) {
            Reply::Ok {
                rest,
                span,
                consumed,
                committed,
                ..
            } => Reply::Ok {
                value: unit_value(),
                span,
                consumed,
                committed,
                rest,
            },
            Reply::Err {
                error: _,
                consumed,
                committed,
            } if !consumed && !committed => Reply::Ok {
                value: unit_value(),
                span: Span::new(start.position(), start.position()),
                consumed: false,
                committed: false,
                rest: start,
            },
            Reply::Err {
                error,
                consumed,
                committed,
            } => Reply::Err {
                error,
                consumed,
                committed,
            },
        }
    });
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::Whitespace {
            class: WhitespaceClass::Any,
            min: 0,
        }),
    )
}
extern "C" fn before_reml_std_parse_hspace0_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let mut end = 0usize;
        for (idx, ch) in start_input.remaining().char_indices() {
            if ch == ' ' || ch == '\t' {
                end = idx + ch.len_utf8();
            } else {
                break;
            }
        }
        let rest = start_input.advance(end);
        let span = start_input.span_to(&rest);
        state.set_input(rest.clone());
        Reply::Ok {
            value: unit_value(),
            span,
            consumed: end > 0,
            committed: false,
            rest,
        }
    });
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::Whitespace {
            class: WhitespaceClass::Horizontal,
            min: 0,
        }),
    )
}
extern "C" fn before_reml_std_parse_hspace1_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let mut end = 0usize;
        for (idx, ch) in start_input.remaining().char_indices() {
            if ch == ' ' || ch == '\t' {
                end = idx + ch.len_utf8();
            } else {
                break;
            }
        }
        if end == 0 {
            return Reply::Err {
                error: ParseError::new("hspace1: 1 文字以上が必要です", start_input.position()),
                consumed: false,
                committed: false,
            };
        }
        let rest = start_input.advance(end);
        let span = start_input.span_to(&rest);
        state.set_input(rest.clone());
        Reply::Ok {
            value: unit_value(),
            span,
            consumed: true,
            committed: false,
            rest,
        }
    });
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::Whitespace {
            class: WhitespaceClass::Horizontal,
            min: 1,
        }),
    )
}
extern "C" fn before_reml_std_parse_vspace0_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let remaining = start_input.remaining();
        let mut idx = 0usize;
        while idx < remaining.len() {
            let rest = &remaining[idx..];
            if rest.starts_with("\r\n") {
                idx += 2;
                continue;
            }
            if rest.starts_with('\n') || rest.starts_with('\r') {
                idx += 1;
                continue;
            }
            break;
        }
        let rest = start_input.advance(idx);
        let span = start_input.span_to(&rest);
        state.set_input(rest.clone());
        Reply::Ok {
            value: unit_value(),
            span,
            consumed: idx > 0,
            committed: false,
            rest,
        }
    });
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::Whitespace {
            class: WhitespaceClass::Vertical,
            min: 0,
        }),
    )
}
extern "C" fn before_reml_std_parse_line_ending_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let remaining = start_input.remaining();
        let rest = if remaining.starts_with("\r\n") {
            start_input.advance(2)
        } else if remaining.starts_with('\n') {
            start_input.advance(1)
        } else {
            return Reply::Err {
                error: ParseError::new("lineEnding: 改行がありません", start_input.position()),
                consumed: false,
                committed: false,
            };
        };
        let span = start_input.span_to(&rest);
        state.set_input(rest.clone());
        Reply::Ok {
            value: unit_value(),
            span,
            consumed: true,
            committed: false,
            rest,
        }
    });
    parser_into_ptr_with_plan(parser, primitive_runtime_plan(PlanNode::LineEnding))
}

fn config(ascii: bool, mode: usize) -> RunConfig {
    let mut cfg = RunConfig {
        packrat: mode & 1 != 0,
        ..RunConfig::default()
    };
    cfg.extensions.insert(
        "lex".into(),
        serde_json::json!({"profile":if ascii {"ascii-compat"} else {"unicode"}})
            .as_object()
            .unwrap()
            .clone(),
    );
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
fn pairs() -> Vec<(*mut reml_parse_parser_t, *mut reml_parse_parser_t)> {
    vec![
        (before_reml_parse_space(), reml_parse_space()),
        (
            before_reml_std_parse_whitespace_v1(),
            reml_std_parse_whitespace_v1(),
        ),
        (
            before_reml_std_parse_spaces0_v1(),
            reml_std_parse_spaces0_v1(),
        ),
        (
            before_reml_std_parse_hspace0_v1(),
            reml_std_parse_hspace0_v1(),
        ),
        (
            before_reml_std_parse_hspace1_v1(),
            reml_std_parse_hspace1_v1(),
        ),
        (
            before_reml_std_parse_vspace0_v1(),
            reml_std_parse_vspace0_v1(),
        ),
        (
            before_reml_std_parse_line_ending_v1(),
            reml_std_parse_line_ending_v1(),
        ),
    ]
}
fn observe(pointer: *mut reml_parse_parser_t, text: &str, offset: usize, cfg: RunConfig) -> String {
    let parser = parser_from_ptr(pointer).unwrap();
    let mut state = ParseState::new(text, cfg);
    let initial = state.input().advance(offset);
    state.set_input(initial);
    let reply = parser.parse(&mut state);
    let shown = match reply {
        Reply::Ok {
            value,
            span,
            rest,
            consumed,
            committed,
        } => {
            assert_eq!(value.ptr(), unit_value().ptr());
            format!("ok:{span:?}:{:?}:{consumed}:{committed}", rest.position())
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
fn whitespace_preserves_legacy_unicode_ascii_horizontal_crlf_minimum_and_budget_state() {
    for (old, new) in pairs() {
        for ascii in [false, true] {
            for mode in 0..4 {
                for input in [
                    "",
                    "x",
                    " ",
                    " \t x",
                    "\n",
                    "\r",
                    "\r\n",
                    "\n\r\r\n\tx",
                    "\u{00a0}x",
                    "\u{2003}x",
                    "　x",
                    "\u{000b}\u{000c}x",
                    "あ \t\r\nx",
                    "😀\n x",
                ] {
                    for offset in input
                        .char_indices()
                        .map(|(i, _)| i)
                        .chain(std::iter::once(input.len()))
                    {
                        assert_eq!(
                            observe(old, input, offset, config(ascii, mode)),
                            observe(new, input, offset, config(ascii, mode)),
                            "input={input:?},offset={offset},ascii={ascii},mode={mode}"
                        );
                    }
                }
            }
        }
        reml_parse_parser_release(old);
        reml_parse_parser_release(new);
    }
}
#[test]
fn long_whitespace_scan_and_nonconsuming_rejection_match_legacy_on_small_stack() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let long = " \t\r\n\u{2003}".repeat(16384) + "あ";
            for (old, new) in pairs() {
                assert_eq!(
                    observe(old, &long, 0, RunConfig::default()),
                    observe(new, &long, 0, RunConfig::default())
                );
                reml_parse_parser_release(old);
                reml_parse_parser_release(new);
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
#[test]
fn whitespace_timing_comparison_preserves_legacy_plan_kinds() {
    use std::{hint::black_box, time::Instant};
    for (face, (old, new)) in pairs().into_iter().enumerate() {
        let before = super::super::runtime_plan_from_ptr(old).unwrap();
        let current = super::super::runtime_plan_from_ptr(new).unwrap();
        assert_eq!(
            format!("{:?}", before.plan()),
            format!("{:?}", current.plan())
        );
        let parsers = [parser_from_ptr(old).unwrap(), parser_from_ptr(new).unwrap()];
        let text = if face == 6 { "\r\nx" } else { " \t\r\nx" };
        for round in 0..5 {
            let mut elapsed = [0u128; 2];
            let mut success = [0usize; 2];
            for index in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..2000 {
                    let mut state = ParseState::new(black_box(text), RunConfig::default());
                    if let Reply::Ok { value, .. } = parsers[index].parse(&mut state) {
                        assert_eq!(value.ptr(), unit_value().ptr());
                        success[index] += 1;
                    }
                }
                elapsed[index] = start.elapsed().as_nanos();
            }
            assert_eq!(success[0], success[1]);
            println!(
                "CMR_SPACE_PERF face={face} round={round} before_ns={} current_ns={} successes={}",
                elapsed[0], elapsed[1], success[0]
            );
        }
        drop(parsers);
        reml_parse_parser_release(old);
        reml_parse_parser_release(new);
    }
}

#[test]
fn whitespace_wrapper_matches_legacy_five_budgets_and_zero_width_restoration() {
    for (old, new) in pairs() {
        for key in [
            "max_depth",
            "max_ast_nodes",
            "max_input_bytes",
            "max_backtracks",
            "max_memo_entries",
        ] {
            for budget in [0, 1, 2, 8] {
                for text in ["", "x", " \t\r\nx", "　x", "\r\n x"] {
                    let mut cfg = RunConfig::default();
                    let mut limits = serde_json::Map::new();
                    limits.insert(key.into(), serde_json::json!(budget));
                    cfg.extensions.insert("limits".into(), limits);
                    assert_eq!(
                        observe(old, text, 0, cfg.clone()),
                        observe(new, text, 0, cfg),
                        "key={key},budget={budget},text={text:?}"
                    );
                }
            }
        }
        reml_parse_parser_release(old);
        reml_parse_parser_release(new);
    }
}
