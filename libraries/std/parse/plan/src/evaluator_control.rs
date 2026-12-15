//! Sole owner of evaluator state and the restoration boundary after layout failure.
//! The plan, input, limits, and host remain borrowed. This module owns metrics, windows, and layout state.
//! Handlers read only the fields they need and pass those fields to pure operations.

use crate::{
    CallbackHost, ExecutionInput, ExecutionLimits, ExecutionMetrics, LayoutRuntimeState, NodeId,
    ParserPlan, Reply, RuleParserPlan,
};

pub(super) struct Evaluator<'a, H> {
    pub(super) plan: &'a ParserPlan,
    pub(super) rule_plan: Option<&'a RuleParserPlan>,
    pub(super) input: ExecutionInput<'a>,
    pub(super) limits: &'a ExecutionLimits,
    pub(super) host: &'a mut H,
    pub(super) metrics: ExecutionMetrics,
    pub(super) cursor_limit: Option<usize>,
    pub(super) layout: LayoutRuntimeState,
    pub(super) layout_rollback_required: bool,
    pub(super) observation_active: bool,
}

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval(&mut self, node: NodeId, start: usize, depth: usize) -> Reply {
        if !self.layout_rollback_required {
            return self.eval_inner(node, start, depth);
        }
        let layout = self.layout.clone();
        let reply = self.eval_inner(node, start, depth);
        if !reply.is_success() {
            self.layout = layout;
        }
        reply
    }
}

#[cfg(test)]
#[path = "evaluator_control_tests.rs"]
mod tests;
