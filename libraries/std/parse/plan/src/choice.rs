//! Choice evaluation and counters, with pure merging of owned failures and diagnostics.

use crate::{CallbackHost, Evaluator, NodeId, Reply};

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_choice(
        &mut self,
        alternatives: &[NodeId],
        start: usize,
        depth: usize,
    ) -> Reply {
        let mut farthest: Option<Reply> = None;
        for (index, alternative) in alternatives.iter().enumerate() {
            let reply = self.eval(*alternative, start, depth + 1);
            if reply.is_success()
                || reply.consumed
                || reply.committed
                || reply.resource_limited
                || reply.callback_failed
            {
                return reply;
            }
            if index + 1 < alternatives.len() || self.limits.public_limits.is_none() {
                if let Err(failure) = self.backtrack(start) {
                    return failure;
                }
            }
            merge_choice_failure(&mut farthest, reply, self.limits.max_expected_items);
        }
        farthest
            .unwrap_or_else(|| Reply::failure(self.diagnostic("alternative", start), start, start))
    }
}

fn merge_choice_failure(farthest: &mut Option<Reply>, reply: Reply, max_expected_items: usize) {
    match farthest.as_mut() {
        Some(previous) if previous.offset == reply.offset => {
            for diagnostic in reply.diagnostics {
                if let Some(existing) = previous.diagnostics.first_mut() {
                    existing.expected.extend(diagnostic.expected);
                    existing.expected.sort_unstable();
                    existing.expected.dedup();
                    while existing.expected.len() > max_expected_items {
                        existing.expected.pop();
                    }
                }
            }
        }
        Some(previous) if previous.offset > reply.offset => {}
        _ => *farthest = Some(reply),
    }
}

#[cfg(test)]
#[path = "choice_tests.rs"]
mod tests;
