//! Scans required whitespace prefixes and updates input or rejects while the caller owns State.
use super::{
    empty_span, lex_uses_ascii_compat, parser_id_from_name, span_from_inputs, Input, InputPosition,
    ParseError, ParseState, Parser, Reply,
};

pub(super) fn parser() -> Parser<()> {
    let id = parser_id_from_name("space");
    Parser::with_id(id, execute)
}

#[inline(always)]
fn execute(state: &mut ParseState) -> Reply<()> {
    let ascii_only = lex_uses_ascii_compat(&state.run_config);
    let start = state.input().clone();
    if let Some(boundary) = prefix_boundary(start.remaining(), ascii_only) {
        accepted(&mut state.input, &start, boundary)
    } else {
        rejected(start.position())
    }
}

#[inline(always)]
fn prefix_boundary(input: &str, ascii_only: bool) -> Option<usize> {
    let mut last = None;
    for (idx, ch) in input.char_indices() {
        let is_ws = if ascii_only {
            ch.is_ascii_whitespace()
        } else {
            ch.is_whitespace()
        };
        if is_ws {
            last = Some(idx + ch.len_utf8());
        } else {
            break;
        }
    }
    last
}

#[inline(always)]
fn accepted(input: &mut Input, start: &Input, boundary: usize) -> Reply<()> {
    let rest = start.advance(boundary);
    *input = rest.clone();
    Reply::Ok {
        value: (),
        span: span_from_inputs(start, &rest),
        consumed: true,
        committed: false,
        rest,
    }
}

#[inline(always)]
fn rejected(position: InputPosition) -> Reply<()> {
    Reply::Err {
        error: ParseError::new("空白を1文字以上要求します", position),
        consumed: false,
        committed: false,
    }
}

/// Optional whitespace uses the flag captured during configuration. Required whitespace is selected at execution time.
#[inline(always)]
pub(super) fn optional(state: &mut ParseState, ascii_only: bool) -> Reply<()> {
    let start = state.input().clone();
    if let Some(boundary) = prefix_boundary(start.remaining(), ascii_only) {
        accepted(&mut state.input, &start, boundary)
    } else {
        empty_reply(start)
    }
}

#[inline(always)]
fn empty_reply(start: Input) -> Reply<()> {
    Reply::Ok {
        value: (),
        span: empty_span(&start),
        consumed: false,
        committed: false,
        rest: start,
    }
}

#[cfg(test)]
mod tests;
