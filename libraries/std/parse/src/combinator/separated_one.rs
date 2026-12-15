//! Builds nonempty separated sequences, rejecting empty results and otherwise preserving the Reply.
use super::{Input, ParseError, ParseState, Parser, Reply, Span};

#[inline(always)]
pub(super) fn execute<T: Clone + Send + Sync + 'static, U: Clone + Send + Sync + 'static>(
    term: &Parser<T>,
    sep: &Parser<U>,
    state: &mut ParseState,
) -> Reply<Vec<T>> {
    match build(term, sep).parse(state) {
        Reply::Ok {
            value,
            consumed,
            committed,
            rest,
            span,
        } => {
            if value.is_empty() {
                empty(&state.input)
            } else {
                accepted(value, consumed, committed, rest, span)
            }
        }
        err @ Reply::Err { .. } => err,
    }
}

#[inline(always)]
fn build<T: Clone + Send + Sync + 'static, U: Clone + Send + Sync + 'static>(
    term: &Parser<T>,
    sep: &Parser<U>,
) -> Parser<Vec<T>> {
    term.clone().sep_by(sep.clone())
}

#[inline]
fn empty<T>(input: &Input) -> Reply<Vec<T>> {
    let err = ParseError::new("1 回以上の繰り返しが必要です", input.position());
    Reply::Err {
        error: err,
        consumed: false,
        committed: false,
    }
}

#[inline(always)]
fn accepted<T>(
    value: Vec<T>,
    consumed: bool,
    committed: bool,
    rest: Input,
    span: Span,
) -> Reply<Vec<T>> {
    Reply::Ok {
        value,
        consumed,
        committed,
        rest,
        span,
    }
}

#[cfg(test)]
mod tests;
