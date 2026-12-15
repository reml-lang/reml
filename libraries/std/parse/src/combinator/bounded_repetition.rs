//! Controls bounded repetition, limit checks, stopping results, diagnostics, and input and value handling.
use super::{span_from_inputs, Input, ParseError, Parser, Reply};

pub(super) fn build<T>(term: Parser<T>, min: usize, max: Option<usize>) -> Parser<Vec<T>>
where
    T: Clone + Send + Sync + 'static,
{
    Parser::new(move |state| {
        let mut values = Vec::new();
        let start_input = state.input().clone();
        let mut current_input = start_input.clone();
        let mut any_consumed = false;
        let mut any_committed = false;

        loop {
            if let Some(limit) = max {
                if limit_reached(&values, limit) {
                    return complete(
                        &mut state.input,
                        &start_input,
                        current_input,
                        values,
                        any_consumed,
                        any_committed,
                    );
                }
            }

            restore_copy(&mut state.input, &current_input);
            match term.parse(state) {
                Reply::Ok {
                    value,
                    consumed,
                    committed,
                    rest,
                    ..
                } => {
                    if !consumed {
                        return empty_rejection(&mut state.input, start_input, &current_input);
                    }
                    any_consumed = true;
                    any_committed = any_committed || committed;
                    collect(&mut current_input, &rest, &mut values, value);
                }
                Reply::Err {
                    consumed,
                    committed,
                    error,
                } => {
                    if consumed || committed {
                        restore_owned(&mut state.input, start_input);
                        return Reply::Err {
                            error,
                            consumed,
                            committed: committed || any_committed,
                        };
                    } else if values.len() >= min {
                        return complete(
                            &mut state.input,
                            &start_input,
                            current_input,
                            values,
                            any_consumed,
                            any_committed,
                        );
                    } else {
                        return minimum_rejection(&mut state.input, start_input, &current_input);
                    }
                }
            }
        }
    })
}

fn limit_reached<T>(values: &[T], limit: usize) -> bool {
    values.len() >= limit
}

fn empty_rejection<T>(input: &mut Input, start: Input, current: &Input) -> Reply<Vec<T>> {
    let err = empty_success(current);
    restore_owned(input, start);
    Reply::Err {
        error: err,
        consumed: false,
        committed: false,
    }
}

fn minimum_rejection<T>(input: &mut Input, start: Input, current: &Input) -> Reply<Vec<T>> {
    restore_owned(input, start);
    let err = minimum(current);
    Reply::Err {
        error: err,
        consumed: false,
        committed: false,
    }
}

fn minimum(input: &Input) -> ParseError {
    ParseError::new("指定回数の繰り返しに失敗しました", input.position())
}

fn complete<T>(
    input: &mut Input,
    start: &Input,
    current: Input,
    values: Vec<T>,
    consumed: bool,
    committed: bool,
) -> Reply<Vec<T>> {
    restore_copy(input, &current);
    let span = span_from_inputs(start, &current);
    Reply::Ok {
        value: values,
        span,
        consumed,
        committed,
        rest: current,
    }
}

fn empty_success(input: &Input) -> ParseError {
    ParseError::new("繰り返し本体が空成功しました", input.position())
        .with_code("parse.repeat.empty_success")
}

fn restore_copy(input: &mut Input, source: &Input) {
    *input = source.clone();
}

fn restore_owned(input: &mut Input, source: Input) {
    *input = source;
}

fn collect<T>(input: &mut Input, rest: &Input, values: &mut Vec<T>, value: T) {
    *input = rest.clone();
    values.push(value);
}

#[cfg(test)]
mod tests;
