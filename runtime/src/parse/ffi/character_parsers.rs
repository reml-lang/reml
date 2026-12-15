//! Scalar and character set matching, non-consuming peek, and the existing Option.None sentinel.
use super::{
    parser_into_ptr, parser_into_ptr_with_plan, primitive_runtime_plan, reml_box_char,
    reml_get_type_tag, reml_parse_parser_t, reml_string_t, reml_unbox_char, string_from_ptr,
    ParseValue, OPTION_NONE_CHAR_SENTINEL, REML_TAG_CHAR,
};
use crate::parse::combinator::{Input, InputPosition, ParseError, ParseState, Parser, Reply};
use reml_parse_plan::PlanNode;
use std::ffi::c_void;

/// Matches one specific Unicode scalar and returns the character from the input.
#[export_name = "reml_std_parse_char"]
pub extern "C" fn reml_parse_char(value: u32) -> *mut reml_parse_parser_t {
    let Some(expected) = char::from_u32(value) else {
        return std::ptr::null_mut();
    };
    let parser = Parser::new(move |state| parse_exact_character(state, expected));
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::CharSet {
            chars: expected.to_string(),
            negated: false,
        }),
    )
}

/// Consumes one character from the given set.
#[no_mangle]
pub extern "C" fn reml_std_parse_one_of_v1(
    _chars: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let chars = string_from_ptr(_chars);
    let parser =
        Parser::new(move |state| parse_character_set(state, &chars, SetMembership::Include));
    parser_into_ptr(parser)
}

/// Consumes one character outside the given set.
#[no_mangle]
pub extern "C" fn reml_std_parse_none_of_v1(
    _chars: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let chars = string_from_ptr(_chars);
    let parser =
        Parser::new(move |state| parse_character_set(state, &chars, SetMembership::Exclude));
    parser_into_ptr(parser)
}

/// Creates a parser that returns only a span for the current position.
#[no_mangle]
pub extern "C" fn reml_std_parse_peek_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(read_peek);
    parser_into_ptr(parser)
}

/// Recognizes an `Option::None` sentinel wrapped by the nullable ABI.
#[no_mangle]
pub extern "C" fn reml_option_is_none_value(value: *mut c_void) -> bool {
    if value.is_null() {
        return true;
    }
    unsafe {
        reml_get_type_tag(value) == REML_TAG_CHAR
            && reml_unbox_char(value) == OPTION_NONE_CHAR_SENTINEL
    }
}

fn parse_exact_character(state: &mut ParseState, expected: char) -> Reply<ParseValue> {
    let start = state.input().clone();
    let Some(actual) = start.remaining().chars().next() else {
        return expected_character_failure(expected, start.position());
    };
    if actual != expected {
        return expected_character_failure(expected, start.position());
    }
    finish_character(state, &start, actual)
}

fn expected_character_failure(expected: char, position: InputPosition) -> Reply<ParseValue> {
    Reply::Err {
        error: ParseError::new(format!("expected character `{expected}`"), position)
            .with_expected_tokens([expected.to_string()]),
        consumed: false,
        committed: false,
    }
}

fn finish_character(state: &mut ParseState, start: &Input, actual: char) -> Reply<ParseValue> {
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
}

#[derive(Clone, Copy)]
enum SetMembership {
    Include,
    Exclude,
}
fn parse_character_set(
    state: &mut ParseState,
    chars: &str,
    membership: SetMembership,
) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let mut iter = start_input.remaining().char_indices();
    let Some((_, ch)) = iter.next() else {
        return missing_set_character(start_input.position(), membership);
    };
    let contained = chars.chars().any(|c| c == ch);
    let accepted = match membership {
        SetMembership::Include => contained,
        SetMembership::Exclude => !contained,
    };
    if accepted {
        finish_character(state, &start_input, ch)
    } else {
        rejected_set_character(ch, start_input.position(), membership)
    }
}
fn read_peek(state: &mut ParseState) -> Reply<ParseValue> {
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
}

#[cfg(test)]
#[path = "character_parsers_tests.rs"]
mod tests;

fn missing_set_character(position: InputPosition, membership: SetMembership) -> Reply<ParseValue> {
    let message = match membership {
        SetMembership::Include => "oneOf: 入力がありません",
        SetMembership::Exclude => "noneOf: 入力がありません",
    };
    Reply::Err {
        error: ParseError::new(message, position),
        consumed: false,
        committed: false,
    }
}

fn rejected_set_character(
    ch: char,
    position: InputPosition,
    membership: SetMembership,
) -> Reply<ParseValue> {
    let message = match membership {
        SetMembership::Include => format!("oneOf: 許可されていない文字: {}", ch),
        SetMembership::Exclude => format!("noneOf: 許可されていない文字: {}", ch),
    };
    Reply::Err {
        error: ParseError::new(message, position),
        consumed: false,
        committed: false,
    }
}
