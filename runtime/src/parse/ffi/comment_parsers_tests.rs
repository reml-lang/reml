//! Compares prefixes, nesting depth, offsets, rejection flags, and owned captures with the original comment parsers.
use super::super::{parser_from_ptr, reml_parse_parser_release};
use super::*;
use crate::run_config::RunConfig;
extern "C" fn before_reml_std_parse_comment_line_v1(
    _prefix: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let prefix = string_from_ptr(_prefix);
    if prefix.is_empty() {
        return std::ptr::null_mut();
    }
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let remaining = start_input.remaining();
        if !remaining.starts_with(&prefix) {
            return Reply::Err {
                error: ParseError::new("commentLine: 接頭辞が一致しません", start_input.position()),
                consumed: false,
                committed: false,
            };
        }
        let mut idx = prefix.len();
        let bytes = remaining.as_bytes();
        while idx < bytes.len() {
            let b = bytes[idx];
            if b == b'\n' {
                idx += 1;
                break;
            }
            if b == b'\r' {
                if idx + 1 < bytes.len() && bytes[idx + 1] == b'\n' {
                    idx += 2;
                } else {
                    idx += 1;
                }
                break;
            }
            idx += 1;
        }
        let rest = start_input.advance(idx);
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
    parser_into_ptr(parser)
}
extern "C" fn before_reml_std_parse_comment_block_v1(
    _start: *const reml_string_t,
    _end: *const reml_string_t,
    _nested: bool,
) -> *mut reml_parse_parser_t {
    let start = string_from_ptr(_start);
    let end = string_from_ptr(_end);
    if start.is_empty() || end.is_empty() {
        return std::ptr::null_mut();
    }
    let shared = _nested.then(|| {
        primitive_runtime_plan(PlanNode::NestedDelimited {
            open: start.clone(),
            close: end.clone(),
        })
    });
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let remaining = start_input.remaining();
        if !remaining.starts_with(&start) {
            return Reply::Err {
                error: ParseError::new(
                    "commentBlock: 開始トークンがありません",
                    start_input.position(),
                ),
                consumed: false,
                committed: false,
            };
        }
        let mut idx = start.len();
        let mut depth = 1usize;
        while idx < remaining.len() {
            let rest = &remaining[idx..];
            if _nested && rest.starts_with(&start) {
                depth += 1;
                idx += start.len();
                continue;
            }
            if rest.starts_with(&end) {
                depth = depth.saturating_sub(1);
                idx += end.len();
                if depth == 0 {
                    break;
                }
                continue;
            }
            let ch = rest.chars().next().unwrap();
            idx += ch.len_utf8();
        }
        if depth != 0 {
            return Reply::Err {
                error: ParseError::new(
                    "commentBlock: 終端が見つかりません",
                    start_input.position(),
                ),
                consumed: true,
                committed: false,
            };
        }
        let rest = start_input.advance(idx);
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
    match shared {
        Some(plan) => parser_into_ptr_with_plan(parser, plan),
        None => parser_into_ptr(parser),
    }
}

