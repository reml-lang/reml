//! Shared evaluator diagnostics. Source positions, display projection, and callback diagnostics are separate from host and state updates.

use crate::{
    ByteSpan, CallbackError, CallbackHost, DiagnosticCause, DiagnosticSeverity, Evaluator,
    ExecutionInput, PlanDiagnostic, Reply,
};
use smallvec::SmallVec;
use std::{borrow::Cow, collections::BTreeMap};

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn diagnostic(
        &self,
        expected: impl Into<Cow<'static, str>>,
        cursor: usize,
    ) -> PlanDiagnostic {
        let mut diagnostic = input_diagnostic(&self.input, expected, cursor);
        if self.limits.public_limits.is_some() {
            diagnostic.expected.truncate(self.limits.max_expected_items);
        }
        diagnostic
    }
    pub(super) fn resource(&self, code: &str, cursor: usize) -> Reply {
        let mut reply = Reply::resource(code, cursor);
        reply.diagnostics[0] = PlanDiagnostic::resource(code, self.input.byte_offset(cursor));
        reply
    }
    pub(super) fn budget_failure(&self, code: &str, key: &str, used: u64, cursor: usize) -> Reply {
        let mut reply = Reply::resource(code, cursor);
        reply.diagnostics[0] =
            self.limits
                .budget_diagnostic(code, key, used, self.input.byte_offset(cursor));
        reply
    }
    pub(super) fn dynamic_callback_failure(
        &self,
        error: CallbackError,
        start: usize,
        end: usize,
    ) -> Reply {
        let mut reply = Reply::failure(
            dynamic_callback_diagnostic(
                error,
                ByteSpan {
                    start: self.input.byte_offset(start),
                    end: self.input.byte_offset(end),
                },
            ),
            start,
            end,
        );
        reply.callback_failed = true;
        reply
    }
}

fn input_diagnostic(
    input: &ExecutionInput<'_>,
    expected: impl Into<Cow<'static, str>>,
    cursor: usize,
) -> PlanDiagnostic {
    if let ExecutionInput::Text(text) = input {
        return PlanDiagnostic::expected_text(
            text.get(cursor..).unwrap_or_default(),
            cursor,
            [expected],
        );
    }
    let start = input.byte_offset(cursor);
    let end_cursor = input.next_cursor(cursor).unwrap_or(cursor);
    let end = input.byte_offset(end_cursor);
    let unexpected = unexpected_input(input, cursor, start, end);
    let mut diagnostic = PlanDiagnostic::expected(expected, start);
    diagnostic.unexpected = unexpected;
    diagnostic.primary_span = Some(ByteSpan { start, end });
    diagnostic
}

fn unexpected_input(
    input: &ExecutionInput<'_>,
    cursor: usize,
    start: usize,
    end: usize,
) -> Option<String> {
    match input {
        ExecutionInput::Text(text) => text
            .get(start..end)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .or_else(|| Some("<eof>".into())),
        ExecutionInput::Bytes(bytes) => bytes
            .get(start)
            .map(|byte| format!("0x{byte:02x}"))
            .or_else(|| Some("<eof>".into())),
        ExecutionInput::Tokens { .. } => input
            .token(cursor)
            .map(|token| {
                input
                    .source()
                    .get(token.lexeme_span().start..token.lexeme_span().end)
                    .unwrap_or_default()
                    .to_owned()
            })
            .or_else(|| Some("<eof>".into())),
    }
}

fn dynamic_callback_diagnostic(error: CallbackError, span: ByteSpan) -> PlanDiagnostic {
    PlanDiagnostic {
        code: Cow::Owned(error.code),
        message: Some(error.message),
        severity: DiagnosticSeverity::Error,
        cause: DiagnosticCause::Callback,
        unexpected: None,
        expected: SmallVec::new(),
        context: SmallVec::new(),
        secondary_spans: Vec::new(),
        primary_span: Some(span),
        action: None,
        stage: Some("callback".into()),
        notes: Vec::new(),
        extensions: BTreeMap::new(),
        fix: None,
    }
}

#[cfg(test)]
#[path = "evaluator_diagnostics_tests.rs"]
mod tests;
