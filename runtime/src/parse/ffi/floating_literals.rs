//! Scans sign and three parts of a float token, builds rejection diagnostics, and owns the resulting Str.
use super::{box_string_from_str, parser_into_ptr, reml_parse_parser_t, ParseValue};
use crate::parse::combinator::{InputPosition, ParseError, ParseState, Parser, Reply};

/// Parses a floating-point literal containing a decimal point.
#[no_mangle]
pub extern "C" fn reml_std_parse_float_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(parse_float_literal);
    parser_into_ptr(parser)
}

fn parse_float_literal(state: &mut ParseState) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let remaining = start_input.remaining();
    let idx = match scan_float_end(remaining) {
        Ok(idx) => idx,
        Err(error) => return error.into_reply(start_input.position()),
    };
    let token = &remaining[..idx];
    let boxed = box_string_from_str(token);
    let rest = start_input.advance(idx);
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

#[derive(Clone, Copy)]
enum FloatScanError {
    IntegerPart,
    FractionPart,
    Exponent { consumed: bool },
}
impl FloatScanError {
    fn into_reply(self, position: InputPosition) -> Reply<ParseValue> {
        let (message, consumed) = match self {
            Self::IntegerPart => ("float: 整数部が必要です", false),
            Self::FractionPart => ("float: 小数部が必要です", false),
            Self::Exponent { consumed } => ("float: 指数部に数字が必要です", consumed),
        };
        Reply::Err {
            error: ParseError::new(message, position),
            consumed,
            committed: false,
        }
    }
}
fn scan_float_end(remaining: &str) -> Result<usize, FloatScanError> {
    let idx = scan_float_integer(remaining)?;
    let idx = scan_float_fraction(remaining, idx)?;
    scan_float_exponent(remaining, idx)
}

fn scan_float_integer(remaining: &str) -> Result<usize, FloatScanError> {
    let mut idx = if remaining.starts_with(['+', '-']) {
        1
    } else {
        0
    };
    let integer_start = idx;
    let mut saw_digit = false;
    for (pos, ch) in remaining[idx..].char_indices() {
        if ch.is_ascii_digit() {
            saw_digit = true;
            idx = integer_start + pos + ch.len_utf8();
        } else {
            break;
        }
    }
    if !saw_digit || !remaining[idx..].starts_with('.') {
        return Err(FloatScanError::IntegerPart);
    }
    idx += 1;

    Ok(idx)
}

fn scan_float_fraction(remaining: &str, idx: usize) -> Result<usize, FloatScanError> {
    let mut frac_end = idx;
    for (pos, ch) in remaining[idx..].char_indices() {
        if ch.is_ascii_digit() {
            frac_end = idx + pos + ch.len_utf8();
        } else {
            break;
        }
    }
    if frac_end == idx {
        return Err(FloatScanError::FractionPart);
    }

    Ok(frac_end)
}

fn scan_float_exponent(remaining: &str, mut idx: usize) -> Result<usize, FloatScanError> {
    if remaining[idx..].starts_with(['e', 'E']) {
        let exponent_start = idx;
        idx += 1;
        if remaining[idx..].starts_with(['+', '-']) {
            idx += 1;
        }
        let digits_start = idx;
        for (pos, ch) in remaining[idx..].char_indices() {
            if ch.is_ascii_digit() {
                idx = digits_start + pos + ch.len_utf8();
            } else {
                break;
            }
        }
        if idx == digits_start {
            return Err(FloatScanError::Exponent {
                consumed: exponent_start > 0,
            });
        }
    }

    Ok(idx)
}

#[cfg(test)]
#[path = "floating_literals_tests.rs"]
mod tests;
