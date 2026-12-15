//! Runs block synchronization parsers and manages depth, progress, input restoration, and termination.
use super::{span_from_inputs, Input, ParseError, Parser, Reply, Span};

pub(super) fn build(open: Parser<()>, close: Parser<()>) -> Parser<()> {
    Parser::new(move |state| {
        let start_input = state.input().clone();
        let mut cursor = start_input.clone();
        let mut depth = 0usize;
        loop {
            restore(&mut state.input, &cursor);
            if state.public_budget_exceeded(
                "parse.resource.recovery_scan_limit",
                "max_recovery_scan",
                cursor
                    .byte_offset()
                    .saturating_sub(start_input.byte_offset()),
            ) {
                let error = state.budget_error.clone().expect("recovery scan exceeded");
                return reject(&mut state.input, start_input, error, (false, true));
            }
            match open.parse(state) {
                Reply::Ok { rest, consumed, .. } => {
                    if !progressed(&cursor, &rest, consumed) {
                        return reject(
                            &mut state.input,
                            start_input,
                            stalled(&cursor),
                            (false, false),
                        );
                    }
                    depth = depth.saturating_add(1);
                    cursor = rest.clone();
                    continue;
                }
                Reply::Err {
                    error,
                    consumed,
                    committed,
                } => {
                    if consumed || committed {
                        return reject(&mut state.input, start_input, error, (consumed, committed));
                    }
                }
            }
            restore(&mut state.input, &cursor);
            match close.parse(state) {
                Reply::Ok { rest, consumed, .. } => {
                    if !progressed(&cursor, &rest, consumed) {
                        return reject(
                            &mut state.input,
                            start_input,
                            stalled(&cursor),
                            (false, false),
                        );
                    }
                    if closes(&mut depth) {
                        let span = commit_span(&mut state.input, &start_input, &rest);
                        return Reply::Ok {
                            value: (),
                            span,
                            consumed: true,
                            committed: false,
                            rest,
                        };
                    }
                    cursor = rest.clone();
                    continue;
                }
                Reply::Err {
                    error,
                    consumed,
                    committed,
                } => {
                    if consumed || committed {
                        return reject(&mut state.input, start_input, error, (consumed, committed));
                    }
                }
            }
            if cursor.is_empty() {
                return reject(
                    &mut state.input,
                    start_input,
                    missing(&cursor),
                    (false, false),
                );
            }
            if let Some(next) = advance(&cursor) {
                cursor = next;
            } else {
                return reject(
                    &mut state.input,
                    start_input,
                    missing(&cursor),
                    (false, false),
                );
            }
        }
    })
}
fn progressed(cursor: &Input, rest: &Input, consumed: bool) -> bool {
    consumed && cursor.byte_offset() != rest.byte_offset()
}
fn closes(depth: &mut usize) -> bool {
    if *depth == 0 {
        true
    } else {
        *depth = depth.saturating_sub(1);
        *depth == 0
    }
}
fn restore(input: &mut Input, source: &Input) {
    *input = source.clone();
}
fn commit_span(input: &mut Input, start: &Input, rest: &Input) -> Span {
    let span = span_from_inputs(start, rest);
    restore(input, rest);
    span
}
fn reject(input: &mut Input, start: Input, error: ParseError, flags: (bool, bool)) -> Reply<()> {
    *input = start;
    Reply::Err {
        error,
        consumed: flags.0,
        committed: flags.1,
    }
}
fn stalled(cursor: &Input) -> ParseError {
    ParseError::new("panic_block が空成功しました", cursor.position())
}
fn missing(cursor: &Input) -> ParseError {
    ParseError::new(
        "panic_block が同期点を見つけられませんでした",
        cursor.position(),
    )
}
fn advance(cursor: &Input) -> Option<Input> {
    if let Some((idx, ch)) = cursor.remaining().char_indices().next() {
        let step = ch.len_utf8().max(1);
        Some(cursor.advance(idx + step))
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
