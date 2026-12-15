//! Recovery strategies, synchronization scans, and minimum progress, using shared evaluation, step, observation, and rollback entry points.

use crate::{
    literal_recovery_label, recovery_actions, CallbackHost, DiagnosticCause, DiagnosticSeverity,
    Evaluator, ExecutionInput, NodeId, PlanDiagnostic, PlanNode, PlanValue, RecoveryStrategy,
    Reply,
};
use smallvec::SmallVec;
use std::sync::Arc;

pub(super) struct RecoverySpec<'a> {
    pub(super) until: NodeId,
    pub(super) value: &'a PlanValue,
    pub(super) context: &'a [Arc<str>],
    pub(super) strategy: &'a RecoveryStrategy,
}

struct RecoveryScan {
    cursor: usize,
    scanned: usize,
    delimiter_depth: usize,
}

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_recover_if_enabled(
        &mut self,
        child: NodeId,
        spec: RecoverySpec<'_>,
        start: usize,
        depth: usize,
    ) -> Reply {
        if self.limits.recovery_enabled {
            self.eval_recover(child, spec, start, depth)
        } else {
            self.eval(child, start, depth + 1)
        }
    }

    pub(super) fn eval_recover(
        &mut self,
        child: NodeId,
        spec: RecoverySpec<'_>,
        start: usize,
        depth: usize,
    ) -> Reply {
        let RecoverySpec {
            until,
            value,
            context,
            strategy,
        } = spec;
        let mut failure = self.eval(child, start, depth + 1);
        if failure.is_success() || failure.resource_limited || failure.callback_failed {
            return failure;
        }
        if self.metrics.recovered_count >= self.limits.max_diagnostics as u64 {
            return self.recovery_diagnostic_budget(start);
        }
        let start_byte = self.input.byte_offset(start);
        let recovered_diagnostic = failure
            .diagnostics
            .pop()
            .unwrap_or_else(|| self.diagnostic("valid input", start));
        let recovered_diagnostic = prepare_recovered_diagnostic(
            recovered_diagnostic,
            context,
            self.limits.max_context_depth,
        );

        if let RecoveryStrategy::Insert { token } = strategy {
            self.metrics.recovered_count = self.metrics.recovered_count.saturating_add(1);
            return recovery_actions::insert_recovery_reply(
                value,
                token,
                recovered_diagnostic,
                start,
                start_byte,
            );
        }

        if matches!(strategy, RecoveryStrategy::Delete) {
            let Some(next) = self.input.next_cursor(start) else {
                return failure;
            };
            let end_byte = self.input.byte_offset(next);
            self.metrics.recovered_count = self.metrics.recovered_count.saturating_add(1);
            return recovery_actions::delete_recovery_reply(
                value,
                recovered_diagnostic,
                next,
                start_byte,
                end_byte,
            );
        }

        self.scan_recovery(
            RecoverySpec {
                until,
                value,
                context,
                strategy,
            },
            failure,
            recovered_diagnostic,
            start,
            start_byte,
            depth,
        )
    }

    fn recovery_diagnostic_budget(&self, start: usize) -> Reply {
        if self.limits.public_limits.is_some() {
            return self.budget_failure(
                "parse.resource.diagnostic_limit",
                "max_diagnostics",
                self.metrics.recovered_count.saturating_add(1),
                start,
            );
        }
        let mut diagnostic = self.diagnostic("diagnostic budget", start);
        diagnostic.code = "parse.resource.diagnostic_limit".into();
        diagnostic.cause = DiagnosticCause::Resource;
        diagnostic.stage = Some("execution".into());
        let mut reply = Reply::failure(diagnostic, start, start);
        reply.resource_limited = true;
        reply
    }

    fn scan_recovery(
        &mut self,
        spec: RecoverySpec<'_>,
        failure: Reply,
        recovered_diagnostic: PlanDiagnostic,
        start: usize,
        start_byte: usize,
        depth: usize,
    ) -> Reply {
        let RecoverySpec {
            until,
            value,
            strategy,
            ..
        } = spec;
        let mut progress = RecoveryScan {
            cursor: start,
            scanned: 0,
            delimiter_depth: 0,
        };
        while progress.cursor <= self.end_cursor() {
            if progress.scanned > self.limits.max_recovery_scan {
                return self.budget_failure(
                    "parse.resource.recovery_scan_limit",
                    "max_recovery_scan",
                    progress.scanned as u64,
                    progress.cursor,
                );
            }
            if let Err(reply) = self.step(progress.cursor, depth + 1) {
                return reply;
            }
            let sync = match strategy {
                RecoveryStrategy::Delimiter { open, close } => delimiter_recovery_sync(
                    &self.input,
                    progress.cursor,
                    &mut progress.delimiter_depth,
                    open,
                    close,
                ),
                RecoveryStrategy::SkipUntil => {
                    match self.skip_until_recovery_sync(until, progress.cursor, depth) {
                        Ok(sync) => sync,
                        Err(reply) => return reply,
                    }
                }
                RecoveryStrategy::Insert { .. } | RecoveryStrategy::Delete => unreachable!(),
            };
            if let Some((sync_offset, until_label)) = sync {
                self.metrics.recovered_count = self.metrics.recovered_count.saturating_add(1);
                return recovery_actions::skip_recovery_reply(
                    value,
                    recovered_diagnostic,
                    sync_offset,
                    start,
                    start_byte,
                    self.input.byte_offset(sync_offset),
                    until_label,
                );
            }
            if progress.cursor == self.end_cursor() {
                break;
            }
            progress.cursor = self
                .input
                .next_cursor(progress.cursor)
                .unwrap_or(self.end_cursor());
            progress.scanned = progress.scanned.saturating_add(1);
        }
        failure
    }

    fn skip_until_recovery_sync(
        &mut self,
        until: NodeId,
        cursor: usize,
        depth: usize,
    ) -> Result<Option<(usize, Arc<str>)>, Reply> {
        let until_index = until.index().expect("verified");
        Ok(
            if matches!(self.plan.nodes[until_index], PlanNode::Literal { .. })
                && matches!(self.input, ExecutionInput::Text(_))
            {
                self.step(cursor, depth + 1)?;
                let PlanNode::Literal { text } = &self.plan.nodes[until_index] else {
                    unreachable!("literal checked above")
                };
                let ExecutionInput::Text(input) = &self.input else {
                    unreachable!("text input checked above")
                };
                (cursor < self.end_cursor() && input[cursor..self.end_cursor()].starts_with(text))
                    .then_some((cursor + text.len(), literal_recovery_label()))
            } else {
                let sync = self.eval(until, cursor, depth + 1);
                (sync.is_success() && sync.offset > cursor).then_some((
                    sync.offset,
                    Arc::<str>::from(self.plan.nodes[until_index].operation_name()),
                ))
            },
        )
    }
}

