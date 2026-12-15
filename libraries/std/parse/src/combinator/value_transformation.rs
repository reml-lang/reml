//! Preserves parser IDs, transformation order, successful input, and failure replies using the necessary fields.
use super::{Input, Parser, Reply};

pub(super) fn build<T, U, F>(term: Parser<T>, f: F) -> Parser<U>
where
    T: Clone + Send + Sync + 'static,
    U: Clone + Send + Sync + 'static,
    F: Fn(T) -> U + Send + Sync + 'static,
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
                value: f(value),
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

fn restore_copy(input: &mut Input, source: &Input) {
    *input = source.clone();
}

#[cfg(test)]
mod tests;
