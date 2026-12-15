//! Borrows the fields needed for insertion recovery, diagnostics, input restoration, and counts.
use super::{
    empty_span, recovery, Input, ParseError, ParseFixIt, Parser, RecoverAction, RecoverConfig,
    RecoverMeta, RecoverMode, Reply,
};

pub(super) fn build<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    token: String,
    with: T,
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
                restore(&mut state.input, &start_input);
                if (state.recover_config.mode == RecoverMode::Collect
                    && state.public_budget_exceeded(
                        "parse.resource.diagnostic_limit",
                        "max_diagnostics",
                        state.diagnostics.len().saturating_add(1),
                    ))
                    || !permitted(
                        &state.recover_config,
                        state.recoveries,
                        state.recover_resync_bytes,
                        state.diagnostics.len(),
                    )
                {
                    return Reply::Err {
                        error,
                        consumed,
                        committed,
                    };
                }
                let diagnostic = diagnostic(error, &token);
                state.push_diagnostic(diagnostic);
                state.record_recovery();
                mark(&mut state.recoveries, &mut state.recovered);
                Reply::Ok {
                    value: with.clone(),
                    span: empty_span(&start_input),
                    consumed: false,
                    committed: false,
                    rest: start_input,
                }
            }
        }
    })
}
fn restore(input: &mut Input, start: &Input) {
    *input = start.clone();
}
fn permitted(
    config: &RecoverConfig,
    recoveries: usize,
    bytes: usize,
    diagnostic_count: usize,
) -> bool {
    !(config.mode != RecoverMode::Collect
        || recovery::limits(config, recoveries, bytes)
        || config
            .max_diagnostics
            .is_some_and(|limit| diagnostic_count >= limit))
}
fn diagnostic(error: ParseError, token: &str) -> ParseError {
    let recover = RecoverMeta::collect(RecoverAction::Insert).with_inserted(token.to_owned());
    error
        .with_recover(recover)
        .with_fixit(ParseFixIt::InsertToken {
            token: token.to_owned(),
        })
}
fn mark(recoveries: &mut usize, recovered: &mut bool) {
    *recoveries = recoveries.saturating_add(1);
    *recovered = true;
}
#[cfg(test)]
mod tests;
