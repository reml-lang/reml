//! Public complete-input entry points, validation before evaluation, entry callbacks, and result construction.
//! The existing stream owns stream state, and `Evaluator` is the sole owner of evaluation state.

use crate::{
    lexer_engine, lexical_diagnostics, stream, verify, verify_input_kind, verify_rule_plan,
    ByteSpan, CallbackError, CallbackHost, CallbackRef, DiagnosticCause, DiagnosticSeverity,
    Evaluator, ExecutionInput, ExecutionLimits, ExecutionMetrics, InputKind, LayoutRuntimeState,
    NodeId, ParserPlan, ParserRule, PlanDiagnostic, PlanEnvelope, PlanNode, PlanStatus, PlanValue,
    Reply, RuleParserPlan, ValueKind, VerifyLimits, ACTIVE_OBSERVATION, REPORT_SCHEMA,
};
use smallvec::SmallVec;
use std::{borrow::Cow, collections::BTreeMap};

pub fn execute<H: CallbackHost>(
    plan: &ParserPlan,
    input: &str,
    verify_limits: &VerifyLimits,
    execution_limits: &ExecutionLimits,
    host: &mut H,
) -> PlanEnvelope {
    stream::StreamSession::from_complete_text(
        plan,
        input,
        verify_limits,
        execution_limits,
        stream::StreamingConfig::for_complete_input(input.len()),
    )
    .finish(host)
    .expect("fresh complete-input stream session must be finishable")
    .into_envelope()
}

pub fn execute_tokens<H: CallbackHost>(
    plan: &ParserPlan,
    input: &lexer_engine::LexerOutput,
    verify_limits: &VerifyLimits,
    execution_limits: &ExecutionLimits,
    host: &mut H,
) -> PlanEnvelope {
    let mut envelope = execute_input(
        plan,
        ExecutionInput::tokens(input),
        verify_limits,
        execution_limits,
        host,
    );
    if execution_limits.public_limits.is_some()
        && matches!(
            envelope.status,
            PlanStatus::VerificationFailure | PlanStatus::ResourceLimit
        )
    {
        return envelope;
    }
    prepend_lexical_diagnostics(&mut envelope, input);
    if execution_limits.public_limits.is_some() {
        limit_public_diagnostics(
            &mut envelope,
            &effective_execution_limits(plan, execution_limits),
        );
    } else {
        limit_token_diagnostics(&mut envelope, execution_limits);
    }
    envelope
}

pub fn execute_bytes<H: CallbackHost>(
    plan: &ParserPlan,
    input: &[u8],
    verify_limits: &VerifyLimits,
    execution_limits: &ExecutionLimits,
    host: &mut H,
) -> PlanEnvelope {
    stream::StreamSession::from_complete_bytes(
        plan,
        input,
        verify_limits,
        execution_limits,
        stream::StreamingConfig::for_complete_input(input.len()),
    )
    .finish(host)
    .expect("fresh complete-byte stream session must be finishable")
    .into_envelope()
}

pub(super) fn execute_input<H: CallbackHost>(
    plan: &ParserPlan,
    input: ExecutionInput<'_>,
    verify_limits: &VerifyLimits,
    execution_limits: &ExecutionLimits,
    host: &mut H,
) -> PlanEnvelope {
    if let Some(failure) = execution_limits.configuration_failure() {
        return failure;
    }
    if let Err(diagnostic) = verify(plan, verify_limits) {
        return PlanEnvelope::verification_failure(diagnostic.code);
    }
    if let Err(diagnostic) = verify_input_kind(plan, input.kind()) {
        let mut envelope = PlanEnvelope::verification_failure(diagnostic.code.clone());
        envelope.diagnostics = vec![diagnostic];
        return envelope;
    }
    execute_verified_input(plan, input, execution_limits, host, None, plan.root)
}

fn execute_verified_input<H: CallbackHost>(
    plan: &ParserPlan,
    input: ExecutionInput<'_>,
    execution_limits: &ExecutionLimits,
    host: &mut H,
    rule_plan: Option<&RuleParserPlan>,
    root: NodeId,
) -> PlanEnvelope {
    let effective_limits = effective_execution_limits(plan, execution_limits);
    if let Some(envelope) = effective_limits.input_failure(input.byte_len()) {
        return envelope;
    }
    let mut evaluator = initial_evaluator(plan, input, &effective_limits, host, rule_plan);
    let mut reply = evaluator.eval(root, 0, 1);
    apply_entry_callback(&mut evaluator, &mut reply, rule_plan);
    finish_execution(evaluator, reply)
}

