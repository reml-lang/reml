//! Byte matching, fixed-length slices, magic values, and binary diagnostics. Input is borrowed and return values are owned.

use crate::{
    CallbackHost, DiagnosticCause, Evaluator, ExecutionInput, PlanDiagnostic, PlanValue, Reply,
};
use std::borrow::Cow;

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_byte_range(
        &self,
        min: u8,
        max: u8,
        expected: impl Into<String>,
        start: usize,
    ) -> Reply {
        let ExecutionInput::Bytes(bytes) = &self.input else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        if start >= self.end_cursor() {
            return self.binary_failure("parse.binary.incomplete", start);
        }
        let byte = bytes[start];
        if (min..=max).contains(&byte) {
            Reply::success(PlanValue::Int(i64::from(byte)), start, start + 1)
        } else {
            Reply::failure(
                self.diagnostic(Cow::Owned(expected.into()), start),
                start,
                start,
            )
        }
    }

    pub(super) fn eval_magic(&self, expected: &[u8], start: usize) -> Reply {
        let Some(end) = start.checked_add(expected.len()) else {
            return self.binary_failure("parse.binary.offset_overflow", start);
        };
        let ExecutionInput::Bytes(bytes) = &self.input else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        if end > self.end_cursor() {
            return self.binary_failure("parse.binary.incomplete", start);
        }
        if bytes[start..end] != *expected {
            return self.binary_failure("parse.binary.magic_mismatch", start);
        }
        Reply::success(PlanValue::Bytes(expected.to_vec()), start, end)
    }

    pub(super) fn eval_take_bytes(&self, length: u32, start: usize) -> Reply {
        let length = length as usize;
        let Some(end) = start.checked_add(length) else {
            return self.binary_failure("parse.binary.offset_overflow", start);
        };
        let ExecutionInput::Bytes(bytes) = &self.input else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        if end > self.end_cursor() {
            self.binary_failure("parse.binary.incomplete", start)
        } else {
            Reply::success(PlanValue::Bytes(bytes[start..end].to_vec()), start, end)
        }
    }

    pub(super) fn eval_remaining_bytes(&self, start: usize) -> Reply {
        Reply::success(
            PlanValue::Int(self.end_cursor().saturating_sub(start) as i64),
            start,
            start,
        )
    }

    pub(super) fn binary_failure(&self, code: &str, offset: usize) -> Reply {
        let diagnostic = self.diagnostic("binary input", offset);
        finish_binary_failure(diagnostic, code, offset)
    }
}

fn finish_binary_failure(mut diagnostic: PlanDiagnostic, code: &str, offset: usize) -> Reply {
    diagnostic.code = Cow::Owned(code.to_owned());
    diagnostic.cause = if code.ends_with("limit_exceeded") {
        DiagnosticCause::Resource
    } else {
        DiagnosticCause::Syntactic
    };
    diagnostic.stage = Some("binary".into());
    let mut reply = Reply::failure(diagnostic, offset, offset);
    reply.resource_limited = code.ends_with("limit_exceeded");
    reply
}

#[cfg(test)]
#[path = "binary_terminals_tests.rs"]
mod tests;
