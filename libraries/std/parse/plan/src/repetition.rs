//! Fixed-literal optimization and general repetition. A single progress record owns the cursor, count, and value buffer.

use crate::{CallbackHost, Evaluator, ExecutionInput, NodeId, PlanNode, PlanValue, Reply};
use std::sync::Arc;

struct RepeatProgress {
    offset: usize,
    values: Vec<PlanValue>,
    count: usize,
}

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_repeat(
        &mut self,
        child: NodeId,
        min: u32,
        max: Option<u32>,
        discard: bool,
        start: usize,
        depth: usize,
    ) -> Reply {
        if max == Some(min) {
            let child_index = child.index().expect("verified");
            if matches!(
                &self.plan.nodes[child_index],
                PlanNode::Literal { text } if !text.is_empty()
            ) && matches!(self.input, ExecutionInput::Text(_))
            {
                return self.eval_fixed_literal_repeat(
                    child,
                    child_index,
                    min,
                    discard,
                    start,
                    depth,
                );
            }
        }
        self.eval_general_repeat(child, min, max, discard, start, depth)
    }

    fn eval_fixed_literal_repeat(
        &mut self,
        child: NodeId,
        child_index: usize,
        min: u32,
        discard: bool,
        start: usize,
        depth: usize,
    ) -> Reply {
        let target = min as usize;
        let PlanNode::Literal { text } = &self.plan.nodes[child_index] else {
            unreachable!("literal checked above")
        };
        let literal_value = Arc::<str>::from(text.as_str());
        let mut progress = RepeatProgress {
            offset: start,
            values: if discard {
                Vec::new()
            } else {
                Vec::with_capacity(target.min(self.limits.max_repeat_items))
            },
            count: 0,
        };
        while progress.count < target {
            match self.fixed_literal_step(
                child,
                child_index,
                depth,
                discard,
                &literal_value,
                &mut progress,
            ) {
                Ok(true) => {}
                Ok(false) => break,
                Err(reply) => return reply,
            }
        }
        self.finish_literal_repeat(progress, target, min, discard, start)
    }

    fn fixed_literal_step(
        &mut self,
        child: NodeId,
        child_index: usize,
        depth: usize,
        discard: bool,
        literal_value: &Arc<str>,
        progress: &mut RepeatProgress,
    ) -> Result<bool, Reply> {
        if progress.count >= self.limits.max_repeat_items {
            return Err(self.resource("parse.resource.repeat_limit", progress.offset));
        }
        self.prepare_node(child, progress.offset, depth + 1)?;
        let PlanNode::Literal { text } = &self.plan.nodes[child_index] else {
            unreachable!("literal checked above")
        };
        let ExecutionInput::Text(input) = &self.input else {
            unreachable!("text input checked above")
        };
        if progress.offset.saturating_add(text.len()) > self.end_cursor()
            || !input[progress.offset..].starts_with(text)
        {
            return Ok(false);
        }
        if !discard {
            progress.values.push(PlanValue::Text(literal_value.clone()));
        }
        progress.offset += text.len();
        progress.count += 1;
        self.metrics.repeat_item_count = self.metrics.repeat_item_count.saturating_add(1);
        Ok(true)
    }

    fn finish_literal_repeat(
        &self,
        progress: RepeatProgress,
        target: usize,
        min: u32,
        discard: bool,
        start: usize,
    ) -> Reply {
        if progress.count < target {
            return Reply::failure(
                self.diagnostic(format!("at least {min} repetitions"), progress.offset),
                start,
                progress.offset,
            );
        }
        Reply::success(
            if discard {
                PlanValue::Unit
            } else {
                PlanValue::List(progress.values)
            },
            start,
            progress.offset,
        )
    }

    fn eval_general_repeat(
        &mut self,
        child: NodeId,
        min: u32,
        max: Option<u32>,
        discard: bool,
        start: usize,
        depth: usize,
    ) -> Reply {
        let mut progress = RepeatProgress {
            offset: start,
            values: if discard {
                Vec::new()
            } else {
                Vec::with_capacity((max.unwrap_or(min) as usize).min(self.limits.max_repeat_items))
            },
            count: 0,
        };
        let mut aggregate = Reply::success(PlanValue::Unit, start, start);
        aggregate.diagnostics.reserve(
            (max.unwrap_or(min) as usize)
                .min(self.limits.max_repeat_items)
                .min(self.limits.max_diagnostics),
        );
        loop {
            if max.is_some_and(|max| progress.count >= max as usize) {
                break;
            }
            if progress.count >= self.limits.max_repeat_items {
                return self.resource("parse.resource.repeat_limit", progress.offset);
            }
            let mut reply = self.eval(child, progress.offset, depth + 1);
            if let Some(value) = reply.value.take() {
                if reply.offset == progress.offset {
                    return self.resource("parse.repeat.empty_success", progress.offset);
                }
                self.accept_repeat_value(&mut progress, &mut aggregate, reply, value, discard);
                continue;
            }
            if reply.consumed || reply.committed || reply.resource_limited || reply.callback_failed
            {
                reply.inherit_prefix(aggregate);
                return reply;
            }
            break;
        }
        self.finish_general_repeat(progress, aggregate, min, discard, start)
    }

    fn accept_repeat_value(
        &mut self,
        progress: &mut RepeatProgress,
        aggregate: &mut Reply,
        reply: Reply,
        value: PlanValue,
        discard: bool,
    ) {
        progress.count += 1;
        self.metrics.repeat_item_count = self.metrics.repeat_item_count.saturating_add(1);
        if !discard {
            progress.values.push(value);
        }
        progress.offset = reply.offset;
        aggregate.inherit_suffix(reply);
    }

    fn finish_general_repeat(
        &self,
        progress: RepeatProgress,
        mut aggregate: Reply,
        min: u32,
        discard: bool,
        start: usize,
    ) -> Reply {
        if progress.count < min as usize {
            return Reply::failure(
                self.diagnostic(format!("at least {min} repetitions"), progress.offset),
                start,
                progress.offset,
            );
        }
        aggregate.value = Some(if discard {
            PlanValue::Unit
        } else {
            PlanValue::List(progress.values)
        });
        aggregate.offset = progress.offset;
        aggregate.consumed |= progress.offset > start;
        aggregate
    }
}

#[cfg(test)]
#[path = "repetition_tests.rs"]
mod tests;
