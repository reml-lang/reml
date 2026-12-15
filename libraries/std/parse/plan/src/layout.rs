//! Owns layout state, produces pending tokens, and tracks indentation. The evaluation entry point restores state on failure.

use crate::lexer::SourcePosition;
use crate::{
    CallbackHost, Evaluator, ExecutionInput, IndentRelation, LayoutProfile, PlanValue, Reply,
};
use std::borrow::Cow;
use std::collections::VecDeque;

#[derive(Clone, Debug)]
pub(super) struct LayoutRuntimeState {
    pub(super) profile: Option<LayoutProfile>,
    pub(super) stack: Vec<usize>,
    pub(super) pending: VecDeque<String>,
    pub(super) cursor: usize,
}

impl Default for LayoutRuntimeState {
    fn default() -> Self {
        Self {
            profile: None,
            stack: vec![0],
            pending: VecDeque::new(),
            cursor: 0,
        }
    }
}

#[derive(Clone, Copy)]
struct LayoutFailure {
    expected: &'static str,
    code: &'static str,
    cursor: usize,
}

impl LayoutRuntimeState {
    fn prepare_pending(
        &mut self,
        input: &str,
        profile: &LayoutProfile,
        start: usize,
        end: usize,
    ) -> Result<(), LayoutFailure> {
        self.cursor = start;
        if start == end {
            while self.stack.len() > 1 {
                self.stack.pop();
                self.pending.push_back(profile.dedent_token.clone());
            }
        } else {
            let mut cursor = self.queue_newline(input, profile, start);
            if SourcePosition::at(input, cursor).column == 1 {
                let (spaces, tabs, bytes) = scan_indentation(input, cursor);
                if spaces > 0 && tabs > 0 && !profile.allow_mixed_tabs {
                    return Err(LayoutFailure {
                        expected: "consistent indentation",
                        code: "parse.layout.mixed_indentation",
                        cursor,
                    });
                }
                cursor += bytes;
                let width = spaces.saturating_add(tabs);
                self.apply_indentation(width, profile, cursor)?;
            }
            self.cursor = cursor;
        }
        Ok(())
    }

    fn queue_newline(&mut self, input: &str, profile: &LayoutProfile, start: usize) -> usize {
        let mut cursor = start;
        if input[cursor..].starts_with("\r\n") {
            cursor += 2;
            self.pending.push_back(profile.newline_token.clone());
        } else if input[cursor..].starts_with('\n') {
            cursor += 1;
            self.pending.push_back(profile.newline_token.clone());
        }
        cursor
    }

    fn apply_indentation(
        &mut self,
        width: usize,
        profile: &LayoutProfile,
        cursor: usize,
    ) -> Result<(), LayoutFailure> {
        let current = *self.stack.last().unwrap_or(&0);
        if width > current {
            self.stack.push(width);
            self.pending.push_back(profile.indent_token.clone());
        } else if width < current {
            while self.stack.last().is_some_and(|top| *top > width) {
                self.stack.pop();
                self.pending.push_back(profile.dedent_token.clone());
            }
            if self.stack.last().copied() != Some(width) {
                return Err(LayoutFailure {
                    expected: "existing indentation level",
                    code: "parse.layout.inconsistent_dedent",
                    cursor,
                });
            }
        }
        Ok(())
    }
}

fn scan_indentation(input: &str, cursor: usize) -> (usize, usize, usize) {
    let mut spaces = 0usize;
    let mut tabs = 0usize;
    let mut bytes = 0usize;
    for ch in input[cursor..].chars() {
        match ch {
            ' ' => spaces += 1,
            '\t' => tabs += 1,
            _ => break,
        }
        bytes += ch.len_utf8();
    }
    (spaces, tabs, bytes)
}

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_indent(&self, column: u32, relation: IndentRelation, start: usize) -> Reply {
        let actual = self.input.position(start).column;
        let target = column as usize;
        let matches = match relation {
            IndentRelation::Equal => actual == target,
            IndentRelation::Greater => actual > target,
        };
        if matches {
            Reply::success(PlanValue::Unit, start, start)
        } else {
            let expected = match relation {
                IndentRelation::Equal => format!("column == {target}"),
                IndentRelation::Greater => format!("column > {target}"),
            };
            let mut diagnostic = self.diagnostic(Cow::Owned(expected.to_owned()), start);
            diagnostic.code = "parse.layout.indentation_mismatch".into();
            Reply::failure(diagnostic, start, start)
        }
    }

    pub(super) fn configure_layout(&mut self, profile: &LayoutProfile, start: usize) -> Reply {
        self.layout = LayoutRuntimeState {
            profile: Some(profile.clone()),
            stack: vec![0],
            pending: VecDeque::new(),
            cursor: start,
        };
        Reply::success(PlanValue::Unit, start, start)
    }

    pub(super) fn eval_layout_token(
        &mut self,
        supplied_profile: &LayoutProfile,
        expected: &str,
        start: usize,
    ) -> Reply {
        let Some(input) = (match &self.input {
            ExecutionInput::Text(input) => Some(*input),
            ExecutionInput::Bytes(_) | ExecutionInput::Tokens { .. } => None,
        }) else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        let profile = self
            .layout
            .profile
            .clone()
            .unwrap_or_else(|| supplied_profile.clone());
        if !profile.offside {
            let mut diagnostic = self.diagnostic(Cow::Owned(expected.to_owned()), start);
            diagnostic.code = "parse.layout.disabled".into();
            return Reply::failure(diagnostic, start, start);
        }
        if self
            .layout
            .profile
            .as_ref()
            .is_some_and(|active| active != supplied_profile)
        {
            let mut diagnostic = self.diagnostic(Cow::Owned(expected.to_owned()), start);
            diagnostic.code = "parse.layout.profile_mismatch".into();
            return Reply::failure(diagnostic, start, start);
        }
        self.layout.profile = Some(profile.clone());
        if self.layout.pending.is_empty() {
            let end = self.end_cursor();
            if let Err(failure) = self.layout.prepare_pending(input, &profile, start, end) {
                return self.layout_failure(failure, start);
            }
        }
        let actual = self.layout.pending.pop_front();
        self.finish_layout_token(actual, expected, start)
    }

    fn layout_failure(&self, failure: LayoutFailure, start: usize) -> Reply {
        let mut diagnostic = self.diagnostic(failure.expected, failure.cursor);
        diagnostic.code = failure.code.into();
        Reply::failure(diagnostic, start, failure.cursor)
    }

    fn finish_layout_token(&self, actual: Option<String>, expected: &str, start: usize) -> Reply {
        match actual {
            Some(actual) if actual == expected => {
                Reply::success(PlanValue::Unit, start, self.layout.cursor)
            }
            Some(actual) => {
                let mut diagnostic = self.diagnostic(Cow::Owned(expected.to_owned()), start);
                diagnostic.code = "parse.layout.unexpected_token".into();
                diagnostic.unexpected = Some(actual);
                Reply::failure(diagnostic, start, start)
            }
            None => {
                let mut diagnostic = self.diagnostic(Cow::Owned(expected.to_owned()), start);
                diagnostic.code = "parse.layout.token_unavailable".into();
                Reply::failure(diagnostic, start, start)
            }
        }
    }
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;
