//! Separated repetition. Separates first-item handling, collection, and minimum counts while limiting ownership of the buffer and cursor.

use crate::{CallbackHost, Evaluator, NodeId, PlanValue, Reply};

struct SeparatedProgress {
    offset: usize,
    values: Vec<PlanValue>,
}

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_separated(
        &mut self,
        item: NodeId,
        separator: NodeId,
        min: u32,
        allow_trailing: bool,
        start: usize,
        depth: usize,
    ) -> Reply {
        let mut first = self.eval(item, start, depth + 1);
        let Some(first_value) = first.value.take() else {
            if min == 0 && !first.consumed && !first.committed {
                return Reply::success(PlanValue::List(Vec::new()), start, start);
            }
            return first;
        };
        if first.offset == start {
            return self.resource("parse.repeat.empty_success", start);
        }
        let aggregate = first;
        let progress = SeparatedProgress {
            offset: aggregate.offset,
            values: vec![first_value],
        };
        let (aggregate, progress) = match self.collect_separated(
            item,
            separator,
            allow_trailing,
            depth,
            aggregate,
            progress,
        ) {
            Ok(collected) => collected,
            Err(reply) => return reply,
        };
        self.finish_separated(aggregate, progress, min, start)
    }

    fn collect_separated(
        &mut self,
        item: NodeId,
        separator: NodeId,
        allow_trailing: bool,
        depth: usize,
        mut aggregate: Reply,
        mut progress: SeparatedProgress,
    ) -> Result<(Reply, SeparatedProgress), Reply> {
        loop {
            if progress.values.len() >= self.limits.max_repeat_items {
                return Err(self.resource("parse.resource.repeat_limit", progress.offset));
            }
            let separator_reply = self.eval(separator, progress.offset, depth + 1);
            if !separator_reply.is_success() {
                if separator_reply.consumed
                    || separator_reply.committed
                    || separator_reply.resource_limited
                    || separator_reply.callback_failed
                {
                    return Err(separator_reply);
                }
                break;
            }
            if separator_reply.offset == progress.offset {
                return Err(self.resource("parse.repeat.empty_success", progress.offset));
            }
            let mut item_reply = self.eval(item, separator_reply.offset, depth + 1);
            if let Some(value) = item_reply.value.take() {
                if item_reply.offset == separator_reply.offset {
                    return Err(self.resource("parse.repeat.empty_success", progress.offset));
                }
                let next_offset = item_reply.offset;
                aggregate.inherit_suffix(separator_reply);
                aggregate.inherit_suffix(item_reply);
                progress.values.push(value);
                progress.offset = next_offset;
                continue;
            }
            if allow_trailing && !item_reply.consumed && !item_reply.committed {
                let next_offset = separator_reply.offset;
                aggregate.inherit_suffix(separator_reply);
                progress.offset = next_offset;
                break;
            }
            item_reply.inherit_prefix(separator_reply);
            return Err(item_reply);
        }
        Ok((aggregate, progress))
    }

    fn finish_separated(
        &self,
        mut aggregate: Reply,
        progress: SeparatedProgress,
        min: u32,
        start: usize,
    ) -> Reply {
        if progress.values.len() < min as usize {
            return Reply::failure(
                self.diagnostic(format!("at least {min} separated items"), progress.offset),
                start,
                progress.offset,
            );
        }
        aggregate.value = Some(PlanValue::List(progress.values));
        aggregate.offset = progress.offset;
        aggregate.consumed |= progress.offset > start;
        aggregate
    }
}

#[cfg(test)]
#[path = "separated_repetition_tests.rs"]
mod tests;
