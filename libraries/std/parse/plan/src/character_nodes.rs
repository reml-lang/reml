//! Character consumption, set matching, and predicates. Only invoking a callback updates host state and counters.

use crate::{
    CallbackError, CallbackHost, CallbackRef, Evaluator, ExecutionInput, PlanValue, Reply,
};
use std::borrow::Cow;

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_item(&self, start: usize) -> Reply {
        match &self.input {
            ExecutionInput::Text(input) => input[start..]
                .chars()
                .next()
                .map(|value| {
                    Reply::success(PlanValue::Char(value), start, start + value.len_utf8())
                })
                .unwrap_or_else(|| Reply::failure(self.diagnostic("item", start), start, start)),
            ExecutionInput::Bytes(_) | ExecutionInput::Tokens { .. } => {
                self.resource("parse.plan.input_kind_mismatch", start)
            }
        }
    }

    pub(super) fn eval_char_set(&self, chars: &str, negated: bool, start: usize) -> Reply {
        let ExecutionInput::Text(input) = &self.input else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        let Some(value) = input[start..].chars().next() else {
            return Reply::failure(self.diagnostic("character set", start), start, start);
        };
        let contains = chars.chars().any(|candidate| candidate == value);
        if contains != negated {
            Reply::success(PlanValue::Char(value), start, start + value.len_utf8())
        } else {
            Reply::failure(self.diagnostic("character set", start), start, start)
        }
    }

    pub(super) fn eval_satisfy(
        &mut self,
        callback: &CallbackRef,
        expected: &str,
        start: usize,
    ) -> Reply {
        let Some(input) = (match &self.input {
            ExecutionInput::Text(input) => Some(*input),
            ExecutionInput::Bytes(_) | ExecutionInput::Tokens { .. } => None,
        }) else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        let Some(value) = input[start..].chars().next() else {
            return Reply::failure(
                self.diagnostic(Cow::Owned(expected.to_owned()), start),
                start,
                start,
            );
        };
        self.metrics.callback_count = self.metrics.callback_count.saturating_add(1);
        let result = self.host.invoke(callback, PlanValue::Char(value));
        self.finish_satisfy(result, value, expected, start)
    }

    fn finish_satisfy(
        &self,
        result: Result<PlanValue, CallbackError>,
        value: char,
        expected: &str,
        start: usize,
    ) -> Reply {
        match result {
            Ok(PlanValue::Bool(true)) => {
                Reply::success(PlanValue::Char(value), start, start + value.len_utf8())
            }
            Ok(PlanValue::Bool(false)) => Reply::failure(
                self.diagnostic(Cow::Owned(expected.to_owned()), start),
                start,
                start,
            ),
            Ok(_) => {
                let mut reply = self.resource("parse.plan.callback_output_type_mismatch", start);
                reply.resource_limited = false;
                reply.callback_failed = true;
                reply
            }
            Err(error) => {
                let mut reply = self.resource(&error.code, start);
                reply.resource_limited = false;
                reply.callback_failed = true;
                reply.diagnostics[0].context.push(error.message.into());
                reply.diagnostics[0].stage = Some("callback".into());
                reply
            }
        }
    }
    pub(super) fn eval_take_while(
        &mut self,
        callback: &CallbackRef,
        min: u32,
        start: usize,
    ) -> Reply {
        let Some(input) = (match &self.input {
            ExecutionInput::Text(input) => Some(*input),
            ExecutionInput::Bytes(_) | ExecutionInput::Tokens { .. } => None,
        }) else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        let mut end = start;
        let mut count = 0_u32;
        for (offset, value) in input[start..].char_indices() {
            self.metrics.callback_count = self.metrics.callback_count.saturating_add(1);
            let result = self.host.invoke(callback, PlanValue::Char(value));
            match self.take_while_callback_result(result, start + offset) {
                Ok(true) => {
                    end = start + offset + value.len_utf8();
                    count = count.saturating_add(1);
                }
                Ok(false) => break,
                Err(reply) => return reply,
            }
        }
        if count < min {
            Reply::failure(self.diagnostic("matching character", start), start, start)
        } else {
            Reply::success(PlanValue::Text(input[start..end].into()), start, end)
        }
    }

    fn take_while_callback_result(
        &self,
        result: Result<PlanValue, CallbackError>,
        offset: usize,
    ) -> Result<bool, Reply> {
        match result {
            Ok(PlanValue::Bool(value)) => Ok(value),
            Ok(_) => {
                let mut reply = self.resource("parse.plan.callback_output_type_mismatch", offset);
                reply.resource_limited = false;
                reply.callback_failed = true;
                Err(reply)
            }
            Err(error) => {
                let mut reply = self.resource(&error.code, offset);
                reply.resource_limited = false;
                reply.callback_failed = true;
                reply.diagnostics[0].message = Some(error.message);
                reply.diagnostics[0].stage = Some("callback".into());
                Err(reply)
            }
        }
    }
}

#[cfg(test)]
#[path = "character_nodes_tests.rs"]
mod tests;
