//! Validates comment prefixes, scans input without changing it, and applies rejection or consumption.
use super::{
    parser_into_ptr, parser_into_ptr_with_plan, primitive_runtime_plan, reml_parse_parser_t,
    reml_string_t, string_from_ptr, unit_value, ParseValue,
};
use crate::parse::combinator::{Input, ParseError, ParseState, Parser, Reply};
use reml_parse_plan::PlanNode;

/// Consumes a line comment and returns its contents.
#[no_mangle]
pub extern "C" fn reml_std_parse_comment_line_v1(
    _prefix: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let prefix = string_from_ptr(_prefix);
    if prefix.is_empty() {
        return std::ptr::null_mut();
    }
    let parser = Parser::new(move |state| parse_line_comment(state, &prefix));
    parser_into_ptr(parser)
}

/// Consumes a block comment.
#[no_mangle]
pub extern "C" fn reml_std_parse_comment_block_v1(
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
    let parser = Parser::new(move |state| parse_block_comment(state, &start, &end, _nested));
    match shared {
        Some(plan) => parser_into_ptr_with_plan(parser, plan),
        None => parser_into_ptr(parser),
    }
}

fn parse_line_comment(state: &mut ParseState, prefix: &str) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let remaining = start_input.remaining();
    if !remaining.starts_with(prefix) {
        return Reply::Err {
            error: ParseError::new("commentLine: 接頭辞が一致しません", start_input.position()),
            consumed: false,
            committed: false,
        };
    }
    let idx = scan_line_comment_end(remaining, prefix.len());
    finish_comment(state, &start_input, idx)
}

fn scan_line_comment_end(remaining: &str, prefix_len: usize) -> usize {
    let mut idx = prefix_len;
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

    idx
}

fn finish_comment(state: &mut ParseState, start_input: &Input, idx: usize) -> Reply<ParseValue> {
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
}

fn parse_block_comment(
    state: &mut ParseState,
    start: &str,
    end: &str,
    nested: bool,
) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let remaining = start_input.remaining();
    if !remaining.starts_with(start) {
        return Reply::Err {
            error: ParseError::new(
                "commentBlock: 開始トークンがありません",
                start_input.position(),
            ),
            consumed: false,
            committed: false,
        };
    }
    let idx = match scan_block_comment_end(remaining, start, end, nested) {
        Some(idx) => idx,
        None => {
            return Reply::Err {
                error: ParseError::new(
                    "commentBlock: 終端が見つかりません",
                    start_input.position(),
                ),
                consumed: true,
                committed: false,
            };
        }
    };
    finish_comment(state, &start_input, idx)
}

fn scan_block_comment_end(remaining: &str, start: &str, end: &str, nested: bool) -> Option<usize> {
    let mut idx = start.len();
    let mut depth = 1usize;
    while idx < remaining.len() {
        let rest = &remaining[idx..];
        if nested && rest.starts_with(start) {
            depth += 1;
            idx += start.len();
            continue;
        }
        if rest.starts_with(end) {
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
        None
    } else {
        Some(idx)
    }
}

#[cfg(test)]
#[path = "comment_parsers_tests.rs"]
mod tests;