pub(super) fn effective_execution_limits(
    plan: &ParserPlan,
    execution_limits: &ExecutionLimits,
) -> ExecutionLimits {
    if let Some(declared) = &plan.declared_limits {
        ExecutionLimits {
            max_input_bytes: declared
                .max_input_bytes
                .unwrap_or(execution_limits.max_input_bytes)
                .min(execution_limits.max_input_bytes),
            max_steps: declared
                .max_steps
                .unwrap_or(execution_limits.max_steps)
                .min(execution_limits.max_steps),
            max_call_depth: declared
                .max_call_depth
                .unwrap_or(execution_limits.max_call_depth)
                .min(execution_limits.max_call_depth),
            max_diagnostics: declared
                .max_diagnostics
                .unwrap_or(execution_limits.max_diagnostics)
                .min(execution_limits.max_diagnostics),
            max_repeat_items: declared
                .max_repeat_items
                .unwrap_or(execution_limits.max_repeat_items)
                .min(execution_limits.max_repeat_items),
            max_expected_items: declared
                .max_expected_items
                .unwrap_or(execution_limits.max_expected_items)
                .min(execution_limits.max_expected_items),
            max_context_depth: declared
                .max_context_depth
                .unwrap_or(execution_limits.max_context_depth)
                .min(execution_limits.max_context_depth),
            max_recovery_scan: declared
                .max_recovery_scan
                .unwrap_or(execution_limits.max_recovery_scan)
                .min(execution_limits.max_recovery_scan),
            ..execution_limits.clone()
        }
    } else {
        execution_limits.clone()
    }
}

fn initial_evaluator<'a, H: CallbackHost>(
    plan: &'a ParserPlan,
    input: ExecutionInput<'a>,
    effective_limits: &'a ExecutionLimits,
    host: &'a mut H,
    rule_plan: Option<&'a RuleParserPlan>,
) -> Evaluator<'a, H> {
    Evaluator {
        plan,
        rule_plan,
        input,
        limits: effective_limits,
        host,
        metrics: ExecutionMetrics::default(),
        cursor_limit: None,
        layout: LayoutRuntimeState::default(),
        layout_rollback_required: plan
            .nodes
            .iter()
            .any(|node| matches!(node, PlanNode::Layout { .. } | PlanNode::LayoutToken { .. })),
        observation_active: ACTIVE_OBSERVATION.with(|active| active.borrow().is_some()),
    }
}

fn apply_entry_callback<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    reply: &mut Reply,
    rule_plan: Option<&RuleParserPlan>,
) {
    if let Some(rule_plan) = rule_plan {
        let entry = rule_plan
            .rules
            .iter()
            .find(|rule| rule.id == rule_plan.entry_rule)
            .expect("rule plan verified");
        if let Some(callback) = &entry.callback {
            if let Some(value) = reply.value.take() {
                evaluator.metrics.callback_count =
                    evaluator.metrics.callback_count.saturating_add(1);
                apply_entry_output(evaluator, reply, entry, callback, value);
            }
        }
    }
}

fn apply_entry_output<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    reply: &mut Reply,
    entry: &ParserRule,
    callback: &CallbackRef,
    value: PlanValue,
) {
    match evaluator.host.invoke(callback, value) {
        Ok(value) => {
            let expected = match callback {
                CallbackRef::Named { output, .. } | CallbackRef::OpaqueClosure { output, .. } => {
                    *output
                }
            };
            if expected != ValueKind::Any && expected != value.kind() {
                reply.callback_failed = true;
                reply.diagnostics.push(entry_output_mismatch(
                    entry,
                    &evaluator.input,
                    reply.offset,
                ));
            } else {
                reply.value = Some(value);
            }
        }
        Err(error) => {
            reply.callback_failed = true;
            reply.diagnostics.push(entry_callback_error(
                error,
                entry,
                &evaluator.input,
                reply.offset,
            ));
        }
    }
}

fn entry_output_mismatch(
    entry: &ParserRule,
    input: &ExecutionInput<'_>,
    offset: usize,
) -> PlanDiagnostic {
    PlanDiagnostic {
        code: "parse.plan.callback_output_type_mismatch".into(),
        message: None,
        severity: DiagnosticSeverity::Error,
        cause: DiagnosticCause::Callback,
        unexpected: None,
        expected: SmallVec::new(),
        context: SmallVec::from_buf([format!("rule:{}", entry.name).into()]),
        secondary_spans: Vec::new(),
        primary_span: Some(ByteSpan {
            start: 0,
            end: input.byte_offset(offset),
        }),
        action: None,
        stage: Some("callback".into()),
        notes: Vec::new(),
        extensions: BTreeMap::new(),
        fix: None,
    }
}

