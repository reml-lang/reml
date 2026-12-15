//! Evaluates text nodes for numbers, strings, and characters. Borrows input and diagnostic context and delegates to pure scanners.

use crate::literal_scan::{
    parse_char_literal_at, parse_string_literal_at, scan_ascii_digits, scan_float_end,
    LiteralFailure,
};
use crate::{
    ByteSpan, CallbackHost, DiagnosticCause, DiagnosticSeverity, Evaluator, ExecutionInput,
    IntegerOutput, PlanDiagnostic, PlanValue, Reply, StringLiteralKind,
};
use smallvec::SmallVec;
use std::collections::BTreeMap;

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_float(&self, start: usize) -> Reply {
        let ExecutionInput::Text(input) = &self.input else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        match scan_float_end(input, start) {
            Some(end) => Reply::success(PlanValue::Text(input[start..end].into()), start, end),
            None => Reply::failure(
                self.diagnostic("floating-point literal", start),
                start,
                start,
            ),
        }
    }

    pub(super) fn eval_integer_auto(&self, start: usize) -> Reply {
        let ExecutionInput::Text(input) = &self.input else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        let bytes = input.as_bytes();
        let (radix, digits_start) = match bytes.get(start..start.saturating_add(2)) {
            Some([b'0', b'x' | b'X']) => (16_u8, start + 2),
            Some([b'0', b'o' | b'O']) => (8_u8, start + 2),
            Some([b'0', b'b' | b'B']) => (2_u8, start + 2),
            _ => (10_u8, start),
        };
        let (end, digits) = scan_ascii_digits(bytes, digits_start, radix);
        if digits == 0 {
            Reply::failure(self.diagnostic("integer literal", start), start, start)
        } else {
            Reply::success(
                PlanValue::Tuple(vec![
                    PlanValue::Int(i64::from(radix)),
                    PlanValue::Text(input[digits_start..end].into()),
                ]),
                start,
                end,
            )
        }
    }

    pub(super) fn eval_string_literal(&self, kind: &StringLiteralKind, start: usize) -> Reply {
        let ExecutionInput::Text(input) = &self.input else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        match parse_string_literal_at(input, start, kind) {
            Ok((value, end)) => Reply::success(PlanValue::Text(value.into()), start, end),
            Err(failure) => self.literal_failure(failure, start),
        }
    }

    pub(super) fn eval_char_literal(&self, start: usize) -> Reply {
        let ExecutionInput::Text(input) = &self.input else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        match parse_char_literal_at(input, start) {
            Ok((value, end)) => Reply::success(PlanValue::Char(value), start, end),
            Err(failure) => self.literal_failure(failure, start),
        }
    }

    pub(super) fn eval_integer(&self, radix: u8, output: IntegerOutput, start: usize) -> Reply {
        let ExecutionInput::Text(input) = &self.input else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        let bytes = input.as_bytes();
        let mut end = start;
        while end < bytes.len() && (bytes[end] as char).is_digit(u32::from(radix)) {
            end += 1;
        }
        if end == start {
            return Reply::failure(self.diagnostic("integer", start), start, start);
        }
        if output == IntegerOutput::Text {
            return Reply::success(PlanValue::Text(input[start..end].into()), start, end);
        }
        match i64::from_str_radix(&input[start..end], u32::from(radix)) {
            Ok(value) => Reply::success(PlanValue::Int(value), start, end),
            Err(_) => integer_range_failure(input, start, end),
        }
    }

    pub(super) fn literal_failure(&self, failure: LiteralFailure, start: usize) -> Reply {
        let mut diagnostic = self.diagnostic(failure.expected, failure.offset);
        diagnostic.code = failure.code.into();
        diagnostic.cause = DiagnosticCause::Lexical;
        diagnostic.stage = Some("literal".into());
        if failure.code.ends_with("_unterminated") {
            diagnostic.primary_span = Some(ByteSpan {
                start: self.input.byte_offset(start),
                end: self.input.byte_offset(failure.offset),
            });
            Reply::failure(diagnostic, start, start)
        } else {
            Reply::failure(diagnostic, start, failure.offset)
        }
    }
}

fn integer_range_failure(input: &str, start: usize, end: usize) -> Reply {
    Reply::failure(
        PlanDiagnostic {
            code: "parse.integer.out_of_range".into(),
            message: None,
            severity: DiagnosticSeverity::Error,
            cause: DiagnosticCause::Syntactic,
            unexpected: Some(input[start..end].into()),
            expected: SmallVec::new(),
            context: SmallVec::new(),
            secondary_spans: Vec::new(),
            primary_span: Some(ByteSpan { start, end }),
            action: None,
            stage: None,
            notes: Vec::new(),
            extensions: BTreeMap::new(),
            fix: None,
        },
        start,
        end,
    )
}

#[cfg(test)]
#[path = "scalar_terminals_tests.rs"]
mod tests;
