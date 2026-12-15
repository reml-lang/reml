//! Evaluation windows and step and depth limits. The evaluator owns counters, and limit checks use only copied inputs.
use crate::{CallbackHost, Evaluator, Reply};

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn end_cursor(&self) -> usize {
        bounded_end(self.cursor_limit, self.input.end_cursor())
    }
    pub(super) fn step(&mut self, offset: usize, depth: usize) -> Result<(), Reply> {
        self.metrics.steps = self.metrics.steps.saturating_add(1);
        self.metrics.max_call_depth = self.metrics.max_call_depth.max(depth);
        if let Some(code) = step_failure(
            self.metrics.steps,
            depth,
            self.limits.max_steps,
            self.limits.max_call_depth,
        ) {
            let (key, used) = if code == "parse.resource.step_limit" {
                ("max_steps", self.metrics.steps)
            } else {
                ("max_depth", depth as u64)
            };
            return Err(self.budget_failure(code, key, used, offset));
        }
        Ok(())
    }

    pub(super) fn backtrack(&mut self, offset: usize) -> Result<(), Reply> {
        self.metrics.backtrack_count = self.metrics.backtrack_count.saturating_add(1);
        if self.metrics.backtrack_count > self.limits.max_backtracks {
            return Err(self.budget_failure(
                "parser.budget.backtracks",
                "max_backtracks",
                self.metrics.backtrack_count,
                offset,
            ));
        }
        Ok(())
    }
}

fn bounded_end(cursor_limit: Option<usize>, input_end: usize) -> usize {
    cursor_limit.unwrap_or(input_end).min(input_end)
}

fn step_failure(
    steps: u64,
    depth: usize,
    max_steps: u64,
    max_depth: usize,
) -> Option<&'static str> {
    if steps > max_steps {
        Some("parse.resource.step_limit")
    } else if depth > max_depth {
        Some("parse.resource.depth_limit")
    } else {
        None
    }
}

#[cfg(test)]
#[path = "evaluator_limits_tests.rs"]
mod tests;
