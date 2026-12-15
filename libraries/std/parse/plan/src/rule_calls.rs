//! Resolves and observes recursive rule calls and applies callbacks. Evaluation entry points handle shared step, depth, and rollback logic.

use crate::{
    observe_rule_timing, ByteSpan, CallbackError, CallbackHost, CallbackRef, DiagnosticCause,
    DiagnosticSeverity, Evaluator, PlanDiagnostic, Reply, RuleId, ValueKind,
};
use smallvec::SmallVec;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::time::Instant;

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_rule_ref(&mut self, rule: &RuleId, start: usize, depth: usize) -> Reply {
        let Some(rule_plan) = self.rule_plan else {
            return self.resource("parse.plan.rule_context_required", start);
        };
        let Some(definition) = rule_plan
            .rules
            .iter()
            .find(|candidate| candidate.id == *rule)
        else {
            return self.resource("parse.plan.rule_reference_missing", start);
        };
        let root = definition.root.expect("rule plan verified");
        let callback = definition.callback.clone();
        let name = definition.name.clone();
        let started = self.observation_active.then(Instant::now);
        let mut reply = self.eval(root, start, depth + 1);
        if let Some(started) = started {
            observe_rule_timing(&name, started.elapsed().as_nanos());
        }
        if let Some(callback) = callback {
            self.apply_rule_callback(&mut reply, callback, &name, start);
        }
        reply
    }
    fn apply_rule_callback(
        &mut self,
        reply: &mut Reply,
        callback: CallbackRef,
        name: &str,
        start: usize,
    ) {
        if let Some(value) = reply.value.take() {
            self.metrics.callback_count = self.metrics.callback_count.saturating_add(1);
            match self.host.invoke(&callback, value) {
                Ok(value) => {
                    let expected = match callback {
                        CallbackRef::Named { output, .. }
                        | CallbackRef::OpaqueClosure { output, .. } => output,
                    };
                    if expected != ValueKind::Any && expected != value.kind() {
                        reply.callback_failed = true;
                        reply.diagnostics.push(self.rule_callback_type_mismatch(
                            name,
                            start,
                            reply.offset,
                        ));
                    } else {
                        reply.value = Some(value);
                    }
                }
                Err(error) => {
                    reply.callback_failed = true;
                    reply.diagnostics.push(self.rule_callback_error(
                        error,
                        name,
                        start,
                        reply.offset,
                    ));
                }
            }
        }
    }

    fn rule_callback_type_mismatch(&self, name: &str, start: usize, end: usize) -> PlanDiagnostic {
        PlanDiagnostic {
            code: "parse.plan.callback_output_type_mismatch".into(),
            message: None,
            severity: DiagnosticSeverity::Error,
            cause: DiagnosticCause::Callback,
            unexpected: None,
            expected: SmallVec::new(),
            context: SmallVec::from_buf([format!("rule:{name}").into()]),
            secondary_spans: Vec::new(),
            primary_span: Some(ByteSpan {
                start: self.input.byte_offset(start),
                end: self.input.byte_offset(end),
            }),
            action: None,
            stage: Some("callback".into()),
            notes: Vec::new(),
            extensions: BTreeMap::new(),
            fix: None,
        }
    }

    fn rule_callback_error(
        &self,
        error: CallbackError,
        name: &str,
        start: usize,
        end: usize,
    ) -> PlanDiagnostic {
        PlanDiagnostic {
            code: Cow::Owned(error.code),
            message: Some(error.message),
            severity: DiagnosticSeverity::Error,
            cause: DiagnosticCause::Callback,
            unexpected: None,
            expected: SmallVec::new(),
            context: SmallVec::from_buf([format!("rule:{name}").into()]),
            secondary_spans: Vec::new(),
            primary_span: Some(ByteSpan {
                start: self.input.byte_offset(start),
                end: self.input.byte_offset(end),
            }),
            action: None,
            stage: Some("callback".into()),
            notes: Vec::new(),
            extensions: BTreeMap::new(),
            fix: None,
        }
    }
}

#[cfg(test)]
#[path = "rule_calls_tests.rs"]
mod tests;
