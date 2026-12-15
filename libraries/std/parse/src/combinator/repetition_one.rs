//! Builds one-or-more repetition and handles minimum-count diagnostics and input restoration.
use super::{Input, ParseError, Parser, Reply};

pub(super) fn build<T>(term: Parser<T>) -> Parser<Vec<T>>
where
    T: Clone + Send + Sync + 'static,
{
    Parser::new(move |state| {
        let start_input = state.input().clone();
        match term.clone().many().parse(state) {
            Reply::Ok {
                value,
                consumed,
                committed,
                rest,
                span,
            } => {
                if value.is_empty() {
                    restore_owned(&mut state.input, start_input);
                    let err = minimum(&state.input);
                    Reply::Err {
                        error: err,
                        consumed: false,
                        committed: false,
                    }
                } else {
                    restore_copy(&mut state.input, &rest);
                    Reply::Ok {
                        value,
                        span,
                        consumed,
                        committed,
                        rest,
                    }
                }
            }
            err @ Reply::Err { .. } => err,
        }
    })
}

fn minimum(input: &Input) -> ParseError {
    ParseError::new("1 回以上の繰り返しが必要です", input.position())
}

fn restore_owned(input: &mut Input, source: Input) {
    *input = source;
}

fn restore_copy(input: &mut Input, source: &Input) {
    *input = source.clone();
}

#[cfg(test)]
mod tests;