pub(super) fn prepare_recovered_diagnostic(
    mut recovered_diagnostic: PlanDiagnostic,
    context: &[Arc<str>],
    max_context_depth: usize,
) -> PlanDiagnostic {
    recovered_diagnostic.severity = DiagnosticSeverity::Warning;
    let mut merged_context = SmallVec::new();
    merged_context.extend(context.iter().cloned());
    merged_context.extend(recovered_diagnostic.context.drain(..));
    recovered_diagnostic.context = merged_context;
    recovered_diagnostic.context.truncate(max_context_depth);

    recovered_diagnostic
}

fn delimiter_recovery_sync(
    input: &ExecutionInput<'_>,
    cursor: usize,
    delimiter_depth: &mut usize,
    open: &str,
    close: &str,
) -> Option<(usize, Arc<str>)> {
    let current = input.token(cursor).map(|token| {
        input
            .source()
            .get(token.lexeme_span().start..token.lexeme_span().end)
            .unwrap_or_default()
    });
    let text_match = |needle: &str| match input {
        ExecutionInput::Text(text) => text
            .get(cursor..)
            .is_some_and(|tail| tail.starts_with(needle)),
        ExecutionInput::Bytes(_) | ExecutionInput::Tokens { .. } => current == Some(needle),
    };
    if text_match(open) {
        *delimiter_depth = delimiter_depth.saturating_add(1);
        None
    } else if text_match(close) {
        if *delimiter_depth <= 1 {
            let end = match input {
                ExecutionInput::Text(_) => cursor.saturating_add(close.len()),
                ExecutionInput::Bytes(_) | ExecutionInput::Tokens { .. } => {
                    cursor.saturating_add(1)
                }
            };
            Some((end, Arc::<str>::from(format!("delimiter {close}"))))
        } else {
            *delimiter_depth -= 1;
            None
        }
    } else {
        None
    }
}

#[cfg(test)]
#[path = "recovery_control_tests.rs"]
mod tests;
