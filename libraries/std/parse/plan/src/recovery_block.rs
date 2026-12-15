//! Block recovery. Evaluates opening and closing parsers, bounds scanning by cursor distance, and limits diagnostic and value ownership.

use crate::{
    recovery_control::prepare_recovered_diagnostic, ByteSpan, CallbackHost, Evaluator, NodeId,
    PlanDiagnostic, PlanValue, RecoveryAction, Reply,
};
use std::sync::Arc;

pub(super) struct BlockRecoverySpec<'a> {
    pub(super) open: NodeId,
    pub(super) close: NodeId,
    pub(super) value: &'a PlanValue,
    pub(super) context: &'a [Arc<str>],
}

struct BlockRecoveryScan {
    cursor: usize,
    scanned: usize,
    delimiter_depth: usize,
}

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_recover_block_if_enabled(
        &mut self,
        child: NodeId,
        spec: BlockRecoverySpec<'_>,
        start: usize,
        depth: usize,
    ) -> Reply {
        if self.limits.recovery_enabled {
            self.eval_recover_block(
                child,
                spec.open,
                spec.close,
                spec.value,
                spec.context,
                start,
                depth,
            )
        } else {
            self.eval(child, start, depth + 1)
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn eval_recover_block(
        &mut self,
        child: NodeId,
        open: NodeId,
        close: NodeId,
        value: &PlanValue,
        context: &[Arc<str>],
        start: usize,
        depth: usize,
    ) -> Reply {
        let failure = self.eval(child, start, depth + 1);
        if failure.is_success() || failure.resource_limited || failure.callback_failed {
            return failure;
        }
        if self.metrics.recovered_count >= self.limits.max_diagnostics as u64 {
            return self.budget_failure(
                "parse.resource.diagnostic_limit",
                "max_diagnostics",
                self.metrics.recovered_count.saturating_add(1),
                start,
            );
        }
        self.scan_recover_block(
            failure,
            BlockRecoverySpec {
                open,
                close,
                value,
                context,
            },
            start,
            depth,
        )
    }

    fn scan_recover_block(
        &mut self,
        failure: Reply,
        spec: BlockRecoverySpec<'_>,
        start: usize,
        depth: usize,
    ) -> Reply {
        let BlockRecoverySpec {
            open,
            close,
            value,
            context,
        } = spec;
        let mut progress = BlockRecoveryScan {
            cursor: start,
            scanned: 0,
            delimiter_depth: 0,
        };
        loop {
            if progress.scanned > self.limits.max_recovery_scan {
                return self.budget_failure(
                    "parse.resource.recovery_scan_limit",
                    "max_recovery_scan",
                    progress.scanned as u64,
                    progress.cursor,
                );
            }
            let opened = self.eval(open, progress.cursor, depth + 1);
            if opened.is_success() {
                if opened.offset == progress.cursor {
                    return self.resource("parse.recovery.empty_delimiter", progress.cursor);
                }
                progress.delimiter_depth = progress.delimiter_depth.saturating_add(1);
                progress.cursor = opened.offset;
                progress.scanned = progress.cursor.saturating_sub(start);
                continue;
            }
            if opened.consumed
                || opened.committed
                || opened.resource_limited
                || opened.callback_failed
            {
                return opened;
            }

            let closed = self.eval(close, progress.cursor, depth + 1);
            if closed.is_success() {
                if closed.offset == progress.cursor {
                    return self.resource("parse.recovery.empty_delimiter", progress.cursor);
                }
                progress.cursor = closed.offset;
                if progress.delimiter_depth <= 1 {
                    return self.finish_block_recovery(
                        failure,
                        value,
                        context,
                        start,
                        progress.cursor,
                    );
                }
                progress.delimiter_depth = progress.delimiter_depth.saturating_sub(1);
                progress.scanned = progress.cursor.saturating_sub(start);
                continue;
            }
            if closed.consumed
                || closed.committed
                || closed.resource_limited
                || closed.callback_failed
            {
                return closed;
            }

            let Some(next) = self.input.next_cursor(progress.cursor) else {
                return failure;
            };
            progress.cursor = next;
            progress.scanned = progress.cursor.saturating_sub(start);
        }
    }

    fn finish_block_recovery(
        &mut self,
        mut failure: Reply,
        value: &PlanValue,
        context: &[Arc<str>],
        start: usize,
        cursor: usize,
    ) -> Reply {
        let start_byte = self.input.byte_offset(start);
        let end_byte = self.input.byte_offset(cursor);
        let span = ByteSpan {
            start: start_byte,
            end: end_byte,
        };
        let diagnostic = failure
            .diagnostics
            .pop()
            .unwrap_or_else(|| self.diagnostic("valid input", start));
        let diagnostic =
            block_recovery_diagnostic(diagnostic, context, self.limits.max_context_depth, span);
        self.metrics.recovered_count = self.metrics.recovered_count.saturating_add(1);
        Reply {
            value: Some(value.clone()),
            offset: cursor,
            consumed: cursor > start,
            committed: false,
            recovered: true,
            callback_failed: false,
            resource_limited: false,
            diagnostics: vec![diagnostic],
        }
    }
}

fn block_recovery_diagnostic(
    mut diagnostic: PlanDiagnostic,
    context: &[Arc<str>],
    max_context_depth: usize,
    span: ByteSpan,
) -> PlanDiagnostic {
    diagnostic.code = "parse.recovered.skip".into();
    let mut diagnostic = prepare_recovered_diagnostic(diagnostic, context, max_context_depth);
    diagnostic.primary_span = Some(span.clone());
    diagnostic.action = Some(RecoveryAction::Skip {
        span,
        until: "block close".into(),
    });
    diagnostic
}

#[cfg(test)]
#[path = "recovery_block_tests.rs"]
mod tests;
