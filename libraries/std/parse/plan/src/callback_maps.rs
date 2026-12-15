//! Invokes map callbacks, validates return types and failures, and builds diagnostics.

use crate::{
    ByteSpan, CallbackError, CallbackHost, CallbackRef, DiagnosticCause, DiagnosticSeverity,
    Evaluator, NodeId, PlanDiagnostic, PlanValue, Reply, ValueKind,
};
use smallvec::SmallVec;
use std::{borrow::Cow, collections::BTreeMap};

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_map(
        &mut self,
        child: NodeId,
        callback: &CallbackRef,
        start: usize,
        depth: usize,
    ) -> Reply {
        let mut reply = self.eval(child, start, depth + 1);
        if let Some(value) = reply.value.take() {
            self.metrics.callback_count = self.metrics.callback_count.saturating_add(1);
            let outcome = self.host.invoke(callback, value);
            self.accept_map_callback_result(&mut reply, callback, outcome, start);
        }
        reply
    }

    fn accept_map_callback_result(
        &self,
        reply: &mut Reply,
        callback: &CallbackRef,
        outcome: Result<PlanValue, CallbackError>,
        start: usize,
    ) {
        match outcome {
            Ok(value) => {
                let expected = match callback {
                    CallbackRef::Named { output, .. }
                    | CallbackRef::OpaqueClosure { output, .. } => *output,
                };
                if expected != ValueKind::Any && expected != value.kind() {
                    reply.callback_failed = true;
                    reply.diagnostics.push(map_callback_diagnostic(
                        "parse.plan.callback_output_type_mismatch".into(),
                        None,
                        ByteSpan {
                            start: self.input.byte_offset(start),
                            end: self.input.byte_offset(reply.offset),
                        },
                    ));
                } else {
                    reply.value = Some(value);
                }
            }
            Err(error) => {
                reply.callback_failed = true;
                reply.diagnostics.push(map_callback_diagnostic(
                    Cow::Owned(error.code),
                    Some(error.message.clone()),
                    ByteSpan {
                        start: self.input.byte_offset(start),
                        end: self.input.byte_offset(reply.offset),
                    },
                ));
            }
        }
    }
}

fn map_callback_diagnostic(
    code: Cow<'static, str>,
    message: Option<String>,
    span: ByteSpan,
) -> PlanDiagnostic {
    PlanDiagnostic {
        code,
        message,
        severity: DiagnosticSeverity::Error,
        cause: DiagnosticCause::Callback,
        unexpected: None,
        expected: SmallVec::new(),
        context: SmallVec::new(),
        secondary_spans: Vec::new(),
        primary_span: Some(span),
        action: None,
        stage: Some("callback".into()),
        notes: Vec::new(),
        extensions: BTreeMap::new(),
        fix: None,
    }
}

#[cfg(test)]
#[path = "callback_maps_tests.rs"]
mod tests;
