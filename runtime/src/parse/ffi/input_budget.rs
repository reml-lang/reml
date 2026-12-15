//! Read-only input byte limits, pure diagnostic construction, and native ownership.
use super::error_ownership::parse_error_into_ptr;
use super::plan_result_projection::project_diagnostic;
use super::reml_parse_result_t;
use super::runtime_plan_execution::execution_limits;
use crate::run_config::RunConfig;
use std::ffi::c_void;
pub(super) fn input_budget_failure(input: &str, config: &RunConfig) -> Option<reml_parse_result_t> {
    let limits = execution_limits(config);
    let failure = limits
        .configuration_failure()
        .or_else(|| limits.input_failure(input.len()))?;
    let diagnostic = failure.diagnostics.into_iter().next()?;
    let error = project_diagnostic(&diagnostic, 0, input);
    Some(reml_parse_result_t {
        value: std::ptr::null_mut(),
        diagnostics: parse_error_into_ptr(error) as *mut c_void,
    })
}

#[cfg(test)]
#[path = "input_budget_tests.rs"]
mod tests;
