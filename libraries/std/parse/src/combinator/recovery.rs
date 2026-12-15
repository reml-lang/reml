//! Coordinates recovery search, rejection, diagnostics, limits, and resynchronization counts through their own fields.
use super::*;

pub(super) fn skip<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    until: Parser<()>,
    with: T,
) -> Parser<T> {
    build(
        term,
        until,
        with,
        RecoverMeta::collect(RecoverAction::Skip),
        None,
    )
}
pub(super) fn default_value<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    until: Parser<()>,
    with: T,
) -> Parser<T> {
    build(
        term,
        until,
        with,
        RecoverMeta::collect(RecoverAction::Default),
        None,
    )
}
pub(super) fn context<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    until: Parser<()>,
    message: impl Into<String>,
    with: T,
) -> Parser<T> {
    build(
        term,
        until,
        with,
        RecoverMeta::collect(RecoverAction::Context).with_context(message),
        None,
    )
}

pub(super) fn build<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    until: Parser<()>,
    with: T,
    meta: RecoverMeta,
    fixit: Option<ParseFixIt>,
) -> Parser<T> {
    Parser::new(move |state| {
        let start_input = state.input().clone();
        match term.parse(state) {
            ok @ Reply::Ok { .. } => ok,
            Reply::Err {
                error,
                consumed,
                committed,
            } => {
                let flags = (consumed, committed);
                if state.recover_config.mode != RecoverMode::Collect {
                    return reject(&mut state.input, start_input, error, flags);
                }
                if state.public_budget_exceeded(
                    "parse.resource.diagnostic_limit",
                    "max_diagnostics",
                    state.diagnostics.len().saturating_add(1),
                ) {
                    return reject(&mut state.input, start_input, error, flags);
                }

                restore_copy(&mut state.input, &start_input);
                let mut cursor = start_input.clone();
                loop {
                    restore_copy(&mut state.input, &cursor);
                    if state.public_budget_exceeded(
                        "parse.resource.recovery_scan_limit",
                        "max_recovery_scan",
                        cursor
                            .byte_offset()
                            .saturating_sub(start_input.byte_offset()),
                    ) {
                        return reject(&mut state.input, start_input, error, flags);
                    }
                    match until.parse(state) {
                        Reply::Ok {
                            rest,
                            consumed: until_consumed,
                            ..
                        } => {
                            if !until_consumed {
                                let err = empty_success(&cursor);
                                return reject(&mut state.input, start_input, err, (false, false));
                            }
                            if state.recover_limits_exceeded() {
                                return reject(&mut state.input, start_input, error, flags);
                            }
                            if diagnostic_limit(&state.recover_config, &state.diagnostics) {
                                return reject(&mut state.input, start_input, error, flags);
                            }

                            // Keep recovery metadata alive through cloning the value, including unwind if cloning panics.
                            let (_recover_meta, span) =
                                commit(state, &start_input, &cursor, &rest, &meta, &fixit, &error);
                            return Reply::Ok {
                                value: with.clone(),
                                span,
                                consumed: true,
                                committed: false,
                                rest,
                            };
                        }
                        Reply::Err {
                            consumed: until_consumed,
                            committed: until_committed,
                            error: until_err,
                        } => {
                            if until_consumed || until_committed {
                                return reject(
                                    &mut state.input,
                                    start_input,
                                    until_err,
                                    (true, until_committed),
                                );
                            }
                        }
                    }

                    if cursor.is_empty() {
                        return reject(&mut state.input, start_input, error, flags);
                    }

                    if let Some(advance) = step(&cursor) {
                        if charge(
                            &mut state.recover_resync_bytes,
                            state.recover_config.max_resync_bytes,
                            advance,
                        ) {
                            return reject(&mut state.input, start_input, error, flags);
                        }
                        cursor = cursor.advance(advance);
                    } else {
                        return reject(&mut state.input, start_input, error, flags);
                    }
                }
            }
        }
    })
}

