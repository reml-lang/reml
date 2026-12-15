//! Builds a non-consuming failure with owned diagnostics from a borrowed input.
use super::{Input, ParseError, Parser, Reply};

#[inline]
pub(super) fn build<T: Clone + Send + Sync + 'static>(message: String) -> Parser<T> {
    Parser::new(move |state| Reply::Err {
        error: diagnostic(message.clone(), state.input()),
        consumed: false,
        committed: false,
    })
}

#[inline]
fn diagnostic(message: String, input: &Input) -> ParseError {
    ParseError::new(message, input.position())
}

#[cfg(test)]
mod tests;
