//! Text literal and NFKC casefold prefix matching, unit expect results, and owned text.
use super::plan_result_projection::project_diagnostic_at;
use super::{
    box_string_from_str, parser_into_ptr, parser_into_ptr_with_plan, primitive_runtime_plan,
    reml_parse_parser_t, reml_string_t, string_from_ptr, unit_value, ParseValue,
};
use crate::parse::combinator::{ParseError, ParseState, Parser, Reply};
use reml_parse_plan::{PlanDiagnostic, PlanNode};
use unicode_normalization::UnicodeNormalization;

/// Creates a parser that consumes the given string.
#[no_mangle]
pub extern "C" fn reml_std_parse_string_v1(
    _text: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let text = string_from_ptr(_text);
    let plan_text = text.clone();
    let return_text = text.clone();
    let parser = Parser::new(move |state| parse_exact_text(state, &text, &return_text));
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::Literal { text: plan_text }),
    )
}

fn runtime_nfkc_casefold(input: &str) -> String {
    let normalized = input.nfkc().collect::<String>();
    let mut folded = String::with_capacity(normalized.len());
    for ch in normalized.chars() {
        match ch {
            'ß' | 'ẞ' => folded.push_str("ss"),
            _ => folded.extend(ch.to_lowercase()),
        }
    }
    folded
}

// Keep the name used by root-level tests and limit it to test builds.
#[cfg(test)]
pub(super) fn casefold_for_tests(input: &str) -> String {
    runtime_nfkc_casefold(input)
}

/// Accepts a prefix that matches under NFKC simple casefold and returns the original input spelling.
#[export_name = "reml_std_parse_string_case_insensitive"]
pub extern "C" fn reml_parse_string_case_insensitive(
    text: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let text = string_from_ptr(text);
    let expected = runtime_nfkc_casefold(&text);
    let plan_text = text.clone();
    let parser =
        Parser::new(move |state| parse_case_insensitive_text(state, FoldedLiteral(&expected)));
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::CaseInsensitiveLiteral { text: plan_text }),
    )
}

fn exact_unit_parser(text: String, expected: String) -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| {
        parse_expected_unit(
            state,
            ExpectedLiteral {
                text: &text,
                expected: &expected,
            },
        )
    });
    parser_into_ptr(parser)
}

#[export_name = "reml_std_parse_expect_keyword"]
pub extern "C" fn reml_parse_expect_keyword(
    text: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let text = string_from_ptr(text);
    exact_unit_parser(text.clone(), format!("keyword `{text}`"))
}

#[export_name = "reml_std_parse_expect_symbol"]
pub extern "C" fn reml_parse_expect_symbol(text: *const reml_string_t) -> *mut reml_parse_parser_t {
    let text = string_from_ptr(text);
    exact_unit_parser(text.clone(), format!("symbol `{text}`"))
}

fn parse_exact_text(state: &mut ParseState, text: &str, return_text: &str) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let remaining = start_input.remaining();
    if remaining.starts_with(text) {
        let rest = start_input.advance(text.len());
        let span = start_input.span_to(&rest);
        state.set_input(rest.clone());
        Reply::Ok {
            value: box_string_from_str(return_text),
            span,
            consumed: !text.is_empty(),
            committed: false,
            rest,
        }
    } else {
        let position = start_input.position();
        let diagnostic = PlanDiagnostic::expected_text(remaining, position.byte, [text.to_owned()]);
        Reply::Err {
            error: project_diagnostic_at(&diagnostic, position),
            consumed: false,
            committed: false,
        }
    }
}

struct FoldedLiteral<'a>(&'a String);
fn parse_case_insensitive_text(
    state: &mut ParseState,
    folded: FoldedLiteral<'_>,
) -> Reply<ParseValue> {
    let expected = folded.0;

    let start = state.input().clone();
    if expected.is_empty() {
        return Reply::Ok {
            value: box_string_from_str(""),
            span: start.span_to(&start),
            consumed: false,
            committed: false,
            rest: start,
        };
    }
    let remaining = start.remaining();
    let matched_end = scan_folded_prefix(remaining, FoldedLiteral(expected));
    let Some(end) = matched_end else {
        return Reply::Err {
            error: ParseError::new("case-insensitive literal mismatch", start.position())
                .with_expected_tokens([expected.clone()]),
            consumed: false,
            committed: false,
        };
    };
    let matched = &remaining[..end];
    let rest = start.advance(end);
    let span = start.span_to(&rest);
    state.set_input(rest.clone());
    Reply::Ok {
        value: box_string_from_str(matched),
        span,
        consumed: end > 0,
        committed: false,
        rest,
    }
}

fn scan_folded_prefix(remaining: &str, folded: FoldedLiteral<'_>) -> Option<usize> {
    let expected = folded.0;
    let mut matched_end = None;
    for (index, ch) in remaining.char_indices() {
        let end = index + ch.len_utf8();
        let folded = runtime_nfkc_casefold(&remaining[..end]);
        if folded == *expected {
            matched_end = Some(end);
            break;
        }
        // NFKC may compose a later combining mark with the preceding scalar
        // (for example `e` + U+0301 -> `é`), so a temporarily non-prefix
        // folded value is not sufficient evidence for early rejection.
        if folded.len() > expected.len() {
            break;
        }
    }

    matched_end
}

struct ExpectedLiteral<'a> {
    text: &'a str,
    expected: &'a String,
}
fn parse_expected_unit(state: &mut ParseState, literal: ExpectedLiteral<'_>) -> Reply<ParseValue> {
    let text = literal.text;
    let expected = literal.expected;

    let start = state.input().clone();
    if !start.remaining().starts_with(text) {
        return Reply::Err {
            error: ParseError::new(format!("expected {expected}"), start.position())
                .with_expected_tokens([expected.clone()]),
            consumed: false,
            committed: false,
        };
    }
    let rest = start.advance(text.len());
    let span = start.span_to(&rest);
    state.set_input(rest.clone());
    Reply::Ok {
        value: unit_value(),
        span,
        consumed: !text.is_empty(),
        committed: false,
        rest,
    }
}

#[cfg(test)]
#[path = "text_literals_tests.rs"]
mod tests;
