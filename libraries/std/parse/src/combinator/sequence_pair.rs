//! Controls sequential callback order and the input dependencies of successful and failing results.
use super::{span_from_inputs, Input, ParseError, Parser, Reply};

pub(super) fn build<T, U>(term: Parser<T>, other: Parser<U>) -> Parser<(T, U)>
where
    T: Clone + Send + Sync + 'static,
    U: Clone + Send + Sync + 'static,
{
    Parser::new(move |state| {
        let start_input = state.input().clone();
        match term.parse(state) {
            Reply::Ok {
                value: left,
                span: _,
                consumed: left_consumed,
                committed: left_committed,
                rest: left_rest,
            } => {
                restore_copy(&mut state.input, &left_rest);
                match other.parse(state) {
                    Reply::Ok {
                        value: right,
                        span: _right_span,
                        consumed: right_consumed,
                        committed: right_committed,
                        rest,
                    } => complete(
                        &mut state.input,
                        &start_input,
                        (left, right),
                        (left_consumed, left_committed),
                        (right_consumed, right_committed),
                        rest,
                    ),
                    Reply::Err {
                        error,
                        consumed,
                        committed,
                    } => reject(
                        &mut state.input,
                        start_input,
                        error,
                        left_consumed || consumed,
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

fn complete<T, U>(
    input: &mut Input,
    start: &Input,
    values: (T, U),
    left: (bool, bool),
    right: (bool, bool),
    rest: Input,
) -> Reply<(T, U)> {
    let span = span_from_inputs(start, &rest);
    restore_copy(input, &rest);
    Reply::Ok {
        value: values,
        span,
        consumed: left.0 || right.0,
        committed: left.1 || right.1,
        rest,
    }
}

fn reject<T>(
    input: &mut Input,
    start: Input,
    error: ParseError,
    consumed: bool,
    committed: bool,
) -> Reply<T> {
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
