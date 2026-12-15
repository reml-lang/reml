//! Delegates a cut under the same ID, restores the success input, and commits failures.
use super::{Input, Parser, Reply};

pub(super) fn build<T>(term: Parser<T>) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    Parser::with_id(term.id, move |state| match term.parse(state) {
        Reply::Ok {
            value,
            span,
            consumed,
            committed,
            rest,
        } => {
            restore_copy(&mut state.input, &rest);
            Reply::Ok {
                value,
                span,
                consumed,
                committed,
                rest,
            }
        }
        Reply::Err {
            error,
            consumed,
            committed: _,
        } => Reply::Err {
            error,
            consumed,
            committed: true,
        },
    })
}

fn restore_copy(input: &mut Input, rest: &Input) {
    *input = rest.clone();
}

#[cfg(test)]
mod tests;
