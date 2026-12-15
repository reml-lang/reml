//! Direct text matching and nested delimiter scanning. Each scan owns its cursor and nesting state.

use crate::text_support::case_fold;
use crate::{CallbackHost, DiagnosticCause, Evaluator, ExecutionInput, PlanValue, Reply};
use std::borrow::Cow;

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_text_literal(&self, text: &str, start: usize) -> Reply {
        let Some(input) = (match &self.input {
            ExecutionInput::Text(input) => Some(*input),
            ExecutionInput::Bytes(_) | ExecutionInput::Tokens { .. } => None,
        }) else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        if start.saturating_add(text.len()) <= self.end_cursor() && input[start..].starts_with(text)
        {
            Reply::success(PlanValue::Text(text.into()), start, start + text.len())
        } else {
            Reply::failure(
                self.diagnostic(Cow::Owned(text.to_owned()), start),
                start,
                start,
            )
        }
    }

    pub(super) fn eval_nested_delimited(&mut self, open: &str, close: &str, start: usize) -> Reply {
        let Some(input) = (match &self.input {
            ExecutionInput::Text(input) => Some(*input),
            ExecutionInput::Bytes(_) | ExecutionInput::Tokens { .. } => None,
        }) else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        if open.is_empty() || close.is_empty() || !input[start..].starts_with(open) {
            return Reply::failure(
                self.diagnostic(Cow::Owned(open.to_owned()), start),
                start,
                start,
            );
        }
        let mut cursor = start;
        let mut nesting = 0_usize;
        while cursor < self.end_cursor() {
            let rest = &input[cursor..self.end_cursor()];
            if rest.starts_with(open) {
                nesting = nesting.saturating_add(1);
                if let Err(reply) = self.check_delimiter_budget(nesting, start, cursor) {
                    return reply;
                }
                cursor += open.len();
                continue;
            }
            if rest.starts_with(close) {
                nesting = nesting.saturating_sub(1);
                cursor += close.len();
                if nesting == 0 {
                    return Reply::success(PlanValue::Unit, start, cursor);
                }
                continue;
            }
            let Some(ch) = rest.chars().next() else {
                break;
            };
            cursor += ch.len_utf8();
        }
        Reply::failure(
            self.diagnostic(Cow::Owned(close.to_owned()), cursor),
            start,
            cursor,
        )
    }

    pub(super) fn eval_case_insensitive_literal(&self, text: &str, start: usize) -> Reply {
        let Some(input) = (match &self.input {
            ExecutionInput::Text(input) => Some(*input),
            ExecutionInput::Bytes(_) | ExecutionInput::Tokens { .. } => None,
        }) else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        let expected = case_fold(text);
        let (matched, end) = scan_case_folded_prefix(input, &expected, start, self.end_cursor());
        matched.map_or_else(
            || {
                Reply::failure(
                    self.diagnostic(Cow::Owned(text.to_owned()), start),
                    start,
                    start,
                )
            },
            |matched| Reply::success(PlanValue::Text(matched.into()), start, end),
        )
    }

    fn check_delimiter_budget(
        &mut self,
        nesting: usize,
        start: usize,
        cursor: usize,
    ) -> Result<(), Reply> {
        if nesting > 1 {
            self.metrics.steps = self.metrics.steps.saturating_add(1);
        }
        self.metrics.max_call_depth = self.metrics.max_call_depth.max(nesting);
        if self.metrics.steps > self.limits.max_steps {
            return Err(self.budget_failure(
                "parse.resource.step_limit",
                "max_steps",
                self.metrics.steps,
                cursor,
            ));
        }
        if nesting > self.limits.max_call_depth {
            if self.limits.public_limits.is_some() {
                return Err(self.budget_failure(
                    "parse.resource.depth_limit",
                    "max_depth",
                    nesting as u64,
                    cursor,
                ));
            }
            let mut diagnostic = self.diagnostic("nesting depth", cursor);
            diagnostic.code = "parse.resource.depth_limit".into();
            diagnostic.cause = DiagnosticCause::Resource;
            diagnostic.stage = Some("execution".into());
            let mut reply = Reply::failure(diagnostic, start, cursor);
            reply.resource_limited = true;
            return Err(reply);
        }
        Ok(())
    }
}

fn scan_case_folded_prefix(
    input: &str,
    expected: &str,
    start: usize,
    end_cursor: usize,
) -> (Option<String>, usize) {
    let mut end = start;
    let mut matched = None;
    for ch in input[start..end_cursor].chars() {
        end += ch.len_utf8();
        let candidate = &input[start..end];
        let folded = case_fold(candidate);
        if folded == expected {
            matched = Some(candidate.to_owned());
            break;
        }
        if folded.len() > expected.len() {
            break;
        }
    }
    (matched, end)
}

#[cfg(test)]
#[path = "text_terminals_tests.rs"]
mod tests;