fn string_arg(text: &str) -> reml_string_t {
    reml_string_t {
        data: text.as_ptr().cast(),
        length: text.len() as i64,
    }
}
fn line_pair(prefix: &str) -> (*mut reml_parse_parser_t, *mut reml_parse_parser_t) {
    // Parse after the caller's string lifetime ends to verify the constructor owns its capture.
    let prefix = prefix.to_owned();
    (
        before_reml_std_parse_comment_line_v1(&string_arg(&prefix)),
        reml_std_parse_comment_line_v1(&string_arg(&prefix)),
    )
}
fn block_pair(
    open: &str,
    close: &str,
    nested: bool,
) -> (*mut reml_parse_parser_t, *mut reml_parse_parser_t) {
    let open = open.to_owned();
    let close = close.to_owned();
    (
        before_reml_std_parse_comment_block_v1(&string_arg(&open), &string_arg(&close), nested),
        reml_std_parse_comment_block_v1(&string_arg(&open), &string_arg(&close), nested),
    )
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
fn observe(
    pointer: *mut reml_parse_parser_t,
    input: &str,
    offset: usize,
    cfg: RunConfig,
) -> String {
    if pointer.is_null() {
        return "null".into();
    }
    let parser = parser_from_ptr(pointer).unwrap();
    let mut state = ParseState::new(input, cfg);
    let start = state.input().advance(offset);
    state.set_input(start);
    let shown = match parser.parse(&mut state) {
        Reply::Ok {
            value,
            rest,
            span,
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
fn compare_pair(old: *mut reml_parse_parser_t, new: *mut reml_parse_parser_t) {
    for mode in 0..4 {
        for input in [
            "",
            "x",
            "//",
            "//あ😀",
            "//x\ny",
            "//x\ry",
            "//x\r\ny",
            "/*x*/y",
            "/*あ/*😀*/文*/y",
            "/*x",
            "/*",
            "あxいy",
            "ああい文い",
            "abxab",
            "axab",
            "aaa",
            "//😀\r\n文",
        ] {
            for offset in input
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(input.len()))
            {
                assert_eq!(
                    observe(old, input, offset, config(mode)),
                    observe(new, input, offset, config(mode)),
                    "input={input:?},offset={offset},mode={mode}"
                );
            }
        }
    }
    reml_parse_parser_release(old);
    reml_parse_parser_release(new);
}
#[test]
fn comments_match_legacy_prefixes_line_endings_nesting_and_invalid_inputs() {
    for prefix in ["", "//", "あ", "😀", "a"] {
        let (old, new) = line_pair(prefix);
        compare_pair(old, new);
    }
    for (open, close) in [
        ("", "*/"),
        ("/*", ""),
        ("/*", "*/"),
        ("あ", "い"),
        ("😀", "文"),
        ("a", "a"),
        ("a", "ab"),
        ("ab", "a"),
    ] {
        for nested in [false, true] {
            let (old, new) = block_pair(open, close, nested);
            compare_pair(old, new);
        }
    }
    compare_pair(
        before_reml_std_parse_comment_line_v1(std::ptr::null()),
        reml_std_parse_comment_line_v1(std::ptr::null()),
    );
}
#[test]
fn unterminated_comments_consume_without_commit_and_deep_nesting_matches_on_small_stack() {
    let (old, new) = block_pair("/*", "*/", true);
    for pointer in [old, new] {
        let parser = parser_from_ptr(pointer).unwrap();
        let mut state = ParseState::new("/*あ", RunConfig::default());
        assert!(matches!(
            parser.parse(&mut state),
            Reply::Err {
                consumed: true,
                committed: false,
                ..
            }
        ));
        assert_eq!(state.input().position().byte, 0);
        assert_eq!(state.input().remaining(), "/*あ");
    }
    reml_parse_parser_release(old);
    reml_parse_parser_release(new);
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let deep = "/*".repeat(4096) + "あ" + &"*/".repeat(4096) + "x";
            let line = "//".to_owned() + &"😀".repeat(65536) + "\r\nx";
            let (old, new) = block_pair("/*", "*/", true);
            assert_eq!(
                observe(old, &deep, 0, RunConfig::default()),
                observe(new, &deep, 0, RunConfig::default())
            );
            reml_parse_parser_release(old);
            reml_parse_parser_release(new);
            let (old, new) = line_pair("//");
            assert_eq!(
                observe(old, &line, 0, RunConfig::default()),
                observe(new, &line, 0, RunConfig::default())
            );
            reml_parse_parser_release(old);
            reml_parse_parser_release(new);
        })
        .unwrap()
        .join()
        .unwrap();
}
#[test]
fn comment_timing_comparison_preserves_capture_ownership_and_shared_plans() {
    use std::{hint::black_box, time::Instant};
    let pairs = [
        line_pair("//"),
        block_pair("/*", "*/", false),
        block_pair("/*", "*/", true),
    ];
    for (face, (old, new)) in pairs.into_iter().enumerate() {
        let before = super::super::runtime_plan_from_ptr(old);
        let current = super::super::runtime_plan_from_ptr(new);
        assert_eq!(before.is_some(), current.is_some());
        if let (Some(before), Some(current)) = (before, current) {
            assert_eq!(
                format!("{:?}", before.plan()),
                format!("{:?}", current.plan())
            );
        }
        let parsers = [parser_from_ptr(old).unwrap(), parser_from_ptr(new).unwrap()];
        let text = if face == 0 {
            "//あ😀\r\nx"
        } else {
            "/*あ/*😀*/文*/x"
        };
        for round in 0..5 {
            let mut elapsed = [0u128; 2];
            let mut offsets = [0usize; 2];
            for index in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..2000 {
                    let mut state = ParseState::new(black_box(text), RunConfig::default());
                    if let Reply::Ok { value, rest, .. } = parsers[index].parse(&mut state) {
                        assert_eq!(value.ptr(), unit_value().ptr());
                        offsets[index] += rest.position().byte;
                    }
                }
                elapsed[index] = start.elapsed().as_nanos();
            }
            assert_eq!(offsets[0], offsets[1]);
            println!(
                "CMR_COMMENT_PERF face={face} round={round} before_ns={} current_ns={} offsets={}",
                elapsed[0], elapsed[1], offsets[0]
            );
        }
        drop(parsers);
        reml_parse_parser_release(old);
        reml_parse_parser_release(new);
    }
}
