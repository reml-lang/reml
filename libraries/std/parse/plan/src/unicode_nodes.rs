//! Read-only grapheme, Unicode class, and bidi rejection checks. Preserves the existing Unicode tables and scan order.

use crate::{lexer, CallbackHost, Evaluator, ExecutionInput, PlanValue, Reply};
use unicode_segmentation::UnicodeSegmentation;

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_grapheme(&self, start: usize) -> Reply {
        let ExecutionInput::Text(input) = &self.input else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        match input[start..].graphemes(true).next() {
            Some(value) => {
                Reply::success(PlanValue::Text(value.into()), start, start + value.len())
            }
            None => Reply::failure(self.diagnostic("grapheme", start), start, start),
        }
    }

    pub(super) fn eval_unicode_class(
        &self,
        value: &str,
        ranges: &[lexer::ScalarRange],
        start: usize,
    ) -> Reply {
        let ExecutionInput::Text(input) = &self.input else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        let Some(character) = input[start..].chars().next() else {
            return Reply::failure(
                self.diagnostic(format!("Unicode class {value}"), start),
                start,
                start,
            );
        };
        let scalar = character as u32;
        let matches = unicode_range_matches(ranges, scalar);
        if matches {
            Reply::success(
                PlanValue::Char(character),
                start,
                start + character.len_utf8(),
            )
        } else {
            Reply::failure(
                self.diagnostic(format!("Unicode class {value}"), start),
                start,
                start,
            )
        }
    }

    pub(super) fn eval_forbid_bidi_controls(&self, start: usize) -> Reply {
        let ExecutionInput::Text(input) = &self.input else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        let forbidden = input[start..].char_indices().find(|(_, character)| {
            matches!(
                *character as u32,
                0x200E | 0x200F | 0x202A..=0x202E | 0x2066..=0x2069
            )
        });
        if let Some((offset, _)) = forbidden {
            let cursor = start + offset;
            let mut diagnostic = self.diagnostic("text without bidi controls", cursor);
            diagnostic.code = "parse.unicode.bidi_control_forbidden".into();
            diagnostic.message = Some("bidi control is forbidden".into());
            Reply::failure(diagnostic, start, start)
        } else {
            Reply::success(PlanValue::Unit, start, start)
        }
    }
}

fn unicode_range_matches(ranges: &[lexer::ScalarRange], scalar: u32) -> bool {
    ranges
        .binary_search_by(|range| {
            if range.end < scalar {
                std::cmp::Ordering::Less
            } else if range.start > scalar {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

#[cfg(test)]
#[path = "unicode_nodes_tests.rs"]
mod tests;
