//! Builds a non-consuming success from a borrowed value and input.
use super::{empty_span, Input, Parser, Reply};

#[inline]
pub(super) fn build<T: Clone + Send + Sync + 'static>(value: T) -> Parser<T> {
    Parser::new(move |state| accepted(&value, state.input()))
}

#[inline]
fn accepted<T: Clone>(value: &T, input: &Input) -> Reply<T> {
    Reply::Ok {
        value: value.clone(),
        span: empty_span(input),
        consumed: false,
        committed: false,
        rest: input.clone(),
    }
}

#[cfg(test)]
mod tests;
