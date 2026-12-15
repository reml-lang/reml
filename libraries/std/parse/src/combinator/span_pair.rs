//! Pairs a value with its span and restores input for the returned reply.
use super::{Input, Parser, Reply, Span};

#[inline]
pub(super) fn build<T: Clone + Send + Sync + 'static>(term: Parser<T>) -> Parser<(T, Span)> {
    Parser::new(move |state| match term.parse(state) {
        Reply::Ok {
            value,
            span,
            consumed,
            committed,
            rest,
        } => {
            restore(&mut state.input, &rest);
            Reply::Ok {
                value: pair(value, &span),
                span,
                consumed,
                committed,
                rest,
            }
        }
        Reply::Err {
            error,
            consumed,
            committed,
        } => Reply::Err {
            error,
            consumed,
            committed,
        },
    })
}

#[inline]
fn restore(input: &mut Input, rest: &Input) {
    *input = rest.clone();
}

#[inline]
fn pair<T>(value: T, span: &Span) -> (T, Span) {
    (value, span.clone())
}

#[cfg(test)]
mod tests;
