//! Execution results, metrics, observation settings, and records, independent of the mutable collector, evaluator, and host.

use crate::{NodeId, PlanDiagnostic, PlanValue, REPORT_SCHEMA};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanStatus {
    Success,
    Failure,
    Recovered,
    VerificationFailure,
    ResourceLimit,
    CallbackFailure,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct ExecutionMetrics {
    pub steps: u64,
    pub max_call_depth: usize,
    pub callback_count: u64,
    pub backtrack_count: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub ast_node_count: u64,
    pub recovered_count: u64,
    /// Total successful iterations of `Repeat` nodes, including discard mode where values are not retained.
    #[serde(default)]
    pub repeat_item_count: u64,
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

pub const OBSERVATION_SCHEMA: &str = "reml.std-parse-observation/1";

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ObservationConfig {
    pub trace: bool,
    pub rule_timing: bool,
    pub max_trace_events: usize,
}

impl Default for ObservationConfig {
    fn default() -> Self {
        Self {
            trace: false,
            rule_timing: false,
            max_trace_events: 10_000,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PlanTraceEvent {
    pub sequence: u64,
    pub node: NodeId,
    pub operation: String,
    pub input_offset: usize,
    pub depth: usize,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct RuleTiming {
    pub calls: u64,
    pub total_nanos: u128,
    pub max_nanos: u128,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct RetainedAllocationEstimate {
    pub values: u64,
    pub owned_bytes: u64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct ObservedExecution {
    pub schema: String,
    pub plan_valid: bool,
    pub validation_code: Option<String>,
    pub plan_identity: String,
    pub plan_serialized_bytes: usize,
    pub plan_dump: String,
    pub elapsed_nanos: u128,
    pub execution: PlanEnvelope,
    pub trace: Vec<PlanTraceEvent>,
    pub dropped_trace_events: u64,
    pub rule_timings: BTreeMap<String, RuleTiming>,
    pub retained_allocations: RetainedAllocationEstimate,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub limits: BTreeMap<String, crate::public_limits::ResolvedLimit>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct PlanEnvelope {
    pub schema: String,
    pub status: PlanStatus,
    pub value: Option<PlanValue>,
    pub offset: usize,
    pub consumed: bool,
    pub committed: bool,
    pub recovered: bool,
    pub execution_started: bool,
    pub diagnostics: Vec<PlanDiagnostic>,
    pub metrics: ExecutionMetrics,
}

impl PlanEnvelope {
    pub(super) fn verification_failure(code: impl Into<String>) -> Self {
        Self {
            schema: REPORT_SCHEMA.into(),
            status: PlanStatus::VerificationFailure,
            value: None,
            offset: 0,
            consumed: false,
            committed: false,
            recovered: false,
            execution_started: false,
            diagnostics: vec![PlanDiagnostic::verification(code)],
            metrics: ExecutionMetrics::default(),
        }
    }
}
