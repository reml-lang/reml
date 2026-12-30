//! Borrowed configuration, plan selection, legacy combinator execution, and ABI result projection for text.
use super::result_ownership::attach_parse_result_span;
use super::result_records::make_result_span;
use super::{
    default_run_config, input_budget_failure, make_span, materialize_parse_result_value,
    parse_error_into_ptr, parser_from_ptr, reml_get_type_tag, reml_parse_parser_t,
    reml_parse_result_t, reml_parse_run_config_t, reml_string_t, run_registered_plan_with_offset,
    string_from_ptr, FfiParser, ParseValue,
};
use crate::{
    parse::combinator::{self, ParseResult},
    run_config::RunConfig,
};
use std::{borrow::Cow, ffi::c_void};
#[export_name = "reml_std_parse_run"]
pub extern "C" fn reml_parse_run(
    _parser: *mut reml_parse_parser_t,
    _input: *const reml_string_t,
    _config: *const reml_parse_run_config_t,
) -> reml_parse_result_t {
    crate::callback::propagating(|| run_text(_parser, _input, _config, false))
}

/// Runs text for the compiler with a span attached to the individual result owner.
#[no_mangle]
pub extern "C" fn reml_private_parse_run_with_span_v1(
    parser: *mut reml_parse_parser_t,
    input: *const reml_string_t,
    config: *const reml_parse_run_config_t,
) -> reml_parse_result_t {
    crate::callback::propagating(|| run_text(parser, input, config, true))
}

fn run_text(
    _parser: *mut reml_parse_parser_t,
    _input: *const reml_string_t,
    _config: *const reml_parse_run_config_t,
    keep_span: bool,
) -> reml_parse_result_t {
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => {
            return reml_parse_result_t {
                value: std::ptr::null_mut(),
                diagnostics: std::ptr::null_mut(),
            }
        }
    };
    let input = string_from_ptr(_input);
    let config = if _config.is_null() {
        default_run_config()
    } else {
        unsafe { &*(_config as *const RunConfig) }
    };
    let config = if config.require_eof {
        Cow::Borrowed(config)
    } else {
        Cow::Owned(RunConfig {
            require_eof: true,
            ..config.clone()
        })
    };
    if let Some((result, offset)) = run_registered_plan_with_offset(_parser, &input, &config, false)
    {
        if keep_span && !result.value.is_null() {
            return attach_parse_result_span(result, make_result_span(&input, Some(offset)));
        }
        return result;
    }
    if let Some(failure) = input_budget_failure(&input, &config) {
        return failure;
    }
    run_legacy_text(&parser, &input, &config, keep_span)
}
fn run_legacy_text(
    parser: &FfiParser,
    input: &str,
    config: &RunConfig,
    keep_span: bool,
) -> reml_parse_result_t {
    if std::env::var("REML_PARSE_DEBUG_CST").is_ok() {
        eprintln!("[reml_parse_run] before combinator");
    }
    let config = super::runtime_plan_execution::legacy_execution_config(config);
    let result = combinator::run(parser, input, &config);
    if std::env::var("REML_PARSE_DEBUG_CST").is_ok() {
        eprintln!(
            "[reml_parse_run] after combinator value={} diagnostics={}",
            result.value.is_some(),
            result.diagnostics.len()
        );
    }
    project_legacy_text_result(result, keep_span)
}
fn project_legacy_text_result(
    result: ParseResult<ParseValue>,
    keep_span: bool,
) -> reml_parse_result_t {
    let diagnostics = first_legacy_diagnostic(&result);
    log_legacy_failure(&result);
    let value = match result.value {
        Some(value) => materialize_parse_result_value(value),
        None => std::ptr::null_mut(),
    };
    log_legacy_value_tag(value);
    let native = reml_parse_result_t { value, diagnostics };
    if keep_span && !value.is_null() {
        if let Some(span) = result.span {
            return attach_parse_result_span(
                native,
                make_span(
                    span.start.byte as i64,
                    span.start.line as i64,
                    span.start.column as i64,
                    span.end.byte as i64,
                    span.end.line as i64,
                    span.end.column as i64,
                ),
            );
        }
    }
    native
}
fn first_legacy_diagnostic(result: &ParseResult<ParseValue>) -> *mut c_void {
    result
        .diagnostics
        .first()
        .cloned()
        .map(parse_error_into_ptr)
        .unwrap_or(std::ptr::null_mut()) as *mut c_void
}
fn log_legacy_failure(result: &ParseResult<ParseValue>) {
    if result.value.is_none() && std::env::var("REML_PARSE_DEBUG").is_ok() {
        if let Some(error) = result.diagnostics.first() {
            eprintln!(
                "[reml_parse_run] error at {}:{}:{}: {} (expected: {:?})",
                error.position.byte,
                error.position.line,
                error.position.column,
                error.message,
                error.expected_tokens
            );
        } else {
            eprintln!("[reml_parse_run] error: diagnostics empty");
        }
    }
}
fn log_legacy_value_tag(value: *mut c_void) {
    if std::env::var("REML_PARSE_DEBUG_TAG").is_ok() && !value.is_null() {
        let tag = unsafe { reml_get_type_tag(value) };
        eprintln!("[reml_parse_run] value ptr={:?} tag={}", value, tag);
    }
}
