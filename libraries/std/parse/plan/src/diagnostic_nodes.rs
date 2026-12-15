//! Label and context diagnostics. The coordinator evaluates and observes children, while pure helpers edit spans and contexts.

use crate::{
    observe_rule_timing, ByteSpan, CallbackHost, Evaluator, NodeId, NodeSource, PlanDiagnostic,
    Reply, SecondarySpan,
};
use std::{borrow::Cow, time::Instant};

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_label(
        &mut self,
        node: NodeId,
        child: NodeId,
        expected: &str,
        start: usize,
        depth: usize,
    ) -> Reply {
        let mut reply = self.eval(child, start, depth + 1);
        if !reply.is_success() && !reply.resource_limited && !reply.callback_failed {
            let mut diagnostic = self.diagnostic(Cow::Owned(expected.to_owned()), reply.offset);
            attach_label_source(
                &mut diagnostic,
                self.plan.source_map.iter().find(|entry| entry.node == node),
            );
            reply.diagnostics = vec![diagnostic];
        }
        reply
    }
    pub(super) fn eval_context(
        &mut self,
        child: NodeId,
        name: &str,
        start: usize,
        depth: usize,
    ) -> Reply {
        let started = self.observation_active.then(Instant::now);
        let mut reply = self.eval(child, start, depth + 1);
        if let Some(started) = started {
            observe_rule_timing(name, started.elapsed().as_nanos());
        }
        if !reply.is_success() && !reply.resource_limited && !reply.callback_failed {
            prepend_context(&mut reply.diagnostics, name, self.limits.max_context_depth);
        }
        reply
    }
}

fn attach_label_source(diagnostic: &mut PlanDiagnostic, mapping: Option<&NodeSource>) {
    if let Some(mapping) = mapping {
        diagnostic.secondary_spans.push(SecondarySpan {
            source_id: Some(mapping.source_id.clone()),
            span: ByteSpan {
                start: mapping.start,
                end: mapping.end,
            },
            label: "grammar label declared here".into(),
        });
    }
}

fn prepend_context(diagnostics: &mut [PlanDiagnostic], name: &str, max_depth: usize) {
    for diagnostic in diagnostics {
        diagnostic.context.insert(0, name.to_owned().into());
        diagnostic.context.truncate(max_depth);
    }
}

#[cfg(test)]
#[path = "diagnostic_nodes_tests.rs"]
mod tests;
