//! Prepares opt-in observation metadata, runs with TLS and timing, and builds results while preserving the public entry point and schema.

use crate::{
    canonical_plan_bytes, execute, execute_bytes, observe_rule_timing, plan_cache_identity,
    retained_allocation_estimate, verify, CallbackHost, ExecutionLimits, ObservationCollector,
    ObservationConfig, ObservedExecution, ParserPlan, PlanDiagnostic, PlanEnvelope, VerifyLimits,
    ACTIVE_OBSERVATION, OBSERVATION_SCHEMA,
};
use std::{collections::BTreeMap, time::Instant};

// Preserve the original local drop order on panic: validation, identity, dump, then bytes.
struct ObservedPlan {
    validation: Option<PlanDiagnostic>,
    plan_identity: String,
    plan_dump: String,
    plan_bytes: Vec<u8>,
}

fn observe_execution(
    plan: &ParserPlan,
    verify_limits: &VerifyLimits,
    config: ObservationConfig,
    run: impl FnOnce() -> PlanEnvelope,
) -> Result<ObservedExecution, serde_json::Error> {
    let metadata = prepare_observation(plan, verify_limits)?;
    let (execution, elapsed_nanos, collector) = run_observation(config, run);
    Ok(finish_observation(
        metadata,
        execution,
        elapsed_nanos,
        collector,
    ))
}

fn prepare_observation(
    plan: &ParserPlan,
    verify_limits: &VerifyLimits,
) -> Result<ObservedPlan, serde_json::Error> {
    let plan_bytes = canonical_plan_bytes(plan)?;
    let plan_dump = String::from_utf8(plan_bytes.clone()).expect("canonical JSON is UTF-8");
    let plan_identity = plan_cache_identity(plan)?;
    let validation = verify(plan, verify_limits).err();

    Ok(ObservedPlan {
        validation,
        plan_identity,
        plan_dump,
        plan_bytes,
    })
}

fn run_observation(
    config: ObservationConfig,
    run: impl FnOnce() -> PlanEnvelope,
) -> (PlanEnvelope, u128, ObservationCollector) {
    let previous = ACTIVE_OBSERVATION.with(|active| {
        active.replace(Some(ObservationCollector {
            config,
            trace: Vec::new(),
            dropped_trace_events: 0,
            rule_timings: BTreeMap::new(),
        }))
    });
    let started = Instant::now();
    let execution = run();
    let elapsed_nanos = started.elapsed().as_nanos();
    observe_rule_timing("<root>", elapsed_nanos);
    let collector = ACTIVE_OBSERVATION.with(|active| {
        let collector = active.replace(previous);
        collector.expect("observation collector remains installed during execution")
    });

    (execution, elapsed_nanos, collector)
}

fn finish_observation(
    metadata: ObservedPlan,
    execution: PlanEnvelope,
    elapsed_nanos: u128,
    collector: ObservationCollector,
) -> ObservedExecution {
    let ObservedPlan {
        plan_bytes,
        plan_dump,
        plan_identity,
        validation,
    } = metadata;
    let retained_allocations = retained_allocation_estimate(&execution);
    ObservedExecution {
        schema: OBSERVATION_SCHEMA.into(),
        plan_valid: validation.is_none(),
        validation_code: validation.map(|diagnostic| diagnostic.code.into_owned()),
        plan_identity,
        plan_serialized_bytes: plan_bytes.len(),
        plan_dump,
        elapsed_nanos,
        execution,
        trace: collector.trace,
        dropped_trace_events: collector.dropped_trace_events,
        rule_timings: collector.rule_timings,
        retained_allocations,
        limits: BTreeMap::new(),
    }
}

pub fn execute_observed<H: CallbackHost>(
    plan: &ParserPlan,
    input: &str,
    verify_limits: &VerifyLimits,
    execution_limits: &ExecutionLimits,
    config: ObservationConfig,
    host: &mut H,
) -> Result<ObservedExecution, serde_json::Error> {
    let mut report = observe_execution(plan, verify_limits, config, || {
        execute(plan, input, verify_limits, execution_limits, host)
    })?;
    report.limits = observed_limits(plan, execution_limits);
    Ok(report)
}

pub fn execute_bytes_observed<H: CallbackHost>(
    plan: &ParserPlan,
    input: &[u8],
    verify_limits: &VerifyLimits,
    execution_limits: &ExecutionLimits,
    config: ObservationConfig,
    host: &mut H,
) -> Result<ObservedExecution, serde_json::Error> {
    let mut report = observe_execution(plan, verify_limits, config, || {
        execute_bytes(plan, input, verify_limits, execution_limits, host)
    })?;
    report.limits = observed_limits(plan, execution_limits);
    Ok(report)
}

fn observed_limits(
    plan: &ParserPlan,
    limits: &ExecutionLimits,
) -> BTreeMap<String, crate::public_limits::ResolvedLimit> {
    crate::basic_execution::effective_execution_limits(plan, limits).public_limit_report()
}

#[cfg(test)]
#[path = "observed_execution_tests.rs"]
mod tests;
