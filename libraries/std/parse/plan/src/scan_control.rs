//! Searches for terminators and synchronization points. Each loop owns its cursor and scan count, and shared evaluation handles child steps and rollback.

use crate::{CallbackHost, Evaluator, ExecutionInput, NodeId, PlanValue, Reply};

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_till(&mut self, end: NodeId, start: usize, depth: usize) -> Reply {
        if !matches!(self.input, ExecutionInput::Text(_)) {
            return self.resource("parse.plan.input_kind_mismatch", start);
        }
        let mut cursor = start;
        loop {
            let mut ending = self.eval(end, cursor, depth + 1);
            if ending.is_success() {
                return Reply::success(
                    PlanValue::Text(self.input.source()[start..cursor].into()),
                    start,
                    cursor,
                );
            }
            if ending.committed || ending.resource_limited || ending.callback_failed {
                ending.consumed |= cursor > start;
                return ending;
            }
            let Some(next) = self.input.next_cursor(cursor) else {
                return Reply::failure(
                    self.diagnostic("terminating parser", cursor),
                    start,
                    cursor,
                );
            };
            cursor = next;
        }
    }

    pub(super) fn eval_sync_to(&mut self, sync: NodeId, start: usize, depth: usize) -> Reply {
        let mut cursor = start;
        let mut scanned = 0usize;
        loop {
            let mut synchronized = self.eval(sync, cursor, depth + 1);
            if synchronized.is_success() {
                return self.finish_sync_success(synchronized, cursor, start);
            }
            if synchronized.consumed
                || synchronized.committed
                || synchronized.resource_limited
                || synchronized.callback_failed
            {
                synchronized.consumed |= cursor > start;
                return synchronized;
            }
            let Some(next) = self.input.next_cursor(cursor) else {
                return Reply::failure(
                    self.diagnostic("synchronization point", cursor),
                    start,
                    cursor,
                );
            };
            scanned = scanned.saturating_add(next.saturating_sub(cursor));
            if scanned > self.limits.max_recovery_scan {
                return self.budget_failure(
                    "parse.resource.recovery_scan_limit",
                    "max_recovery_scan",
                    scanned as u64,
                    cursor,
                );
            }
            cursor = next;
        }
    }

    fn finish_sync_success(&self, mut synchronized: Reply, cursor: usize, start: usize) -> Reply {
        if synchronized.offset == cursor {
            let mut diagnostic = self.diagnostic("progressing sync parser", start);
            diagnostic.code = "parse.sync.empty_success".into();
            return Reply::failure(diagnostic, start, start);
        }
        synchronized.value = Some(PlanValue::Unit);
        synchronized.consumed = true;
        synchronized
    }
}

#[cfg(test)]
#[path = "scan_control_tests.rs"]
mod tests;
