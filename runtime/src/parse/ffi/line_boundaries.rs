//! Beginning and end of line checks that return unit without consuming input.
use super::{parser_into_ptr, reml_parse_parser_t, unit_value, ParseValue};
use crate::parse::combinator::{Input, ParseError, ParseState, Parser, Reply};
/// Creates a parser that checks for the beginning of a line.
#[no_mangle]
pub extern "C" fn reml_std_parse_bol_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(parse_beginning);
    parser_into_ptr(parser)
}

/// Creates a parser that checks for the end of a line.
#[no_mangle]
pub extern "C" fn reml_std_parse_eol_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(parse_ending);
    parser_into_ptr(parser)
}

fn parse_beginning(state: &mut ParseState) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    if start_input.column() == 1 {
        boundary_success(start_input)
    } else {
        boundary_failure("bol: 行頭ではありません", &start_input)
    }
}
fn parse_ending(state: &mut ParseState) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let remaining = start_input.remaining();
    if remaining.is_empty() || remaining.starts_with('\n') || remaining.starts_with('\r') {
        boundary_success(start_input)
    } else {
        boundary_failure("eol: 行末ではありません", &start_input)
    }
}
fn boundary_success(start_input: Input) -> Reply<ParseValue> {
    let span = start_input.span_to(&start_input);
    Reply::Ok {
        value: unit_value(),
        span,
        consumed: false,
        committed: false,
        rest: start_input,
    }
}
fn boundary_failure(message: &str, start_input: &Input) -> Reply<ParseValue> {
    Reply::Err {
        error: ParseError::new(message, start_input.position()),
        consumed: false,
        committed: false,
    }
}
#[cfg(test)]
#[path = "line_boundaries_tests.rs"]
mod tests;
