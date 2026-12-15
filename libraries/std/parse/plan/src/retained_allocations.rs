//! Estimates existing allocations retained by values and diagnostics, with one place for counting and deduplicating text.
//! Preserves pointer and length identity and accounting order without adding messages, contexts, or other fields to the estimate.

use crate::{PlanDiagnostic, PlanEnvelope, PlanValue, RetainedAllocationEstimate};
use std::collections::{BTreeMap, BTreeSet};

struct RetainedEstimator {
    seen_text: BTreeSet<(usize, usize)>,
    estimate: RetainedAllocationEstimate,
}

pub(super) fn retained_allocation_estimate(envelope: &PlanEnvelope) -> RetainedAllocationEstimate {
    let estimate = RetainedAllocationEstimate::default();
    let seen_text = BTreeSet::new();
    let mut estimator = RetainedEstimator {
        seen_text,
        estimate,
    };
    if let Some(value) = &envelope.value {
        estimator.visit_value(value);
    }
    for diagnostic in &envelope.diagnostics {
        estimator.visit_diagnostic(diagnostic);
    }
    estimator.estimate
}

impl RetainedEstimator {
    fn visit_value(&mut self, value: &PlanValue) {
        self.estimate.values = self.estimate.values.saturating_add(1);
        match value {
            PlanValue::Text(text) => self.visit_text(text),
            PlanValue::Bytes(bytes) => {
                self.estimate.owned_bytes =
                    self.estimate.owned_bytes.saturating_add(bytes.len() as u64);
            }
            PlanValue::Tuple(values) | PlanValue::List(values) => self.visit_values(values),
            PlanValue::Record(fields) => self.visit_record(fields),
            PlanValue::Variant { tag, values } => self.visit_variant(tag, values),
            PlanValue::Opaque {
                identity,
                capability,
            } => self.visit_opaque(identity, capability),
            PlanValue::Unit
            | PlanValue::Bool(_)
            | PlanValue::Char(_)
            | PlanValue::Int(_)
            | PlanValue::Float(_) => {}
        }
    }
    fn visit_text(&mut self, text: &str) {
        if self.seen_text.insert((text.as_ptr() as usize, text.len())) {
            self.estimate.owned_bytes = self.estimate.owned_bytes.saturating_add(text.len() as u64);
        }
    }

    fn visit_values(&mut self, values: &[PlanValue]) {
        for value in values {
            self.visit_value(value);
        }
    }

    fn visit_record(&mut self, fields: &BTreeMap<String, PlanValue>) {
        for (key, value) in fields {
            self.estimate.owned_bytes = self.estimate.owned_bytes.saturating_add(key.len() as u64);
            self.visit_value(value);
        }
    }

    fn visit_variant(&mut self, tag: &str, values: &[PlanValue]) {
        self.estimate.owned_bytes = self.estimate.owned_bytes.saturating_add(tag.len() as u64);
        self.visit_values(values);
    }

    fn visit_opaque(&mut self, identity: &str, capability: &str) {
        self.estimate.owned_bytes = self
            .estimate
            .owned_bytes
            .saturating_add(identity.len() as u64)
            .saturating_add(capability.len() as u64);
    }

    fn visit_diagnostic(&mut self, diagnostic: &PlanDiagnostic) {
        self.estimate.values = self.estimate.values.saturating_add(1);
        self.estimate.owned_bytes = self
            .estimate
            .owned_bytes
            .saturating_add(diagnostic.code.len() as u64)
            .saturating_add(
                diagnostic
                    .unexpected
                    .as_deref()
                    .map_or(0, |value| value.len() as u64),
            )
            .saturating_add(
                diagnostic
                    .expected
                    .iter()
                    .map(|value| value.len() as u64)
                    .sum::<u64>(),
            );
    }
}

#[cfg(test)]
#[path = "retained_allocations_tests.rs"]
mod tests;
