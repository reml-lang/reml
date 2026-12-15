//! Checks for the end of input and builds a non-consuming Reply using read-only Input.
use super::{empty_span, Input, ParseError, Parser, Reply};

#[inline]
pub(super) fn build() -> Parser<()> {
    Parser::new(|state| reply(state.input()))
}

#[inline]
fn reply(input: &Input) -> Reply<()> {
    if input.is_empty() {
        accepted(input)
    } else {
        Reply::Err {
            error: expected(input),
            consumed: false,
            committed: false,
        }
    }
}

#[inline]
fn accepted(input: &Input) -> Reply<()> {
    Reply::Ok {
        value: (),
        span: empty_span(input),
        consumed: false,
        committed: false,
        rest: input.clone(),
    }
}

#[inline]
fn expected(input: &Input) -> ParseError {
    ParseError::new("入力の終端を期待しました", input.position())
        .with_expected_tokens([String::from("<eof>")])
}

#[cfg(test)]
mod tests;
