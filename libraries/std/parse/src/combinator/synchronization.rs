//! Coordinates synchronization search and its progress, input restoration, and diagnostic fields.
use super::*;

pub(super) fn build(sync: Parser<()>) -> Parser<()> {
    Parser::new(move |state| {
        let start_input = state.input().clone();
        let mut cursor = start_input.clone();
        loop {
            restore_copy(&mut state.input, &cursor);
            match sync.parse(state) {
                Reply::Ok {
                    rest, consumed: _, ..
                } => {
                    let progressed = progressed(&start_input, &rest);
                    if !progressed {
                        let err = empty_success(&cursor);
                        return reject(&mut state.input, start_input, err, false, false);
                    }
                    let span = accept(&mut state.input, &start_input, &rest);
                    return Reply::Ok {
                        value: (),
                        span,
                        consumed: true,
                        committed: false,
                        rest,
                    };
                }
                Reply::Err {
                    error,
                    consumed,
                    committed,
                } => {
                    if consumed || committed {
                        return reject(&mut state.input, start_input, error, consumed, committed);
                    }
                }
            }

            if cursor.is_empty() {
                let err = missing(&cursor);
                return reject(&mut state.input, start_input, err, false, false);
            }

            if let Some(next) = advance(&cursor) {
                cursor = next;
            } else {
                let err = missing(&cursor);
                return reject(&mut state.input, start_input, err, false, false);
            }
        }
    })
}

fn restore_copy(input: &mut Input, cursor: &Input) {
    *input = cursor.clone();
}
fn rewind(input: &mut Input, start: Input) {
    *input = start;
}
fn reject(
    input: &mut Input,
    start: Input,
    error: ParseError,
    consumed: bool,
    committed: bool,
) -> Reply<()> {
    rewind(input, start);
    Reply::Err {
        error,
        consumed,
        committed,
    }
}
fn progressed(start: &Input, rest: &Input) -> bool {
    start.byte_offset() != rest.byte_offset()
}
fn accept(input: &mut Input, start: &Input, rest: &Input) -> Span {
    let span = span_from_inputs(start, rest);
    *input = rest.clone();
    span
}
fn empty_success(cursor: &Input) -> ParseError {
    ParseError::new("sync_to が空成功しました", cursor.position())
}
fn missing(cursor: &Input) -> ParseError {
    ParseError::new(
        "sync_to が同期点を見つけられませんでした",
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
