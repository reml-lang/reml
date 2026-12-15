//! Backtracking, lookahead, and commit. The evaluator handles layout snapshots and counters. Value transformations depend only on `Reply`.

use crate::{CallbackHost, Evaluator, NodeId, PlanValue, Reply};
use std::borrow::Cow;

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_attempt(&mut self, child: NodeId, start: usize, depth: usize) -> Reply {
        let mut reply = self.eval(child, start, depth + 1);
        if !reply.is_success() && !reply.committed {
            if self.limits.public_limits.is_none()
                || (reply.consumed && !reply.resource_limited && !reply.callback_failed)
            {
                if let Err(failure) = self.backtrack(start) {
                    return failure;
                }
            }
            reply.consumed = false;
        }
        reply
    }

    pub(super) fn eval_optional(&mut self, child: NodeId, start: usize, depth: usize) -> Reply {
        let reply = self.eval(child, start, depth + 1);
        finish_optional(reply, start)
    }

    pub(super) fn eval_lookahead(&mut self, child: NodeId, start: usize, depth: usize) -> Reply {
        let layout = self.layout.clone();
        let reply = self.eval(child, start, depth + 1);
        self.layout = layout;
        finish_lookahead(reply, start)
    }

    pub(super) fn eval_not_followed_by(
        &mut self,
        child: NodeId,
        expected: &str,
        start: usize,
        depth: usize,
    ) -> Reply {
        let layout = self.layout.clone();
        let reply = self.eval(child, start, depth + 1);
        self.layout = layout;
        if reply.is_success() {
            Reply::failure(
                self.diagnostic(Cow::Owned(expected.to_owned()), start),
                start,
                start,
            )
        } else if reply.consumed
            || reply.committed
            || reply.resource_limited
            || reply.callback_failed
        {
            reply
        } else {
            Reply::success(PlanValue::Unit, start, start)
        }
    }

    pub(super) fn eval_cut(&mut self, child: NodeId, start: usize, depth: usize) -> Reply {
        let mut reply = self.eval(child, start, depth + 1);
        if !reply.is_success() {
            reply.committed = true;
        }
        reply
    }
}

fn finish_optional(mut reply: Reply, start: usize) -> Reply {
    if let Some(value) = reply.value.take() {
        reply.value = Some(PlanValue::Variant {
            tag: "Some".into(),
            values: vec![value],
        });
        reply
    } else if !reply.consumed
        && !reply.committed
        && !reply.resource_limited
        && !reply.callback_failed
    {
        Reply::success(
            PlanValue::Variant {
                tag: "None".into(),
                values: Vec::new(),
            },
            start,
            start,
        )
    } else {
        reply
    }
}

fn finish_lookahead(mut reply: Reply, start: usize) -> Reply {
    reply.consumed = false;
    if reply.is_success() {
        reply.offset = start;
        reply.committed = false;
    }
    reply
}

pub(super) fn committed(start: usize) -> Reply {
    let mut reply = Reply::success(PlanValue::Unit, start, start);
    reply.committed = true;
    reply
}

#[cfg(test)]
#[path = "backtracking_tests.rs"]
mod tests;