fn entry_callback_error(
    error: CallbackError,
    entry: &ParserRule,
    input: &ExecutionInput<'_>,
    offset: usize,
) -> PlanDiagnostic {
    PlanDiagnostic {
        code: Cow::Owned(error.code),
        message: Some(error.message),
        severity: DiagnosticSeverity::Error,
        cause: DiagnosticCause::Callback,
        unexpected: None,
        expected: SmallVec::new(),
        context: SmallVec::from_buf([format!("rule:{}", entry.name).into()]),
        secondary_spans: Vec::new(),
        primary_span: Some(ByteSpan {
            start: 0,
            end: input.byte_offset(offset),
        }),
        action: None,
        stage: Some("callback".into()),
        notes: Vec::new(),
        extensions: BTreeMap::new(),
        fix: None,
    }
}

fn finish_execution<H>(evaluator: Evaluator<'_, H>, reply: Reply) -> PlanEnvelope {
    let status = if reply.resource_limited {
        PlanStatus::ResourceLimit
    } else if reply.callback_failed {
        PlanStatus::CallbackFailure
    } else if reply.value.is_none() {
        PlanStatus::Failure
    } else if reply.recovered {
        PlanStatus::Recovered
    } else {
        PlanStatus::Success
    };
    let source_offset = evaluator.input.byte_offset(reply.offset);
    let mut envelope = PlanEnvelope {
        schema: REPORT_SCHEMA.into(),
        status,
        value: reply.value,
        offset: source_offset,
        consumed: reply.consumed,
        committed: reply.committed,
        recovered: reply.recovered,
        execution_started: true,
        diagnostics: reply.diagnostics,
        metrics: evaluator.metrics,
    };
    if evaluator.limits.public_limits.is_some() {
        limit_public_diagnostics(&mut envelope, evaluator.limits);
    }
    envelope
}

fn prepend_lexical_diagnostics(envelope: &mut PlanEnvelope, input: &lexer_engine::LexerOutput) {
    let mut lexical = lexical_diagnostics(input);
    if !lexical.is_empty() {
        lexical.append(&mut envelope.diagnostics);
        envelope.diagnostics = lexical;
        if envelope.status == PlanStatus::Success {
            envelope.status = PlanStatus::Failure;
        }
    }
}

fn limit_token_diagnostics(envelope: &mut PlanEnvelope, execution_limits: &ExecutionLimits) {
    let diagnostic_limit = execution_limits.max_diagnostics.max(1);
    if envelope.diagnostics.len() > diagnostic_limit {
        envelope.diagnostics.truncate(diagnostic_limit);
        if let Some(last) = envelope.diagnostics.last_mut() {
            *last = PlanDiagnostic::resource("parse.resource.diagnostic_limit", envelope.offset);
        }
        envelope.status = PlanStatus::ResourceLimit;
    }
}

fn limit_public_diagnostics(envelope: &mut PlanEnvelope, limits: &ExecutionLimits) {
    if envelope.status == PlanStatus::ResourceLimit {
        return;
    }
    let used = envelope.diagnostics.len();
    if used > limits.max_diagnostics {
        envelope
            .diagnostics
            .truncate(limits.max_diagnostics.saturating_sub(1));
        envelope.diagnostics.push(limits.budget_diagnostic(
            "parse.resource.diagnostic_limit",
            "max_diagnostics",
            used as u64,
            envelope.offset,
        ));
        envelope.status = PlanStatus::ResourceLimit;
        envelope.value = None;
        envelope.recovered = false;
    }
}

/// Runs a recursive rule plan on complete text input.
///
/// Stream v2 explicitly rejects `RuleRef` as unsupported and never falls back to this entry point.
pub fn execute_rule_plan<H: CallbackHost>(
    rule_plan: &RuleParserPlan,
    input: &str,
    verify_limits: &VerifyLimits,
    execution_limits: &ExecutionLimits,
    host: &mut H,
) -> PlanEnvelope {
    if let Some(failure) = execution_limits.configuration_failure() {
        return failure;
    }
    if let Err(diagnostic) = verify_rule_plan(rule_plan, verify_limits) {
        return PlanEnvelope::verification_failure(diagnostic.code);
    }
    if rule_plan.input_kind != InputKind::Text {
        return PlanEnvelope::verification_failure("parse.plan.input_kind_mismatch");
    }
    let entry = rule_plan
        .rules
        .iter()
        .find(|rule| rule.id == rule_plan.entry_rule)
        .and_then(|rule| rule.root)
        .expect("rule plan verified");
    execute_verified_input(
        &rule_plan.plan,
        ExecutionInput::Text(input),
        execution_limits,
        host,
        Some(rule_plan),
        entry,
    )
}

#[cfg(test)]
#[path = "basic_execution_tests.rs"]
mod tests;
