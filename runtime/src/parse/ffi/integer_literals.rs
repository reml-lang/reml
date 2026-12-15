//! Scans integer tokens with radix and separators, builds rejection diagnostics, and owns native string and tuple results.
use super::{
    box_string_from_str, dec_ref, parser_into_ptr, parser_into_ptr_with_plan,
    primitive_runtime_plan, reml_box_i64, reml_parse_parser_t, reml_tuple_from, ParseValue,
};
use crate::parse::combinator::{self, InputPosition, ParseError, ParseState, Parser, Reply};
use reml_parse_plan::{IntegerOutput, PlanNode};
use std::ffi::c_void;

/// Parses a decimal integer token.
#[no_mangle]
pub extern "C" fn reml_std_parse_int10_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(parse_decimal_integer);
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::Integer {
            radix: 10,
            output: IntegerOutput::Text,
        }),
    )
}

/// Parses a prefixed integer and returns its radix and value.
#[no_mangle]
pub extern "C" fn reml_std_parse_int_auto_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(parse_auto_integer);
    parser_into_ptr(parser)
}

/// Parses an integer in the given radix.
#[no_mangle]
pub extern "C" fn reml_std_parse_int_v1(_radix: i64) -> *mut reml_parse_parser_t {
    let radix = _radix;
    if !(2..=36).contains(&radix) {
        return parser_into_ptr(combinator::fail(format!(
            "int: 基数は 2..=36 の範囲である必要があります (actual={radix})"
        )));
    }
    let parser = Parser::new(move |state| parse_radix_integer(state, radix));
    parser_into_ptr(parser)
}

fn parse_decimal_integer(state: &mut ParseState) -> Reply<ParseValue> {
    parse_integer_text(state, 10, "int10: 1 文字以上の数字が必要です")
}
fn parse_radix_integer(state: &mut ParseState, radix: i64) -> Reply<ParseValue> {
    parse_integer_text(state, radix, "int: 1 文字以上の数字が必要です")
}
fn scan_integer_end(input: &str, radix: i64) -> usize {
    let mut end = 0usize;
    for (idx, ch) in input.char_indices() {
        let ok = if radix == 10 {
            ch.is_ascii_digit()
        } else {
            ch.is_digit(radix as u32)
        };
        if ok {
            end = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    end
}

fn parse_integer_text(
    state: &mut ParseState,
    radix: i64,
    failure_message: &str,
) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let end = scan_integer_end(start_input.remaining(), radix);
    if end == 0 {
        return Reply::Err {
            error: ParseError::new(failure_message, start_input.position()),
            consumed: false,
            committed: false,
        };
    }
    let token = &start_input.remaining()[..end];
    let boxed = box_string_from_str(token);
    let rest = start_input.advance(end);
    let span = start_input.span_to(&rest);
    state.set_input(rest.clone());
    Reply::Ok {
        value: boxed,
        span,
        consumed: true,
        committed: false,
        rest,
    }
}

fn auto_integer_prefix(remaining: &str) -> (i64, usize) {
    if remaining.starts_with("0x") || remaining.starts_with("0X") {
        (16i64, 2usize)
    } else if remaining.starts_with("0b") || remaining.starts_with("0B") {
        (2i64, 2usize)
    } else if remaining.starts_with("0o") || remaining.starts_with("0O") {
        (8i64, 2usize)
    } else {
        (10i64, 0usize)
    }
}

#[derive(Clone, Copy)]
enum AutoDigitError {
    UnexpectedDigit(char),
    Separator,
    Missing,
}
impl AutoDigitError {
    fn into_reply(self, radix: i64, position: InputPosition) -> Reply<ParseValue> {
        let message = match self {
            Self::UnexpectedDigit(ch) => {
                format!("intAuto: 基数{radix}の範囲外の数字です (actual={ch})")
            }
            Self::Separator => "intAuto: separatorは数字の間に1つだけ必要です".to_owned(),
            Self::Missing => "intAuto: 1 文字以上の数字が必要です".to_owned(),
        };
        Reply::Err {
            error: ParseError::new(message, position),
            consumed: false,
            committed: false,
        }
    }
}
fn scan_auto_integer(
    remaining: &str,
    radix: i64,
    prefix_len: usize,
) -> Result<usize, AutoDigitError> {
    let mut end = prefix_len;
    let mut saw_digit = false;
    let mut previous_underscore = false;
    let mut malformed_separator = false;
    for (idx, ch) in remaining[prefix_len..].char_indices() {
        let ok = if radix == 10 {
            ch.is_ascii_digit()
        } else {
            ch.is_digit(radix as u32)
        };
        if ok {
            saw_digit = true;
            previous_underscore = false;
            end = prefix_len + idx + ch.len_utf8();
        } else if ch == '_' {
            if !saw_digit || previous_underscore {
                malformed_separator = true;
                break;
            }
            previous_underscore = true;
        } else if prefix_len > 0 && ch.is_ascii_digit() {
            return Err(AutoDigitError::UnexpectedDigit(ch));
        } else {
            break;
        }
    }
    if previous_underscore || malformed_separator {
        return Err(AutoDigitError::Separator);
    }
    if end == prefix_len {
        return Err(AutoDigitError::Missing);
    }
    Ok(end)
}

fn materialize_auto_integer(digits: &str, radix: i64) -> (ParseValue, Vec<*mut c_void>) {
    let digits_boxed = box_string_from_str(digits);
    let radix_boxed = unsafe { reml_box_i64(radix) };
    let mut items = vec![radix_boxed, digits_boxed.ptr()];
    let tuple_ptr = unsafe { reml_tuple_from(items.len() as i64, items.as_mut_ptr()) };
    unsafe {
        // tuple_from retained both fields, so release the owners held locally during construction.
        dec_ref(radix_boxed);
        dec_ref(digits_boxed.ptr());
    }
    let value = ParseValue(tuple_ptr);
    (value, items)
}

fn parse_auto_integer(state: &mut ParseState) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let remaining = start_input.remaining();
    let (radix, prefix_len) = auto_integer_prefix(remaining);

    let end = match scan_auto_integer(remaining, radix, prefix_len) {
        Ok(end) => end,
        Err(error) => return error.into_reply(radix, start_input.position()),
    };
    let digits = &remaining[prefix_len..end];
    // Keep the items vector alive through input updates and Reply construction, as in the original implementation.
    let (value, _items) = materialize_auto_integer(digits, radix);

    let rest = start_input.advance(end);
    let span = start_input.span_to(&rest);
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
#[path = "integer_literals_tests.rs"]
mod tests;
