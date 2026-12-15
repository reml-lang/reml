//! Delegates optional parsing to its child, including None success and input restoration.
use super::{empty_span, Input, Parser, Reply};

pub(super) fn build<T>(term: Parser<T>) -> Parser<Option<T>>
where
    T: Clone + Send + Sync + 'static,
{
    Parser::new(move |state| {
        let start_input = state.input().clone();
        match term.parse(state) {
            Reply::Ok {
                value,
                span,
                consumed,
                committed,
                rest,
            } => {
                restore_copy(&mut state.input, &rest);
                Reply::Ok {
                    value: Some(value),
                    span,
                    consumed,
                    committed,
                    rest,
                }
            }
            Reply::Err {
                consumed,
                committed,
                error,
            } => {
                if consumed || committed {
                    restore_owned(&mut state.input, start_input);
                    Reply::Err {
                        error,
                        consumed,
                        committed,
                    }
                } else {
                    missing(&mut state.input, start_input)
                }
            }
        }
    })
}

fn missing<T>(input: &mut Input, start: Input) -> Reply<Option<T>> {
    restore_copy(input, &start);
    Reply::Ok {
        value: None,
        span: empty_span(&start),
        consumed: false,
        committed: false,
        rest: start,
    }
}

fn restore_owned(input: &mut Input, start: Input) {
    *input = start;
}

fn restore_copy(input: &mut Input, source: &Input) {
    *input = source.clone();
}

#[cfg(test)]
mod tests;
