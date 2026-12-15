//! Sole owner of observation collectors. Separates TLS registration from local trace and timing updates.
//! Execution entry points save, replace, and restore the previous collector. Disabled observation creates no collector.

use crate::{NodeId, ObservationConfig, PlanTraceEvent, RuleTiming};
use std::{cell::RefCell, collections::BTreeMap};

pub(super) struct ObservationCollector {
    pub(super) config: ObservationConfig,
    pub(super) trace: Vec<PlanTraceEvent>,
    pub(super) dropped_trace_events: u64,
    pub(super) rule_timings: BTreeMap<String, RuleTiming>,
}

thread_local! {
    pub(super) static ACTIVE_OBSERVATION: RefCell<Option<ObservationCollector>> = const { RefCell::new(None) };
}

impl ObservationCollector {
    fn record_trace(&mut self, node: NodeId, operation: &str, input_offset: usize, depth: usize) {
        if self.trace.len() >= self.config.max_trace_events {
            self.dropped_trace_events = self.dropped_trace_events.saturating_add(1);
            return;
        }
        self.trace.push(PlanTraceEvent {
            sequence: self.trace.len() as u64,
            node,
            operation: operation.into(),
            input_offset,
            depth,
        });
    }

    fn record_rule_timing(&mut self, name: &str, elapsed_nanos: u128) {
        let timing = self.rule_timings.entry(name.into()).or_default();
        timing.calls = timing.calls.saturating_add(1);
        timing.total_nanos = timing.total_nanos.saturating_add(elapsed_nanos);
        timing.max_nanos = timing.max_nanos.max(elapsed_nanos);
    }
}

pub(super) fn observe_trace(node: NodeId, operation: &str, input_offset: usize, depth: usize) {
    ACTIVE_OBSERVATION.with(|active| {
        let mut active = active.borrow_mut();
        let Some(observer) = active.as_mut().filter(|observer| observer.config.trace) else {
            return;
        };
        observer.record_trace(node, operation, input_offset, depth);
    });
}

pub(super) fn observe_rule_timing(name: &str, elapsed_nanos: u128) {
    ACTIVE_OBSERVATION.with(|active| {
        let mut active = active.borrow_mut();
        let Some(observer) = active
            .as_mut()
            .filter(|observer| observer.config.rule_timing)
        else {
            return;
        };
        observer.record_rule_timing(name, elapsed_nanos);
    });
}

#[cfg(test)]
#[path = "observation_collector_tests.rs"]
mod tests;
