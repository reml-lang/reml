//! Repetition that checks the terminator first. The loop owns a single value buffer and cursor.

use crate::{CallbackHost, Evaluator, NodeId, PlanValue, Reply};

struct ManyTillProgress {
    values: Vec<PlanValue>,
    cursor: usize,
}

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_many_till(
        &mut self,
        item: NodeId,
        end: NodeId,
        start: usize,
        depth: usize,
    ) -> Reply {
        let mut aggregate = Reply::success(PlanValue::List(Vec::new()), start, start);
        let mut progress = ManyTillProgress {
            values: Vec::new(),
            cursor: start,
        };
        loop {
            let mut ending = self.eval(end, progress.cursor, depth + 1);
            if ending.is_success() {
                return finish_many_till(aggregate, progress.values, ending, start);
            }
            if ending.consumed
                || ending.committed
                || ending.resource_limited
                || ending.callback_failed
            {
                ending.inherit_prefix(aggregate);
                return ending;
            }
            if progress.values.len() >= self.limits.max_repeat_items {
                return self.resource("parse.resource.repeat_limit", progress.cursor);
            }
            let mut next = self.eval(item, progress.cursor, depth + 1);
            let Some(value) = next.value.take() else {
                next.inherit_prefix(aggregate);
                return next;
            };
            if next.offset == progress.cursor {
                return self.resource("parse.repeat.empty_success", progress.cursor);
            }
            progress.cursor = next.offset;
            progress.values.push(value);
            aggregate.inherit_suffix(next);
        }
    }
}

fn finish_many_till(
    mut aggregate: Reply,
    values: Vec<PlanValue>,
    ending: Reply,
    start: usize,
) -> Reply {
    let offset = ending.offset;
    aggregate.inherit_suffix(ending);
    aggregate.value = Some(PlanValue::List(values));
    aggregate.offset = offset;
    aggregate.consumed |= offset > start;
    aggregate
}

#[cfg(test)]
#[path = "terminated_repetition_tests.rs"]
mod tests;
