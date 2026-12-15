//! Controls zero-or-more repetition, diagnostics, input restoration, and accumulation.
use super::{span_from_inputs, Input, ParseError, Parser, Reply};

pub(super) fn build<T>(term: Parser<T>) -> Parser<Vec<T>>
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
                        let err = empty_success(&current_input);
                        restore_owned(&mut state.input, start_input);
                        return Reply::Err {
                            error: err,
                            consumed: false,
                            committed: false,
                        };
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
                    } else {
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
            }
        }
    })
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
