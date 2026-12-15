//! Builds and runs the next parser in order, managing input and flags for success and failure.
use super::{Input, ParseError, Parser, Reply, Span};

pub(super) fn build<T, U, F>(term: Parser<T>, f: F) -> Parser<U>
where
    T: Clone + Send + Sync + 'static,
    U: Clone + Send + Sync + 'static,
    F: Fn(T) -> Parser<U> + Send + Sync + 'static,
{
    Parser::new(move |state| {
        let start_input = state.input().clone();
        match term.parse(state) {
            Reply::Ok {
                value,
                consumed,
                committed: left_committed,
                rest,
                ..
            } => {
                restore_copy(&mut state.input, &rest);
                let next = f(value);
                match next.parse(state) {
                    Reply::Ok {
                        value: out,
                        span,
                        consumed: next_consumed,
                        committed: next_committed,
                        rest,
                    } => complete(
                        &mut state.input,
                        out,
                        &span,
                        (consumed, left_committed),
                        (next_consumed, next_committed),
                        rest,
                    ),
                    Reply::Err {
                        error,
                        consumed: next_consumed,
                        committed,
                    } => reject(
                        &mut state.input,
                        start_input,
                        error,
                        consumed || next_consumed,
                        left_committed || committed,
                    ),
                }
            }
            Reply::Err {
                error,
                consumed,
                committed,
            } => reject(&mut state.input, start_input, error, consumed, committed),
        }
    })
}

fn complete<U>(
    input: &mut Input,
    value: U,
    span: &Span,
    left: (bool, bool),
    next: (bool, bool),
    rest: Input,
) -> Reply<U> {
    restore_copy(input, &rest);
    Reply::Ok {
        value,
        span: Span::new(span.start, span.end),
        consumed: left.0 || next.0,
        committed: left.1 || next.1,
        rest,
    }
}

fn reject<U>(
    input: &mut Input,
    start: Input,
    error: ParseError,
    consumed: bool,
    committed: bool,
) -> Reply<U> {
    *input = start;
    Reply::Err {
        error,
        consumed,
        committed,
    }
}

fn restore_copy(input: &mut Input, source: &Input) {
    *input = source.clone();
}

#[cfg(test)]
mod tests;
