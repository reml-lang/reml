//! Advances separated sequences, separating value accumulation from final input handling.
use super::{empty_span, span_from_inputs, Input, ParseError, ParseState, Parser, Reply};

type Rejected = (ParseError, bool, bool);

#[inline(always)]
pub(super) fn execute<T: Clone + Send + Sync + 'static, U: Clone + Send + Sync + 'static>(
    term: &Parser<T>,
    sep: &Parser<U>,
    state: &mut ParseState,
) -> Reply<Vec<T>> {
    let start_input = state.input().clone();
    let mut values = Vec::new();
    let mut current_input = start_input.clone();
    let mut any_committed = false;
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
                return empty(
                    &mut state.input,
                    start_input,
                    &current_input,
                    "繰り返し本体が空成功しました",
                );
            }
            accept(
                &mut values,
                &mut current_input,
                &mut any_committed,
                value,
                &rest,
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
                    (error, consumed, committed),
                    any_committed,
                );
            } else {
                return absent(&mut state.input, start_input, values, error);
            }
        }
    }
    remaining(
        term,
        sep,
        state,
        start_input,
        values,
        current_input,
        any_committed,
    )
}

#[inline(always)]
fn remaining<T: Clone + Send + Sync + 'static, U: Clone + Send + Sync + 'static>(
    term: &Parser<T>,
    sep: &Parser<U>,
    state: &mut ParseState,
    start_input: Input,
    mut values: Vec<T>,
    mut current_input: Input,
    mut any_committed: bool,
) -> Reply<Vec<T>> {
    loop {
        state.set_input(current_input.clone());
        match sep.parse(state) {
            Reply::Ok {
                consumed: sep_consumed,
                committed: sep_committed,
                rest: sep_rest,
                ..
            } => {
                if !sep_consumed {
                    return empty(
                        &mut state.input,
                        start_input,
                        &current_input,
                        "セパレータが空成功しました",
                    );
                }
                advance(
                    &mut current_input,
                    &mut any_committed,
                    &sep_rest,
                    sep_committed,
                );
            }
            Reply::Err {
                consumed: sep_consumed,
                committed: sep_committed,
                error: sep_error,
            } => {
                if sep_consumed || sep_committed {
                    return rejected(
                        &mut state.input,
                        start_input,
                        (sep_error, sep_consumed, sep_committed),
                        any_committed,
                    );
                } else {
                    return finish(
                        &mut state.input,
                        &start_input,
                        current_input,
                        values,
                        any_committed,
                        sep_error,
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
                    return empty(
                        &mut state.input,
                        start_input,
                        &current_input,
                        "繰り返し本体が空成功しました",
                    );
                }
                accept(
                    &mut values,
                    &mut current_input,
                    &mut any_committed,
                    value,
                    &rest,
                    committed,
                );
            }
            Reply::Err {
                consumed: item_consumed,
                committed: item_committed,
                error: item_error,
            } => {
                if item_consumed || item_committed {
                    return rejected(
                        &mut state.input,
                        start_input,
                        (item_error, item_consumed, item_committed),
                        any_committed,
                    );
                } else {
                    return missing(
                        &mut state.input,
                        start_input,
                        &current_input,
                        any_committed,
                        item_error,
                    );
                }
            }
        }
    }
}

#[inline(always)]
fn accept<T>(
    values: &mut Vec<T>,
    current_input: &mut Input,
    any_committed: &mut bool,
    value: T,
    rest: &Input,
    committed: bool,
) {
    values.push(value);
    *current_input = rest.clone();
    *any_committed = *any_committed || committed;
}

#[inline(always)]
fn advance(
    current_input: &mut Input,
    any_committed: &mut bool,
    sep_rest: &Input,
    sep_committed: bool,
) {
    *current_input = sep_rest.clone();
    *any_committed = *any_committed || sep_committed;
}

#[inline]
fn empty<T>(
    input: &mut Input,
    start_input: Input,
    current_input: &Input,
    message: &'static str,
) -> Reply<Vec<T>> {
    let err = ParseError::new(message, current_input.position());
    *input = start_input;
    Reply::Err {
        error: err,
        consumed: false,
        committed: false,
    }
}

#[inline]
fn rejected<T>(
    input: &mut Input,
    start_input: Input,
    rejected: Rejected,
    any_committed: bool,
) -> Reply<Vec<T>> {
    let (error, consumed, committed) = rejected;
    *input = start_input;
    Reply::Err {
        error,
        consumed,
        committed: committed || any_committed,
    }
}

#[inline]
fn absent<T>(
    input: &mut Input,
    start_input: Input,
    values: Vec<T>,
    _error: ParseError,
) -> Reply<Vec<T>> {
    *input = start_input.clone();
    Reply::Ok {
        value: values,
        span: empty_span(&start_input),
        consumed: false,
        committed: false,
        rest: start_input,
    }
}

#[inline]
fn finish<T>(
    input: &mut Input,
    start_input: &Input,
    current_input: Input,
    values: Vec<T>,
    any_committed: bool,
    _sep_error: ParseError,
) -> Reply<Vec<T>> {
    *input = current_input.clone();
    let span = span_from_inputs(start_input, &current_input);
    Reply::Ok {
        value: values,
        span,
        consumed: true,
        committed: any_committed,
        rest: current_input,
    }
}

#[inline]
fn missing<T>(
    input: &mut Input,
    start_input: Input,
    current_input: &Input,
    any_committed: bool,
    _item_error: ParseError,
) -> Reply<Vec<T>> {
    *input = start_input;
    let err = ParseError::new("区切りの後に要素が見つかりません", current_input.position());
    Reply::Err {
        error: err,
        consumed: true,
        committed: any_committed,
    }
}

#[cfg(test)]
mod tests;
