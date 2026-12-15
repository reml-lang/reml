//! Terminator lookahead, sequential scanning, restoration on failure, and owned tokens.
use super::{
    box_string_from_str, parser_from_ptr, parser_into_ptr, parser_into_ptr_with_plan,
    reml_parse_parser_t, runtime_plan_from_ptr, unary_runtime_plan, FfiParser, ParseValue,
};
use crate::parse::combinator::{Input, ParseError, ParseState, Parser, Reply};
use reml_parse_plan::PlanNode;

/// Advances the input until the terminator parser succeeds.
///
/// # Notes
///
/// - Returns null if `_end` is null.
#[no_mangle]
pub extern "C" fn reml_std_parse_till_v1(
    _end: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_end);
    let end = match parser_from_ptr(_end) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let end_lookahead = end.lookahead();
    let parser = Parser::new(move |state| parse_till(state, &end_lookahead));
    match shared {
        Some(plan) => parser_into_ptr_with_plan(
            parser,
            unary_runtime_plan(plan, |end| PlanNode::Till { end }),
        ),
        None => parser_into_ptr(parser),
    }
}

fn parse_till(state: &mut ParseState, end_lookahead: &FfiParser) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let mut current_input = start_input.clone();
    let mut consumed_any = false;
    loop {
        match probe_terminator(state, end_lookahead, &current_input) {
            Reply::Ok { .. } => return finish_till(&start_input, current_input, consumed_any),
            Reply::Err {
                committed, error, ..
            } => {
                if committed {
                    return restore_committed_failure(state, &start_input, error);
                }
            }
        }
        if current_input.is_empty() {
            return restore_missing_terminator(state, start_input, &current_input, consumed_any);
        }
        let Some(next_input) = advance_scalar(&current_input) else {
            return restore_missing_terminator(state, start_input, &current_input, consumed_any);
        };
        current_input = next_input;
        consumed_any = true;
    }
}
fn probe_terminator(
    state: &mut ParseState,
    end_lookahead: &FfiParser,
    current_input: &Input,
) -> Reply<ParseValue> {
    state.set_input(current_input.clone());
    end_lookahead.parse(state)
}
fn advance_scalar(current_input: &Input) -> Option<Input> {
    let mut iter = current_input.remaining().char_indices();
    let (_, ch) = iter.next()?;
    Some(current_input.advance(ch.len_utf8()))
}
fn finish_till(start_input: &Input, current_input: Input, consumed_any: bool) -> Reply<ParseValue> {
    let span = start_input.span_to(&current_input);
    let token = &start_input.remaining()[..current_input.byte_offset() - start_input.byte_offset()];
    Reply::Ok {
        value: box_string_from_str(token),
        span,
        consumed: consumed_any,
        committed: false,
        rest: current_input,
    }
}
fn restore_committed_failure(
    state: &mut ParseState,
    start_input: &Input,
    error: ParseError,
) -> Reply<ParseValue> {
    state.set_input(start_input.clone());
    Reply::Err {
        error,
        consumed: false,
        committed: true,
    }
}
fn restore_missing_terminator(
    state: &mut ParseState,
    start_input: Input,
    current_input: &Input,
    consumed_any: bool,
) -> Reply<ParseValue> {
    state.set_input(start_input);
    Reply::Err {
        error: ParseError::new("till: 終端が見つかりません", current_input.position()),
        consumed: consumed_any,
        committed: false,
    }
}
#[cfg(test)]
#[path = "till_parser_tests.rs"]
mod tests;
