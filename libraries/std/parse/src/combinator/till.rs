//! Tries the terminator before each repetition and handles value accumulation, progress, rejection, and input restoration.
use super::{span_from_inputs, Input, ParseError, ParseState, Parser, Reply};

#[inline(always)]
pub(super) fn execute<T: Clone + Send + Sync + 'static, U: Clone + Send + Sync + 'static>(
    end: &Parser<U>,
    term: &Parser<T>,
    state: &mut ParseState,
) -> Reply<Vec<T>> {
    let mut values = Vec::new();
    let start_input = state.input().clone();
    let mut current_input = start_input.clone();
    let mut any_committed = false;

    loop {
        state.set_input(current_input.clone());
        match end.parse(state) {
            Reply::Ok {
                rest,
                consumed: end_consumed,
                committed: end_committed,
                ..
            } => {
                return finish(
                    &mut state.input,
                    &start_input,
                    values,
                    rest,
                    (end_consumed, end_committed),
                    any_committed,
                );
            }
            Reply::Err {
                consumed: end_consumed,
                committed: end_committed,
                error: end_error,
            } => {
                if end_consumed || end_committed {
                    return rejected(
                        &mut state.input,
                        start_input,
                        end_error,
                        end_consumed,
                        end_committed,
                        any_committed,
                    );
                }
            }
        }

        state.set_input(current_input.clone());
        match term.parse(state) {
            Reply::Ok {
                value,
                consumed,
                committed,
                rest,
                ..
            } => {
                if !consumed {
                    return empty(&mut state.input, start_input, &current_input);
                }
                advance(
                    &mut current_input,
                    &rest,
                    &mut values,
                    value,
                    &mut any_committed,
                    committed,
                );
            }
            Reply::Err {
                consumed,
                committed,
                error,
            } => {
                if consumed || committed {
                    return rejected(
                        &mut state.input,
                        start_input,
                        error,
                        consumed,
                        committed,
                        any_committed,
                    );
                } else {
                    return missing(&mut state.input, start_input, error, any_committed);
                }
            }
        }
    }
}

#[inline]
fn finish<T>(
    input: &mut Input,
    start_input: &Input,
    values: Vec<T>,
    rest: Input,
    end: (bool, bool),
    any_committed: bool,
) -> Reply<Vec<T>> {
    let (end_consumed, end_committed) = end;
    *input = rest.clone();
    let span = span_from_inputs(start_input, &rest);
    let consumed_flag = !values.is_empty() || end_consumed;
    Reply::Ok {
        value: values,
        span,
        consumed: consumed_flag,
        committed: any_committed || end_committed,
        rest,
    }
}

#[inline]
fn rejected<T>(
    input: &mut Input,
    start_input: Input,
    error: ParseError,
    consumed: bool,
    committed: bool,
    any_committed: bool,
) -> Reply<Vec<T>> {
    *input = start_input;
    Reply::Err {
        error,
        consumed,
        committed: committed || any_committed,
    }
}

#[inline]
fn missing<T>(
    input: &mut Input,
    start_input: Input,
    error: ParseError,
    any_committed: bool,
) -> Reply<Vec<T>> {
    *input = start_input;
    Reply::Err {
        error,
        consumed: false,
        committed: any_committed,
    }
}

#[inline]
fn empty<T>(input: &mut Input, start_input: Input, current_input: &Input) -> Reply<Vec<T>> {
    let err = ParseError::new("繰り返し本体が空成功しました", current_input.position());
    *input = start_input;
    Reply::Err {
        error: err,
        consumed: false,
        committed: false,
    }
}

#[inline(always)]
fn advance<T>(
    current_input: &mut Input,
    rest: &Input,
    values: &mut Vec<T>,
    value: T,
    any_committed: &mut bool,
    committed: bool,
) {
    *current_input = rest.clone();
    values.push(value);
    *any_committed = *any_committed || committed;
}

#[cfg(test)]
mod tests;
