//! Restores the input and clones the value for a non-consuming lookahead Reply.
use super::{Input, Parser, Reply};

#[inline]
pub(super) fn build<T: Clone + Send + Sync + 'static>(term: Parser<T>) -> Parser<T> {
    Parser::new(move |state| {
        let start_input = state.input().clone();
        match term.parse(state) {
            Reply::Ok { value, span, .. } => {
                restore(&mut state.input, &start_input);
                Reply::Ok {
                    value: copy(&value),
                    span,
                    consumed: false,
                    committed: false,
                    rest: start_input,
                }
            }
            Reply::Err {
                error, committed, ..
            } => {
                rewind(&mut state.input, start_input);
                Reply::Err {
                    error,
                    consumed: false,
                    committed,
                }
            }
        }
    })
}

#[inline]
fn restore(input: &mut Input, start_input: &Input) {
    *input = start_input.clone();
}

#[inline]
fn copy<T: Clone>(value: &T) -> T {
    value.clone()
}

#[inline]
fn rewind(input: &mut Input, start_input: Input) {
    *input = start_input;
}

#[cfg(test)]
mod tests;
