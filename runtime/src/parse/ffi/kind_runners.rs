//! Input ownership by parser kind, borrowed configuration, shared plan runs, and observation JSON.
use super::callback_host::RuntimePlanCallbackHost;
use super::lexer_output::lexer_output_from_ptr;
use super::runtime_plan_execution::{
    run_registered_byte_plan, run_registered_token_plan, runtime_observation_limits,
};
use super::{
    default_run_config, parse_error_into_ptr, reml_parse_parser_t, reml_parse_result_t,
    reml_parse_run_config_t, reml_string_t, runtime_plan_from_ptr, string_from_ptr_checked,
    string_value_from_str, RuntimePlanHandle,
};
use crate::{
    parse::combinator::{InputPosition, ParseError},
    run_config::RunConfig,
};
use reml_parse_plan::{
    execute_bytes_observed, execute_observed as execute_shared_observed, ObservationConfig,
    ObservedExecution,
};
use std::ffi::c_void;
#[export_name = "reml_std_parse_run_tokens"]
pub extern "C" fn reml_parse_run_tokens(
    parser: *mut reml_parse_parser_t,
    output: *const c_void,
    config: *const reml_parse_run_config_t,
) -> reml_parse_result_t {
    crate::callback::propagating(|| run_tokens(parser, output, config, false))
}

#[no_mangle]
pub extern "C" fn reml_std_parse_run_tokens_v1(
    parser: *mut reml_parse_parser_t,
    output: *const c_void,
    config: *const reml_parse_run_config_t,
) -> reml_parse_result_t {
    crate::callback::propagating(|| run_tokens(parser, output, config, true))
}

fn run_tokens(
    parser: *mut reml_parse_parser_t,
    output: *const c_void,
    config: *const reml_parse_run_config_t,
    keep_span: bool,
) -> reml_parse_result_t {
    if parser.is_null() || output.is_null() {
        return empty_result();
    }
    let Some(output) = lexer_output_from_ptr(output) else {
        return empty_result();
    };
    let config = unsafe { borrowed_config(&config) };
    run_registered_token_plan(parser, output.output(), config, keep_span).unwrap_or(empty_result())
}
#[export_name = "reml_std_parse_run_bytes"]
pub extern "C" fn reml_parse_run_bytes(
    parser: *mut reml_parse_parser_t,
    input: *mut c_void,
    config: *const reml_parse_run_config_t,
) -> reml_parse_result_t {
    crate::callback::propagating(|| {
        if parser.is_null() || input.is_null() {
            return empty_result();
        }
        let Ok(input) = (unsafe { crate::net_bytes_from_value(input) }) else {
            return invalid_binary_input();
        };
        let config = unsafe { borrowed_config(&config) };
        run_byte_input(parser, &input, config)
    })
}
fn run_byte_input(
    parser: *mut reml_parse_parser_t,
    input: &[u8],
    config: &RunConfig,
) -> reml_parse_result_t {
    run_registered_byte_plan(parser, input, config).unwrap_or(empty_result())
}
fn invalid_binary_input() -> reml_parse_result_t {
    reml_parse_result_t {
        value: std::ptr::null_mut(),
        diagnostics: parse_error_into_ptr(ParseError::new(
            "parse.binary.input_invalid",
            InputPosition {
                byte: 0,
                line: 1,
                column: 1,
            },
        ))
        .cast(),
    }
}
#[export_name = "reml_std_parse_observe"]
pub extern "C" fn reml_parse_observe(
    parser: *mut reml_parse_parser_t,
    input: reml_string_t,
    config: *const reml_parse_run_config_t,
) -> reml_string_t {
    let (Some(mut handle), Ok(input)) = (
        runtime_plan_from_ptr(parser),
        string_from_ptr_checked(&input),
    ) else {
        return string_value_from_str(
            r#"{"schema":"reml.std-parse-observation/1","error":"parse.observe.argument_invalid"}"#,
        );
    };
    let config = unsafe { borrowed_config(&config) };
    if config.require_eof {
        handle = handle.with_eof();
    }
    observe_text_input(&mut handle, &input, config)
}
fn observe_text_input(
    handle: &mut RuntimePlanHandle,
    input: &str,
    config: &RunConfig,
) -> reml_string_t {
    let (verify_limits, execution_limits) = runtime_observation_limits(handle, config);
    let plan = handle.plan().clone();
    let observed = execute_shared_observed(
        &plan,
        input,
        &verify_limits,
        &execution_limits,
        observation_config(),
        &mut RuntimePlanCallbackHost::from_handle(handle),
    );
    encode_observation(observed)
}
#[export_name = "reml_std_parse_observe_bytes"]
pub extern "C" fn reml_parse_observe_bytes(
    parser: *mut reml_parse_parser_t,
    input: *mut c_void,
    config: *const reml_parse_run_config_t,
) -> reml_string_t {
    let Some(mut handle) = runtime_plan_from_ptr(parser) else {
        return string_value_from_str(
            r#"{"schema":"reml.std-parse-observation/1","error":"parse.observe.argument_invalid"}"#,
        );
    };
    let Ok(input) = (unsafe { crate::net_bytes_from_value(input) }) else {
        return string_value_from_str(
            r#"{"schema":"reml.std-parse-observation/1","error":"parse.binary.input_invalid"}"#,
        );
    };
    let config = unsafe { borrowed_config(&config) };
    if config.require_eof {
        handle = handle.with_eof();
    }
    observe_byte_input(&mut handle, &input, config)
}
fn observe_byte_input(
    handle: &mut RuntimePlanHandle,
    input: &[u8],
    config: &RunConfig,
) -> reml_string_t {
    let (verify_limits, execution_limits) = runtime_observation_limits(handle, config);
    let plan = handle.plan().clone();
    let observed = execute_bytes_observed(
        &plan,
        input,
        &verify_limits,
        &execution_limits,
        observation_config(),
        &mut RuntimePlanCallbackHost::from_handle(handle),
    );
    encode_observation(observed)
}
// The caller keeps the native configuration alive while the returned reference is used.
unsafe fn borrowed_config(config: &*const reml_parse_run_config_t) -> &RunConfig {
    if config.is_null() {
        default_run_config()
    } else {
        unsafe { &*(*config as *const RunConfig) }
    }
}
fn empty_result() -> reml_parse_result_t {
    reml_parse_result_t {
        value: std::ptr::null_mut(),
        diagnostics: std::ptr::null_mut(),
    }
}
fn observation_config() -> ObservationConfig {
    ObservationConfig {
        trace: true,
        rule_timing: true,
        max_trace_events: 10_000,
    }
}
fn encode_observation(observed: Result<ObservedExecution, serde_json::Error>) -> reml_string_t {
    string_value_from_str(&observed.and_then(|value| serde_json::to_string(&value)).unwrap_or_else(|_| {
        r#"{"schema":"reml.std-parse-observation/1","error":"parse.observe.serialization_failed"}"#.into()
    }))
}
