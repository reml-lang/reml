//! Restores the input after success and updates failure messages and expected tokens using the label.
use super::{Input, ParseError, Parser, Reply};

#[inline]
pub(super) fn build<T: Clone + Send + Sync + 'static>(
    label: String,
    parser: Parser<T>,
) -> Parser<T> {
    Parser::new(move |state| match parser.parse(state) {
        Reply::Ok {
            value,
            span,
            consumed,
            committed,
            rest,
        } => {
            restore(&mut state.input, &rest);
            Reply::Ok {
                value,
                span,
                consumed,
                committed,
                rest,
            }
        }
        Reply::Err {
            mut error,
            consumed,
            committed,
        } => {
            rewrite(&mut error, &label);
            Reply::Err {
                error,
                consumed,
                committed,
            }
        }
    })
}

#[inline]
fn restore(input: &mut Input, rest: &Input) {
    *input = rest.clone();
}

#[inline]
fn rewrite(error: &mut ParseError, label: &String) {
    error.message = label.clone();
    if !error.expected_tokens.contains(label) {
        error.expected_tokens.push(label.clone());
    }
}

#[cfg(test)]
mod tests;
