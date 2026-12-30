//! Typed limits, EOF policy, and configuration and result ownership for the portable runner.
use super::result_records::make_partial_result_record;
use super::run_config::{
    clone_run_config, reml_parse_run_config_default, reml_parse_run_config_release,
    reml_parse_run_config_with_limits,
};
use super::{
    parse_error_into_ptr, reml_parse_parser_t, reml_parse_result_t, reml_parse_run,
    reml_parse_run_config_t, reml_parse_run_partial, reml_string_t, string_from_ptr,
};
use crate::parse::combinator::{InputPosition, ParseError};
use std::ffi::c_void;
fn invalid_runner_limits() -> reml_parse_result_t {
    let error = ParseError::new(
        "parse limits carrier is required",
        InputPosition {
            byte: 0,
            line: 1,
            column: 1,
        },
    )
    .with_code("parse.plan.resource_limit_invalid");
    reml_parse_result_t {
        value: std::ptr::null_mut(),
        diagnostics: parse_error_into_ptr(error) as *mut c_void,
    }
}

/// Runs the portable parser with EOF required.
#[export_name = "reml_std_parse_parse_all_v1"]
pub extern "C" fn reml_parse_parse_all_v1(
    parser: *mut reml_parse_parser_t,
    input: reml_string_t,
    limits: *const c_void,
) -> reml_parse_result_t {
    crate::callback::propagating(|| {
        let config = configured_limits(limits);
        if config.is_null() {
            return invalid_runner_limits();
        }
        run_all_with_config(parser, &input, config)
    })
}
fn run_all_with_config(
    parser: *mut reml_parse_parser_t,
    input: &reml_string_t,
    config: *mut reml_parse_run_config_t,
) -> reml_parse_result_t {
    let mut strict = clone_run_config(config);
    strict.require_eof = true;
    let result = reml_parse_run(
        parser,
        input,
        std::ptr::addr_of!(strict).cast::<reml_parse_run_config_t>(),
    );
    unsafe { reml_parse_run_config_release(config) };
    result
}
/// Runs the portable parser without requiring EOF and preserves the unconsumed suffix.
#[export_name = "reml_std_parse_parse_prefix_v1"]
pub extern "C" fn reml_parse_parse_prefix_v1(
    parser: *mut reml_parse_parser_t,
    input: reml_string_t,
    limits: *const c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        let input_text = string_from_ptr(&input);
        let config = configured_limits(limits);
        if config.is_null() {
            return make_partial_result_record(invalid_runner_limits(), &input_text, None);
        }
        run_prefix_with_config(parser, &input, config)
    })
}
fn run_prefix_with_config(
    parser: *mut reml_parse_parser_t,
    input: &reml_string_t,
    config: *mut reml_parse_run_config_t,
) -> *mut c_void {
    let result = reml_parse_run_partial(parser, input, config);
    unsafe { reml_parse_run_config_release(config) };
    result
}
fn configured_limits(limits: *const c_void) -> *mut reml_parse_run_config_t {
    reml_parse_run_config_with_limits(reml_parse_run_config_default(), limits)
}
