//! Checks byte and scalar widths, reads the first grapheme, and builds owned text tokens.
use super::{box_string_from_str, parser_into_ptr, reml_parse_parser_t, FfiParser, ParseValue};
use crate::parse::combinator::{Input, ParseError, ParseState, Parser, Reply};
use crate::text::Str as UnicodeStr;

pub(super) fn invalid_text_parser(message: &'static str) -> *mut reml_parse_parser_t {
    let parser: FfiParser = Parser::new(move |state| Reply::Err {
        error: ParseError::new(message, state.input().position()),
        consumed: false,
        committed: false,
    });
    parser_into_ptr(parser)
}

/// Consumes the given number of UTF-8 bytes and returns their text.
#[no_mangle]
pub extern "C" fn reml_std_parse_take_v1(_bytes: i64) -> *mut reml_parse_parser_t {
    let Ok(bytes) = usize::try_from(_bytes) else {
        return invalid_text_parser("take: バイト数は0以上でなければなりません");
    };
    let parser = Parser::new(move |state| parse_taken_bytes(state, bytes));
    parser_into_ptr(parser)
}

/// Consumes the given number of code points.
#[no_mangle]
pub extern "C" fn reml_std_parse_take_codepoints_v1(_count: i64) -> *mut reml_parse_parser_t {
    let Ok(count) = usize::try_from(_count) else {
        return invalid_text_parser("takeCodepoints: 個数は0以上でなければなりません");
    };
    let parser = Parser::new(move |state| parse_taken_codepoints(state, count));
    parser_into_ptr(parser)
}

/// Consumes the first grapheme.
#[no_mangle]
pub extern "C" fn reml_std_parse_grapheme_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(parse_first_grapheme);
    parser_into_ptr(parser)
}

fn parse_taken_bytes(state: &mut ParseState, bytes: usize) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    if bytes == 0 {
        return empty_input_slice(start_input);
    }
    let remaining = start_input.remaining();
    if let Err(message) = validate_byte_width(remaining, bytes) {
        return Reply::Err {
            error: ParseError::new(message, start_input.position()),
            consumed: false,
            committed: false,
        };
    }
    finish_input_slice(state, &start_input, bytes)
}

fn empty_input_slice(start_input: Input) -> Reply<ParseValue> {
    let span = start_input.span_to(&start_input);
    Reply::Ok {
        value: box_string_from_str(""),
        span,
        consumed: false,
        committed: false,
        rest: start_input,
    }
}

fn validate_byte_width(remaining: &str, bytes: usize) -> Result<(), &'static str> {
    if remaining.len() < bytes {
        return Err("take: 入力が足りません");
    }
    if !remaining.is_char_boundary(bytes) {
        return Err("take: UTF-8 境界でないため取得できません");
    }
    Ok(())
}
fn finish_input_slice(
    state: &mut ParseState,
    start_input: &Input,
    end: usize,
) -> Reply<ParseValue> {
    let rest = start_input.advance(end);
    let span = start_input.span_to(&rest);
    let token = &start_input.remaining()[..end];
    let boxed = box_string_from_str(token);
    state.set_input(rest.clone());
    Reply::Ok {
        value: boxed,
        span,
        consumed: true,
        committed: false,
        rest,
    }
}
fn parse_taken_codepoints(state: &mut ParseState, count: usize) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    if count == 0 {
        return empty_input_slice(start_input);
    }
    let (end, seen) = scan_codepoint_width(start_input.remaining(), count);
    if seen < count {
        return Reply::Err {
            error: ParseError::new("takeCodepoints: 入力が足りません", start_input.position()),
            consumed: false,
            committed: false,
        };
    }
    finish_input_slice(state, &start_input, end)
}

fn scan_codepoint_width(remaining: &str, count: usize) -> (usize, usize) {
    let mut end = 0usize;
    let mut seen = 0usize;
    for (idx, ch) in remaining.char_indices() {
        end = idx + ch.len_utf8();
        seen += 1;
        if seen >= count {
            break;
        }
    }

    (end, seen)
}

fn parse_first_grapheme(state: &mut ParseState) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let remaining = start_input.remaining();
    let remaining_str = UnicodeStr::from(remaining);
    let mut iter = remaining_str.iter_graphemes();
    let Some(first) = iter.next() else {
        return Reply::Err {
            error: ParseError::new("grapheme: 入力がありません", start_input.position()),
            consumed: false,
            committed: false,
        };
    };
    finish_first_grapheme(state, &start_input, first)
}

fn finish_first_grapheme(
    state: &mut ParseState,
    start_input: &Input,
    first: &str,
) -> Reply<ParseValue> {
    let rest = start_input.advance(first.len());
    let span = start_input.span_to(&rest);
    let value = box_string_from_str(first);
    state.set_input(rest.clone());
    Reply::Ok {
        value,
        span,
        consumed: true,
        committed: false,
        rest,
    }
}

#[cfg(test)]
#[path = "input_slices_tests.rs"]
mod tests;
