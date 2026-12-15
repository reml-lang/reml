//! Read-only checks for text boundaries, whitespace, and fixed-length slices. Scanners borrow input and relevant settings only.

use crate::execution_input::position_value;
use crate::{
    CallbackHost, Evaluator, ExecutionInput, PlanValue, Reply, TextBoundary, WhitespaceClass,
};
use std::borrow::Cow;
use std::collections::BTreeMap;

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_eof(&self, start: usize) -> Reply {
        if start == self.end_cursor() {
            Reply::success(PlanValue::Unit, start, start)
        } else {
            Reply::failure(self.diagnostic("eof", start), start, start)
        }
    }

    pub(super) fn eval_text_boundary(&self, kind: TextBoundary, start: usize) -> Reply {
        let ExecutionInput::Text(input) = &self.input else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        let matches = match kind {
            TextBoundary::BeginningOfLine => self.input.position(start).column == 1,
            TextBoundary::EndOfLine => {
                start == input.len()
                    || input[start..].starts_with('\n')
                    || input[start..].starts_with('\r')
            }
        };
        if matches {
            Reply::success(PlanValue::Unit, start, start)
        } else {
            let expected = match kind {
                TextBoundary::BeginningOfLine => "beginning of line",
                TextBoundary::EndOfLine => "end of line",
            };
            Reply::failure(
                self.diagnostic(Cow::Borrowed(expected), start),
                start,
                start,
            )
        }
    }

    pub(super) fn eval_line_ending(&self, start: usize) -> Reply {
        let ExecutionInput::Text(input) = &self.input else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        let length = if input[start..].starts_with("\r\n") {
            2
        } else if input[start..].starts_with('\n') {
            1
        } else {
            0
        };
        if length == 0 {
            Reply::failure(self.diagnostic("line ending", start), start, start)
        } else {
            Reply::success(PlanValue::Unit, start, start + length)
        }
    }

    pub(super) fn eval_position(&self, start: usize) -> Reply {
        let current = self.input.position(start);
        let position = position_value(current);
        Reply::success(
            PlanValue::Record(BTreeMap::from([
                ("end".into(), position.clone()),
                ("start".into(), position),
            ])),
            start,
            start,
        )
    }

    pub(super) fn eval_column(&self, start: usize) -> Reply {
        Reply::success(
            PlanValue::Int(self.input.position(start).column as i64),
            start,
            start,
        )
    }

    pub(super) fn eval_peek(&self, start: usize) -> Reply {
        let ExecutionInput::Text(input) = &self.input else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        let value = input[start..].chars().next().map_or(
            PlanValue::Variant {
                tag: "None".into(),
                values: Vec::new(),
            },
            |value| PlanValue::Variant {
                tag: "Some".into(),
                values: vec![PlanValue::Char(value)],
            },
        );
        Reply::success(value, start, start)
    }

    pub(super) fn eval_whitespace(&self, class: WhitespaceClass, min: u32, start: usize) -> Reply {
        let ExecutionInput::Text(input) = &self.input else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        let (end, count) = scan_whitespace(input, start, class, self.limits.ascii_whitespace_only);
        if count < min {
            Reply::failure(self.diagnostic("whitespace", start), start, start)
        } else {
            Reply::success(PlanValue::Unit, start, end)
        }
    }

    pub(super) fn eval_take_text(&self, bytes: u32, start: usize) -> Reply {
        let ExecutionInput::Text(input) = &self.input else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        let Some(end) = start.checked_add(bytes as usize) else {
            return self.resource("parse.text.offset_overflow", start);
        };
        if end > input.len() {
            Reply::failure(self.diagnostic("text bytes", start), start, start)
        } else if !input.is_char_boundary(end) {
            let mut diagnostic = self.diagnostic("UTF-8 boundary", start);
            diagnostic.code = "parse.text.invalid_boundary".into();
            Reply::failure(diagnostic, start, start)
        } else {
            Reply::success(
                PlanValue::Bytes(input.as_bytes()[start..end].to_vec()),
                start,
                end,
            )
        }
    }

    pub(super) fn eval_take_codepoints(&self, count: u32, start: usize) -> Reply {
        let ExecutionInput::Text(input) = &self.input else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        let (end, seen) = scan_codepoints(input, start, count);
        if count != 0 && seen < count {
            return Reply::failure(self.diagnostic("codepoints", start), start, start);
        }
        Reply::success(PlanValue::Text(input[start..end].into()), start, end)
    }
}

fn scan_whitespace(
    input: &str,
    start: usize,
    class: WhitespaceClass,
    ascii_only: bool,
) -> (usize, u32) {
    let mut end = start;
    let mut count = 0_u32;
    for (offset, value) in input[start..].char_indices() {
        if !class.matches(value, ascii_only) {
            break;
        }
        end = start + offset + value.len_utf8();
        count = count.saturating_add(1);
    }
    (end, count)
}

fn scan_codepoints(input: &str, start: usize, count: u32) -> (usize, u32) {
    let mut end = start;
    let mut seen = 0_u32;
    for (offset, value) in input[start..].char_indices() {
        end = start + offset + value.len_utf8();
        seen = seen.saturating_add(1);
        if seen == count {
            break;
        }
    }
    if count == 0 {
        end = start;
    }
    (end, seen)
}

#[cfg(test)]
#[path = "text_cursor_tests.rs"]
mod tests;
