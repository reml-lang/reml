//! Builds negative lookahead, emits rejection diagnostics, restores input, and checks committed failure.
use super::{empty_span, Input, InputPosition, ParseError, Parser, Reply};

#[inline]
pub(super) fn build<T: Clone + Send + Sync + 'static>(term: Parser<T>) -> Parser<()> {
    Parser::new(move |state| {
        let start_input = state.input().clone();
        match term.parse(state) {
            Reply::Ok { span, .. } => {
                restore(&mut state.input, &start_input);
                let err = denied(span.start);
                Reply::Err {
                    error: err,
                    consumed: false,
                    committed: false,
                }
            }
            Reply::Err {
                consumed,
                committed,
                error,
            } => {
                restore(&mut state.input, &start_input);
                if irreversible(consumed, committed) {
                    Reply::Err {
                        error,
                        consumed,
                        committed,
                    }
                } else {
                    Reply::Ok {
                        value: (),
                        span: empty_span(&start_input),
                        consumed: false,
                        committed: false,
                        rest: start_input,
                    }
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
fn denied(position: InputPosition) -> ParseError {
    ParseError::new("後続禁止のパターンにマッチしました", position)
}

#[inline]
fn irreversible(consumed: bool, committed: bool) -> bool {
    consumed || committed
}

#[cfg(test)]
mod tests;
