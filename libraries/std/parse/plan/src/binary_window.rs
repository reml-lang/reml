//! Length-delimited substreams. Separates bounds calculation, borrowing and restoring limits, and mapping child results.

use crate::{CallbackHost, Endianness, Evaluator, NodeId, PlanValue, Reply};

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_length_prefixed(
        &mut self,
        prefix_width: u8,
        endian: Endianness,
        max_length: u64,
        child: NodeId,
        start: usize,
        depth: usize,
    ) -> Reply {
        let prefix = self.eval_unsigned(prefix_width, endian, start);
        let length = match prefix.value.as_ref() {
            Some(PlanValue::Int(length)) => *length,
            _ => return prefix,
        };
        let prefix_end = prefix.offset;
        let body_end = match bounded_body_end(length, max_length, prefix_end) {
            Ok(body_end) => body_end,
            Err(code) => return self.binary_failure(code, start),
        };
        if body_end > self.end_cursor() {
            return self.binary_failure("parse.binary.incomplete", prefix_end);
        }
        let child_reply = self.eval_bounded_child(child, prefix_end, body_end, depth);
        self.finish_bounded_child(child_reply, body_end, start)
    }

    fn eval_bounded_child(
        &mut self,
        child: NodeId,
        prefix_end: usize,
        body_end: usize,
        depth: usize,
    ) -> Reply {
        let previous_limit = self.cursor_limit.replace(body_end);
        let child_reply = self.eval(child, prefix_end, depth + 1);
        self.cursor_limit = previous_limit;
        child_reply
    }

    fn finish_bounded_child(&self, mut child_reply: Reply, body_end: usize, start: usize) -> Reply {
        if child_reply.is_success() && child_reply.offset != body_end {
            return self.binary_failure("parse.binary.substream_remaining", child_reply.offset);
        }
        if child_reply.is_success() {
            child_reply.offset = body_end;
            child_reply.consumed = body_end > start;
        }
        child_reply
    }
}

fn bounded_body_end(
    length: i64,
    max_length: u64,
    prefix_end: usize,
) -> Result<usize, &'static str> {
    let Ok(length) = u64::try_from(length) else {
        return Err("parse.binary.length_overflow");
    };
    if length > max_length {
        return Err("parse.binary.length_limit_exceeded");
    }
    let Ok(length) = usize::try_from(length) else {
        return Err("parse.binary.length_overflow");
    };
    let Some(body_end) = prefix_end.checked_add(length) else {
        return Err("parse.binary.offset_overflow");
    };
    Ok(body_end)
}

#[cfg(test)]
#[path = "binary_window_tests.rs"]
mod tests;
