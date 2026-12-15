//! Resource settings, saturating counters, bound checks, and first budget diagnostic through field-level access.
use super::{Input, MemoKey, ParseError, ParseObserver, RunConfig, Value};
use crate::parse::ffi::{runtime_plan_execution::execution_limits, EFFECTIVE_PARSER_LIMITS};
use std::collections::HashSet;

pub(super) fn limit(config: &RunConfig, key: &str) -> Option<usize> {
    config
        .extensions
        .get(EFFECTIVE_PARSER_LIMITS)
        .and_then(|limits| limits.get(key))
        .or_else(|| config.extension("limits")?.get(key))
        .and_then(Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
}

pub(super) fn has_public_limits(config: &RunConfig) -> bool {
    config.extension(EFFECTIVE_PARSER_LIMITS).is_some()
}

pub(super) fn set_public_error(
    slot: &mut Option<ParseError>,
    config: &RunConfig,
    input: &Input,
    code: &'static str,
    key: &str,
    used: usize,
) {
    if slot.is_none() {
        let diagnostic =
            execution_limits(config).budget_diagnostic(code, key, used as u64, input.byte_offset());
        let message = reml_parse_plan::render_diagnostics_human(std::slice::from_ref(&diagnostic));
        *slot = Some(
            ParseError::new(message, input.position())
                .with_code(code)
                .with_extension(
                    "parse.plan.diagnostic",
                    serde_json::to_value(diagnostic).unwrap_or(Value::Null),
                ),
        );
    }
}

pub(super) fn set_error(
    slot: &mut Option<ParseError>,
    input: &Input,
    code: &'static str,
    message: String,
) {
    if slot.is_none() {
        *slot = Some(
            ParseError::new(message, input.position())
                .with_code(code)
                .with_extension("parser.resource", Value::String(code.into())),
        );
    }
}

fn increment(counter: &mut usize) {
    *counter = counter.saturating_add(1);
}

pub(super) fn record_backtrack(
    config: &RunConfig,
    input: &Input,
    counter: &mut usize,
    error: &mut Option<ParseError>,
    observer: &mut Option<ParseObserver>,
) {
    increment(counter);
    check_backtracks(config, input, *counter, error);
    if let Some(observer) = observer.as_mut() {
        observer.record_backtrack();
    }
}

fn check_backtracks(
    config: &RunConfig,
    input: &Input,
    count: usize,
    error: &mut Option<ParseError>,
) {
    if let Some(limit) = limit(config, "max_backtracks") {
        if count > limit {
            if has_public_limits(config) {
                set_public_error(
                    error,
                    config,
                    input,
                    "parser.budget.backtracks",
                    "max_backtracks",
                    count,
                );
                return;
            }
            set_error(
                error,
                input,
                "parser.budget.backtracks",
                format!("parser backtracks exceed configured limit ({limit})"),
            );
        }
    }
}

pub(super) fn enter_scope(
    config: &RunConfig,
    input: &Input,
    invocations: &mut usize,
    active: &HashSet<MemoKey>,
    error: &mut Option<ParseError>,
) -> Option<ParseError> {
    increment(invocations);
    if *invocations == 1 {
        check_input(config, input, error);
    }
    if has_public_limits(config)
        && limit(config, "max_steps").is_some_and(|limit| *invocations > limit)
    {
        set_public_error(
            error,
            config,
            input,
            "parse.resource.step_limit",
            "max_steps",
            *invocations,
        );
    }
    check_nodes(config, input, *invocations, error);
    check_depth(config, input, active, error);
    error.clone()
}

fn check_input(config: &RunConfig, input: &Input, error: &mut Option<ParseError>) {
    if let Some(limit) = limit(config, "max_input_bytes") {
        if input.remaining().len() > limit {
            set_error(
                error,
                input,
                "parser.budget.input_bytes",
                format!("parser input exceeds configured limit ({limit})"),
            );
        }
    }
}

fn check_nodes(config: &RunConfig, input: &Input, count: usize, error: &mut Option<ParseError>) {
    if let Some(limit) = limit(config, "max_ast_nodes") {
        if count > limit {
            if has_public_limits(config) {
                set_public_error(
                    error,
                    config,
                    input,
                    "parser.budget.ast_nodes",
                    "max_ast_nodes",
                    count,
                );
                return;
            }
            set_error(
                error,
                input,
                "parser.budget.ast_nodes",
                format!("parser node count exceeds configured limit ({limit})"),
            );
        }
    }
}

fn check_depth(
    config: &RunConfig,
    input: &Input,
    active: &HashSet<MemoKey>,
    error: &mut Option<ParseError>,
) {
    if let Some(limit) = limit(config, "max_depth") {
        if active.len() >= limit {
            if has_public_limits(config) {
                set_public_error(
                    error,
                    config,
                    input,
                    "parse.resource.depth_limit",
                    "max_depth",
                    active.len().saturating_add(1),
                );
                return;
            }
            set_error(
                error,
                input,
                "parser.budget.depth",
                format!("parser depth exceeds configured limit ({limit})"),
            );
        }
    }
}

#[cfg(test)]
mod tests;
