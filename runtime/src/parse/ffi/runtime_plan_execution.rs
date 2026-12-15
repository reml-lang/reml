//! Registered plan execution order, inputs by parser kind, validation and execution budgets, and EOF policy.
use super::callback_host::RuntimePlanCallbackHost;
use super::plan_result_projection::project_runtime_plan_result;
use super::result_ownership::attach_parse_result_span;
use super::result_records::make_result_span;
use super::run_config::{ascii_whitespace_only, recovery_enabled};
use super::runtime_plans::runtime_plan_from_ptr;
use super::{reml_parse_parser_t, reml_parse_result_t, RuntimePlanHandle};
use crate::run_config::RunConfig;
use reml_parse_plan::lexer_engine::LexerOutput;
use reml_parse_plan::public_limits::{public_limit_key, PublicLimitValues, PublicLimits};
use reml_parse_plan::{
    execute as execute_shared_plan, execute_bytes as execute_shared_byte_plan, execute_rule_plan,
    execute_tokens as execute_shared_token_plan, ExecutionLimits as PlanExecutionLimits, InputKind,
    ParserPlan, RuleId, RuleParserPlan, VerifyLimits as PlanVerifyLimits, RULE_PLAN_FORMAT_VERSION,
};
use serde_json::Value;
use std::collections::BTreeSet;

fn verification_limits(has_callbacks: bool, has_values: bool) -> PlanVerifyLimits {
    let mut capabilities = BTreeSet::new();
    if has_callbacks {
        capabilities.insert("parse.callback.opaque".into());
    }
    if has_values {
        capabilities.insert("parse.value.opaque".into());
    }
    PlanVerifyLimits {
        capabilities,
        ..PlanVerifyLimits::default()
    }
}

pub(in crate::parse) fn execution_limits(config: &RunConfig) -> PlanExecutionLimits {
    let defaults = PlanExecutionLimits::default();
    let ceilings = PlanExecutionLimits {
        max_ast_nodes: defaults.max_repeat_items as u64,
        recovery_enabled: recovery_enabled(config),
        ascii_whitespace_only: ascii_whitespace_only(config),
        ..defaults
    };
    let read_settings = |namespace| -> PublicLimitValues {
        config
            .extension(namespace)
            .into_iter()
            .flatten()
            .filter_map(|(key, value)| {
                let key = public_limit_key(key)?;
                let value = value
                    .as_i64()
                    .map(i128::from)
                    .or_else(|| value.as_u64().map(i128::from));
                Some((key, value))
            })
            .collect()
    };
    let mut limits = PublicLimits::apply(
        &read_settings("typed_limits"),
        &read_settings("limits"),
        ceilings,
    );
    if limits.recovery_enabled {
        if let Some(limit) = config
            .extension("recover")
            .and_then(|value| value.get("max_diagnostics"))
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
        {
            limits.limit_recovery_diagnostics(limit);
        }
    }
    limits
}

pub(super) fn legacy_execution_config(config: &RunConfig) -> RunConfig {
    let limits = execution_limits(config);
    let mut config = config.clone();
    if let Some(policy) = limits.public_limits {
        config.extensions.insert(
            super::EFFECTIVE_PARSER_LIMITS.into(),
            policy
                .resolved
                .iter()
                .map(|(key, limit)| ((*key).into(), Value::from(limit.effective)))
                .collect(),
        );
    }
    config
}

fn prepare_rule_plan(
    handle: &RuntimePlanHandle,
    entry_rule: RuleId,
    require_eof: bool,
) -> RuleParserPlan {
    let mut rule_plan = RuleParserPlan {
        version: RULE_PLAN_FORMAT_VERSION,
        entry_rule,
        input_kind: InputKind::Text,
        plan: handle.plan().clone(),
        rules: handle.rules().clone(),
    };
    if require_eof {
        rule_plan.require_eof();
    }
    rule_plan
}

fn prepare_flat_plan(plan: &ParserPlan, require_eof: bool) -> ParserPlan {
    let mut plan = plan.clone();
    if require_eof {
        plan.require_eof();
    }
    plan
}

