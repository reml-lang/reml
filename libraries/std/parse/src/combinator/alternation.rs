//! Controls callbacks, input, and flags for left-biased choice and backtracking.
use super::{Input, ParseError, Parser, Reply};
use reml_parse_plan::{render_diagnostics_human, ExecutionLimits, PlanDiagnostic};
use std::cmp::Ordering;

pub(super) fn choice<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    other: Parser<T>,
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
                if irreversible(consumed, committed) {
                    restore_owned(&mut state.input, start_input);
                    Reply::Err {
                        error,
                        consumed,
                        committed,
                    }
                } else {
                    if super::resource_budget::has_public_limits(&state.run_config) {
                        state.record_backtrack();
                    }
                    restore_copy(&mut state.input, &start_input);
                    match other.parse(state) {
                        Reply::Err {
                            error: other_error,
                            consumed: false,
                            committed: false,
                        } => {
                            Reply::Err {
                                error: merge_failures(
                                    error,
                                    other_error,
                                    state.resource_limit("max_expected_items").unwrap_or_else(
                                        || ExecutionLimits::default().max_expected_items,
                                    ),
                                ),
                                consumed: false,
                                committed: false,
                            }
                        }
                        terminal => terminal,
                    }
                }
            }
        }
    })
}

fn merge_failures(
    mut left: ParseError,
    right: ParseError,
    max_expected_items: usize,
) -> ParseError {
    match left.position.byte.cmp(&right.position.byte) {
        Ordering::Less => return right,
        Ordering::Greater => return left,
        Ordering::Equal => {}
    }
    left.expected_tokens.extend(right.expected_tokens);
    left.expected_tokens.sort_unstable();
    left.expected_tokens.dedup();
    left.expected_tokens.truncate(max_expected_items);
    if let Some(value) = left.extensions.get_mut("parse.plan.diagnostic") {
        if let Ok(mut diagnostic) = serde_json::from_value::<PlanDiagnostic>(value.clone()) {
            diagnostic.expected = left
                .expected_tokens
                .iter()
                .cloned()
                .map(Into::into)
                .collect();
            left.message = render_diagnostics_human(std::slice::from_ref(&diagnostic));
            *value = serde_json::to_value(diagnostic).expect("parse diagnostic serializes");
        }
    }
    left
}
pub(super) fn attempt<T: Clone + Send + Sync + 'static>(term: Parser<T>) -> Parser<T> {
    Parser::with_id(term.id, move |state| {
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
                    value,
                    span,
                    consumed,
                    committed,
                    rest,
                }
            }
            Reply::Err {
                error,
                consumed,
                committed,
            } => {
                if committed {
                    Reply::Err {
                        error,
                        consumed,
                        committed,
                    }
                } else {
                    if consumed || !super::resource_budget::has_public_limits(&state.run_config) {
                        state.record_backtrack();
                    }
                    restore_owned(&mut state.input, start_input);
                    Reply::Err {
                        error,
                        consumed: false,
                        committed: false,
                    }
                }
            }
        }
    })
}
fn irreversible(consumed: bool, committed: bool) -> bool {
    consumed || committed
}
fn restore_owned(input: &mut Input, start: Input) {
    *input = start;
}
fn restore_copy(input: &mut Input, source: &Input) {
    *input = source.clone();
}

#[cfg(test)]
mod tests;
