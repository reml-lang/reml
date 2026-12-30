//! Partial runner budgets, plan selection, state lifetimes, diagnostic priority, and owned results.
use super::{
    default_run_config, input_budget_failure, make_partial_result_record,
    materialize_parse_result_value, parse_error_into_ptr, parser_from_ptr, reml_parse_parser_t,
    reml_parse_result_t, reml_parse_run_config_t, reml_string_t, run_registered_plan_with_offset,
    string_from_ptr, FfiParser,
};
use crate::{
    parse::combinator::{ParseError, ParseState, Reply},
    run_config::RunConfig,
};
use std::ffi::c_void;
/// Parses without requiring EOF and returns the unconsumed Input on success.
#[export_name = "reml_std_parse_run_partial"]
pub extern "C" fn reml_parse_run_partial(
    parser: *mut reml_parse_parser_t,
    input: *const reml_string_t,
    config: *const reml_parse_run_config_t,
) -> *mut c_void {
    crate::callback::propagating(|| {
        let Some(parser_value) = parser_from_ptr(parser) else {
            return make_partial_result_record(
                reml_parse_result_t {
                    value: std::ptr::null_mut(),
                    diagnostics: std::ptr::null_mut(),
                },
                "",
                None,
            );
        };
        let input = string_from_ptr(input);
        let config = if config.is_null() {
            default_run_config()
        } else {
            unsafe { &*(config as *const RunConfig) }
        };
        if let Some((result, offset)) =
            run_registered_plan_with_offset(parser, &input, config, true)
        {
            let consumed_offset = (!result.value.is_null()).then_some(offset);
            return make_partial_result_record(result, &input, consumed_offset);
        }
        if let Some(failure) = input_budget_failure(&input, config) {
            return make_partial_result_record(failure, &input, None);
        }

        run_legacy_partial(&parser_value, &input, config)
    })
}
fn run_legacy_partial(parser_value: &FfiParser, input: &str, config: &RunConfig) -> *mut c_void {
    let mut partial_config = super::runtime_plan_execution::legacy_execution_config(config);
    partial_config.require_eof = false;
    let mut state = ParseState::new(input, partial_config);
    let (value, offset, mut diagnostic) = parse_partial_value(parser_value, &mut state);
    select_partial_diagnostic(&mut state, &mut diagnostic);
    let diagnostics = encode_partial_diagnostic(diagnostic);
    let result = reml_parse_result_t { value, diagnostics };
    let consumed_offset = (!value.is_null()).then_some(offset);
    make_partial_result_record(result, input, consumed_offset)
}
fn parse_partial_value(
    parser_value: &FfiParser,
    state: &mut ParseState,
) -> (*mut c_void, usize, Option<ParseError>) {
    let reply = parser_value.parse(state);
    if let Some(error) = state.take_budget_error() {
        return (std::ptr::null_mut(), 0, Some(error));
    }
    match reply {
        Reply::Ok { value, rest, .. } => (
            materialize_parse_result_value(value),
            rest.position().byte,
            None,
        ),
        Reply::Err { error, .. } => (std::ptr::null_mut(), 0, Some(error)),
    }
}
fn select_partial_diagnostic(state: &mut ParseState, diagnostic: &mut Option<ParseError>) {
    if diagnostic.is_none() {
        *diagnostic = state.take_diagnostics().into_iter().next();
    }
}
fn encode_partial_diagnostic(diagnostic: Option<ParseError>) -> *mut c_void {
    diagnostic
        .map(parse_error_into_ptr)
        .unwrap_or(std::ptr::null_mut()) as *mut c_void
}

#[cfg(test)]
pub(super) fn run_partial_success(
    parser: *mut reml_parse_parser_t,
    input: &reml_string_t,
    config: *const reml_parse_run_config_t,
) -> reml_parse_result_t {
    use super::{dec_ref, field_ptr, inc_ref};

    let partial = reml_parse_run_partial(parser, input, config);
    let result = field_ptr(partial, 1);
    assert!(field_ptr(result, 1).is_null());
    let value = field_ptr(result, 4);
    assert!(!value.is_null());
    unsafe {
        inc_ref(value);
        dec_ref(partial);
    }
    reml_parse_result_t {
        value,
        diagnostics: std::ptr::null_mut(),
    }
}
