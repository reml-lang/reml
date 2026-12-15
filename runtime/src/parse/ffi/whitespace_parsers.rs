//! Whitespace and line-ending scanning, minimum counts, and parse state updates.
use super::{
    parser_into_ptr_with_plan, primitive_runtime_plan, reml_parse_parser_t, unit_value, ParseValue,
};
use crate::parse::combinator::{self, Input, ParseError, ParseState, Parser, Reply, Span};
use reml_parse_plan::{PlanNode, WhitespaceClass};

/// Creates a parser that consumes whitespace and succeeds.
#[export_name = "reml_std_parse_space"]
pub extern "C" fn reml_parse_space() -> *mut reml_parse_parser_t {
    parser_into_ptr_with_plan(
        one_or_more_space_parser("space"),
        primitive_runtime_plan(PlanNode::Whitespace {
            class: WhitespaceClass::Any,
            min: 1,
        }),
    )
}

/// Consumes one or more whitespace characters.
#[no_mangle]
pub extern "C" fn reml_std_parse_whitespace_v1() -> *mut reml_parse_parser_t {
    parser_into_ptr_with_plan(
        one_or_more_space_parser("whitespace"),
        primitive_runtime_plan(PlanNode::Whitespace {
            class: WhitespaceClass::Any,
            min: 1,
        }),
    )
}

fn one_or_more_space_parser(label: &'static str) -> Parser<ParseValue> {
    Parser::new(move |state| parse_required_space(state, label))
}

/// Consumes zero or more whitespace characters.
#[no_mangle]
pub extern "C" fn reml_std_parse_spaces0_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(parse_optional_space);
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::Whitespace {
            class: WhitespaceClass::Any,
            min: 0,
        }),
    )
}

/// Consumes zero or more horizontal whitespace characters.
#[no_mangle]
pub extern "C" fn reml_std_parse_hspace0_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(|state| parse_horizontal_space(state, false));
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::Whitespace {
            class: WhitespaceClass::Horizontal,
            min: 0,
        }),
    )
}

/// Consumes one or more horizontal whitespace characters.
#[no_mangle]
pub extern "C" fn reml_std_parse_hspace1_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(|state| parse_horizontal_space(state, true));
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::Whitespace {
            class: WhitespaceClass::Horizontal,
            min: 1,
        }),
    )
}

/// Consumes zero or more line endings.
#[no_mangle]
pub extern "C" fn reml_std_parse_vspace0_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(parse_vertical_space);
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::Whitespace {
            class: WhitespaceClass::Vertical,
            min: 0,
        }),
    )
}

/// Consumes a line-ending sequence.
#[no_mangle]
pub extern "C" fn reml_std_parse_line_ending_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(parse_line_ending);
    parser_into_ptr_with_plan(parser, primitive_runtime_plan(PlanNode::LineEnding))
}

fn parse_required_space(state: &mut ParseState, label: &'static str) -> Reply<ParseValue> {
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
                return empty_required_space(state, &start_input, label);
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
}

fn empty_required_space(
    state: &mut ParseState,
    start_input: &Input,
    label: &'static str,
) -> Reply<ParseValue> {
    state.set_input(start_input.clone());
    Reply::Err {
        error: ParseError::new(
            format!("{label}: 1 文字以上が必要です"),
            start_input.position(),
        ),
        consumed: false,
        committed: false,
    }
}

fn parse_optional_space(state: &mut ParseState) -> Reply<ParseValue> {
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
}

fn parse_horizontal_space(state: &mut ParseState, required: bool) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let end = scan_horizontal_end(start_input.remaining());
    if required && end == 0 {
        return Reply::Err {
            error: ParseError::new("hspace1: 1 文字以上が必要です", start_input.position()),
            consumed: false,
            committed: false,
        };
    }
    finish_space(state, &start_input, end)
}

fn scan_horizontal_end(remaining: &str) -> usize {
    let mut end = 0usize;
    for (idx, ch) in remaining.char_indices() {
        if ch == ' ' || ch == '\t' {
            end = idx + ch.len_utf8();
        } else {
            break;
        }
    }

    end
}

fn finish_space(state: &mut ParseState, start_input: &Input, end: usize) -> Reply<ParseValue> {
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
}

fn parse_vertical_space(state: &mut ParseState) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let idx = scan_vertical_end(start_input.remaining());
    finish_space(state, &start_input, idx)
}

fn scan_vertical_end(remaining: &str) -> usize {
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

    idx
}

fn parse_line_ending(state: &mut ParseState) -> Reply<ParseValue> {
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
}

#[cfg(test)]
#[path = "whitespace_parsers_tests.rs"]
mod tests;
