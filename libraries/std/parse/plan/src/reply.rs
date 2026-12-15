//! Owns evaluation results and carries forward prefixes and suffixes while preserving diagnostic order and flag semantics.

use super::{PlanDiagnostic, PlanValue};

#[derive(Clone, Debug)]
pub(super) struct Reply {
    pub(super) value: Option<PlanValue>,
    pub(super) offset: usize,
    pub(super) consumed: bool,
    pub(super) committed: bool,
    pub(super) recovered: bool,
    pub(super) callback_failed: bool,
    pub(super) resource_limited: bool,
    pub(super) diagnostics: Vec<PlanDiagnostic>,
}

impl Reply {
    pub(super) fn success(value: PlanValue, start: usize, offset: usize) -> Self {
        Self {
            value: Some(value),
            offset,
            consumed: offset > start,
            committed: false,
            recovered: false,
            callback_failed: false,
            resource_limited: false,
            diagnostics: Vec::new(),
        }
    }

    pub(super) fn failure(diagnostic: PlanDiagnostic, start: usize, offset: usize) -> Self {
        Self {
            value: None,
            offset,
            consumed: offset > start,
            committed: false,
            recovered: false,
            callback_failed: false,
            resource_limited: false,
            diagnostics: vec![diagnostic],
        }
    }

    pub(super) fn resource(code: &str, offset: usize) -> Self {
        let mut reply = Self::failure(PlanDiagnostic::resource(code, offset), offset, offset);
        reply.resource_limited = true;
        reply
    }

    pub(super) fn is_success(&self) -> bool {
        self.value.is_some()
    }

    pub(super) fn inherit_prefix(&mut self, mut prefix: Reply) {
        self.consumed |= prefix.consumed;
        self.committed |= prefix.committed;
        self.recovered |= prefix.recovered;
        if !prefix.diagnostics.is_empty() {
            prefix.diagnostics.append(&mut self.diagnostics);
            self.diagnostics = prefix.diagnostics;
        }
    }

    pub(super) fn inherit_suffix(&mut self, mut suffix: Reply) {
        self.consumed |= suffix.consumed;
        self.committed |= suffix.committed;
        self.recovered |= suffix.recovered;
        self.diagnostics.append(&mut suffix.diagnostics);
    }
}

#[cfg(test)]
#[path = "reply_tests.rs"]
mod tests;