/// Runs the parser through the FFI and returns the result.
///
/// # Notes
///
/// - Uses the default configuration if `_config` is null.
/// - Stores only the first error in `diagnostics`.
pub(super) fn run_registered_plan(
    parser: *mut reml_parse_parser_t,
    input: &str,
    config: &RunConfig,
) -> Option<reml_parse_result_t> {
    run_registered_plan_with_offset(parser, input, config, false).map(|(result, _)| result)
}

pub(super) fn run_registered_plan_with_offset(
    parser: *mut reml_parse_parser_t,
    input: &str,
    config: &RunConfig,
    partial: bool,
) -> Option<(reml_parse_result_t, usize)> {
    let mut handle = runtime_plan_from_ptr(parser)?;
    let verify_limits =
        verification_limits(!handle.callbacks().is_empty(), !handle.values().is_empty());
    let execution_limits = execution_limits(config);
    if let Some(entry_rule) = handle.entry_rule().filter(|_| !handle.rules().is_empty()) {
        let rule_plan = prepare_rule_plan(&handle, entry_rule, config.require_eof && !partial);
        let result = execute_rule_plan(
            &rule_plan,
            input,
            &verify_limits,
            &execution_limits,
            &mut RuntimePlanCallbackHost::from_handle(&mut handle),
        );
        let offset = result.offset.min(input.len());
        return Some((
            project_runtime_plan_result(result, handle.values(), input),
            offset,
        ));
    }
    let plan = prepare_flat_plan(handle.plan(), config.require_eof && !partial);
    let result = execute_shared_plan(
        &plan,
        input,
        &verify_limits,
        &execution_limits,
        &mut RuntimePlanCallbackHost::from_handle(&mut handle),
    );
    let offset = result.offset.min(input.len());
    Some((
        project_runtime_plan_result(result, handle.values(), input),
        offset,
    ))
}

pub(super) fn run_registered_token_plan(
    parser: *mut reml_parse_parser_t,
    output: &LexerOutput,
    config: &RunConfig,
    keep_span: bool,
) -> Option<reml_parse_result_t> {
    let mut handle = runtime_plan_from_ptr(parser)?;
    let verify_limits =
        verification_limits(!handle.callbacks().is_empty(), !handle.values().is_empty());
    let execution_limits = execution_limits(config);
    let plan = prepare_flat_plan(handle.plan(), config.require_eof);
    let result = execute_shared_token_plan(
        &plan,
        output,
        &verify_limits,
        &execution_limits,
        &mut RuntimePlanCallbackHost::from_handle(&mut handle),
    );
    let offset = result.offset;
    let source = output.source();
    let result = project_runtime_plan_result(result, handle.values(), source);
    if keep_span && !result.value.is_null() {
        return Some(attach_parse_result_span(
            result,
            make_result_span(source, Some(offset)),
        ));
    }
    Some(result)
}

pub(super) fn run_registered_byte_plan(
    parser: *mut reml_parse_parser_t,
    input: &[u8],
    config: &RunConfig,
) -> Option<reml_parse_result_t> {
    let mut handle = runtime_plan_from_ptr(parser)?;
    let verify_limits =
        verification_limits(!handle.callbacks().is_empty(), !handle.values().is_empty());
    let execution_limits = execution_limits(config);
    let plan = prepare_flat_plan(handle.plan(), config.require_eof);
    let result = execute_shared_byte_plan(
        &plan,
        input,
        &verify_limits,
        &execution_limits,
        &mut RuntimePlanCallbackHost::from_handle(&mut handle),
    );
    let placeholder = "\0".repeat(input.len());
    Some(project_runtime_plan_result(
        result,
        handle.values(),
        &placeholder,
    ))
}

pub(super) fn runtime_observation_limits(
    handle: &RuntimePlanHandle,
    config: &RunConfig,
) -> (PlanVerifyLimits, PlanExecutionLimits) {
    (
        verification_limits(!handle.callbacks().is_empty(), !handle.values().is_empty()),
        execution_limits(config),
    )
}

#[cfg(test)]
#[path = "runtime_plan_execution_tests.rs"]
mod tests;
