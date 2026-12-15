//! Builds a zero-width commit reply from a read-only input.
use super::*;

pub(super) fn build() -> Parser<()> {
    Parser::new(|state| reply(state.input()))
}
fn reply(input: &Input) -> Reply<()> {
    Reply::Ok {
        value: (),
        span: empty_span(input),
        consumed: false,
        committed: true,
        rest: input.clone(),
    }
}
#[cfg(test)]
mod tests;