pub(super) fn limits(config: &RecoverConfig, recoveries: usize, resync_bytes: usize) -> bool {
    if let Some(limit) = config.max_recoveries {
        if recoveries >= limit {
            return true;
        }
    }
    if let Some(limit) = config.max_resync_bytes {
        if resync_bytes >= limit {
            return true;
        }
    }
    false
}

pub(super) fn sync_token(tokens: &[String], start: &Input, end: &Input) -> Option<String> {
    let consumed_bytes = end.byte_offset().saturating_sub(start.byte_offset());
    let consumed = start.remaining().get(..consumed_bytes)?;
    if tokens.is_empty() {
        return Some(consumed.to_string());
    }
    if tokens.iter().any(|token| token == consumed) {
        return Some(consumed.to_string());
    }
    tokens
        .iter()
        .find(|token| consumed.starts_with(token.as_str()))
        .cloned()
        .or_else(|| Some(consumed.to_string()))
}

fn commit(
    state: &mut ParseState,
    start_input: &Input,
    cursor: &Input,
    rest: &Input,
    meta: &RecoverMeta,
    fixit: &Option<ParseFixIt>,
    error: &ParseError,
) -> (RecoverMeta, Span) {
    let sync = state.match_sync_token(cursor, rest);
    let recover_meta = meta.clone().with_sync(sync);
    let diagnostic = diagnostic(error, &recover_meta, fixit, state.recover_config.notes);
    state.push_diagnostic(diagnostic);
    restore_copy(&mut state.input, rest);
    state.record_recovery();
    mark(&mut state.recoveries, &mut state.recovered);
    let span = span_from_inputs(start_input, rest);
    (recover_meta, span)
}

fn restore_copy(input: &mut Input, source: &Input) {
    *input = source.clone();
}
fn reject<T>(input: &mut Input, start: Input, error: ParseError, flags: (bool, bool)) -> Reply<T> {
    *input = start;
    Reply::Err {
        error,
        consumed: flags.0,
        committed: flags.1,
    }
}
fn empty_success(cursor: &Input) -> ParseError {
    ParseError::new("recover until が空成功しました", cursor.position())
}
fn diagnostic_limit(config: &RecoverConfig, diagnostics: &[ParseError]) -> bool {
    if let Some(limit) = config.max_diagnostics {
        if diagnostics.len() >= limit {
            return true;
        }
    }
    false
}
fn diagnostic(
    error: &ParseError,
    recover_meta: &RecoverMeta,
    fixit: &Option<ParseFixIt>,
    notes: bool,
) -> ParseError {
    let mut diagnostic = error.clone().with_recover(recover_meta.clone());
    if let Some(fixit) = fixit.clone() {
        diagnostic = diagnostic.with_fixit(fixit);
    }
    if notes {
        if let Some(context) = recover_meta.context.as_ref() {
            diagnostic = diagnostic.with_note(context.clone());
        }
    }
    diagnostic
}
fn mark(recoveries: &mut usize, recovered: &mut bool) {
    *recoveries = recoveries.saturating_add(1);
    *recovered = true;
}
fn step(cursor: &Input) -> Option<usize> {
    if let Some((idx, ch)) = cursor.remaining().char_indices().next() {
        let step = ch.len_utf8().max(1);
        Some(idx + step)
    } else {
        None
    }
}
fn charge(bytes: &mut usize, limit: Option<usize>, advance: usize) -> bool {
    *bytes = bytes.saturating_add(advance);
    if let Some(limit) = limit {
        if *bytes >= limit {
            return true;
        }
    }
    false
}
#[cfg(test)]
mod tests;

#[cfg(test)]
mod entries_tests;

// Selects the panic entry point's Skip payload without borrowing a child parser or State.
pub(super) fn panic_sync<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    until: Parser<()>,
    with: T,
) -> Parser<T> {
    build(
        term,
        until,
        with,
        RecoverMeta::collect(RecoverAction::Skip).with_context("panic"),
        None,
    )
}
pub(super) fn panic_block<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    sync: Parser<()>,
    with: T,
) -> Parser<T> {
    build(
        term,
        sync,
        with,
        RecoverMeta::collect(RecoverAction::Skip).with_context("panic_block"),
        None,
    )
}
