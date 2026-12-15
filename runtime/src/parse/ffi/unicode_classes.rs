//! Closed Unicode name classification, canonical range checks, and unknown-name diagnostics.
use super::{
    parser_into_ptr_with_plan, primitive_runtime_plan, reml_box_char, reml_parse_parser_t,
    reml_string_t, string_from_ptr, ParseValue,
};
use crate::parse::combinator::{Input, ParseError, ParseState, Parser, Reply};
use reml_parse_plan::lexer::ScalarRange;
use reml_parse_plan::{DiagnosticCause, DiagnosticSeverity, PlanDiagnostic, PlanNode};
use std::{borrow::Cow, collections::BTreeMap};

/// Normalizes a Unicode name for comparison.
fn normalize_unicode_name(name: &str) -> String {
    name.chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .flat_map(|ch| ch.to_lowercase())
        .collect()
}

#[derive(Clone, Copy)]
/// Unicode General Category to match.
enum UnicodeCategoryKind {
    /// Uppercase letter category.
    UppercaseLetter,
    /// Lowercase letter category.
    LowercaseLetter,
    /// Decimal digit category.
    DecimalNumber,
}

impl UnicodeCategoryKind {
    /// Converts a display name to a category.
    fn from_name(name: &str) -> Option<Self> {
        match normalize_unicode_name(name).as_str() {
            "lu" | "upper" | "uppercaseletter" => Some(Self::UppercaseLetter),
            "ll" | "lower" | "lowercaseletter" => Some(Self::LowercaseLetter),
            "nd" | "decimalnumber" => Some(Self::DecimalNumber),
            _ => None,
        }
    }

    /// Returns the canonical property and value for the shared plan.
    fn plan_class(self) -> (&'static str, &'static str) {
        match self {
            UnicodeCategoryKind::UppercaseLetter => ("general_category", "Lu"),
            UnicodeCategoryKind::LowercaseLetter => ("general_category", "Ll"),
            UnicodeCategoryKind::DecimalNumber => ("general_category", "Nd"),
        }
    }
}

#[derive(Clone, Copy)]
/// Unicode Script to match.
enum UnicodeScriptKind {
    /// Han.
    Han,
    /// Hiragana.
    Hiragana,
    /// Katakana.
    Katakana,
    /// Latin.
    Latin,
    /// Arabic.
    Arabic,
}

impl UnicodeScriptKind {
    /// Converts a display name to a script.
    fn from_name(name: &str) -> Option<Self> {
        match normalize_unicode_name(name).as_str() {
            "han" => Some(Self::Han),
            "hiragana" => Some(Self::Hiragana),
            "katakana" => Some(Self::Katakana),
            "latin" => Some(Self::Latin),
            "arabic" => Some(Self::Arabic),
            _ => None,
        }
    }

    /// Returns the canonical property and value for the shared plan.
    fn plan_class(self) -> (&'static str, &'static str) {
        match self {
            UnicodeScriptKind::Han => ("script", "Han"),
            UnicodeScriptKind::Hiragana => ("script", "Hiragana"),
            UnicodeScriptKind::Katakana => ("script", "Katakana"),
            UnicodeScriptKind::Latin => ("script", "Latin"),
            UnicodeScriptKind::Arabic => ("script", "Arabic"),
        }
    }
}

#[derive(Clone, Copy)]
/// Unicode property to match.
enum UnicodePropertyKind {
    /// Whitespace property.
    WhiteSpace,
}

impl UnicodePropertyKind {
    /// Converts a display name to a property.
    fn from_name(name: &str) -> Option<Self> {
        match normalize_unicode_name(name).as_str() {
            "whitespace" | "space" => Some(Self::WhiteSpace),
            _ => None,
        }
    }

    /// Returns the canonical property and value for the shared plan.
    fn plan_class(self) -> (&'static str, &'static str) {
        match self {
            UnicodePropertyKind::WhiteSpace => ("binary", "White_Space"),
        }
    }
}

/// Builds a Unicode predicate parser.
fn build_unicode_predicate_parser(
    kind: &'static str,
    name: String,
    property: &'static str,
    value: &'static str,
) -> *mut reml_parse_parser_t {
    let ranges = reml_parse_plan::lexer_engine::canonical_unicode_ranges(property, value)
        .expect("known Unicode class must compile");
    let predicate_ranges = ranges.clone();
    let missing_message = format!("{kind}: 入力がありません");
    let mismatch_message = format!("{kind}: 条件に一致しません ({name})");
    let parser = Parser::new(move |state| {
        parse_unicode_class(
            state,
            UnicodePredicate {
                missing_message: &missing_message,
                ranges: &predicate_ranges,
                mismatch_message: &mismatch_message,
            },
        )
    });
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::UnicodeClass {
            property: property.into(),
            value: value.into(),
            ranges,
        }),
    )
}

/// Builds a failing parser for an unknown Unicode name.
fn build_unknown_unicode_parser(kind: &'static str, name: String) -> *mut reml_parse_parser_t {
    let message = format!("{kind}: 未知の名前: {name}");
    let plan_message = message.clone();
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        Reply::Err {
            error: ParseError::new(message.clone(), start_input.position()),
            consumed: false,
            committed: false,
        }
    });
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(unknown_unicode_fail_node(kind, name, plan_message)),
    )
}

/// Consumes one character matching the named Unicode General Category.
///
/// # Notes
///
/// - Returns a failing parser if `_name` is unknown.
#[no_mangle]
pub extern "C" fn reml_std_parse_unicode_category_v1(
    _name: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let name = string_from_ptr(_name);
    match UnicodeCategoryKind::from_name(&name) {
        Some(kind) => {
            let (property, value) = kind.plan_class();
            build_unicode_predicate_parser("unicode_category", name, property, value)
        }
        None => build_unknown_unicode_parser("unicode_category", name),
    }
}

/// Consumes one character matching the named Unicode Script.
///
/// # Notes
///
/// - Returns a failing parser if `_name` is unknown.
#[no_mangle]
pub extern "C" fn reml_std_parse_unicode_script_v1(
    _name: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let name = string_from_ptr(_name);
    match UnicodeScriptKind::from_name(&name) {
        Some(kind) => {
            let (property, value) = kind.plan_class();
            build_unicode_predicate_parser("unicode_script", name, property, value)
        }
        None => build_unknown_unicode_parser("unicode_script", name),
    }
}

/// Consumes one character matching the named Unicode property.
///
/// # Notes
///
/// - Returns a failing parser if `_name` is unknown.
#[no_mangle]
pub extern "C" fn reml_std_parse_unicode_property_v1(
    _name: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let name = string_from_ptr(_name);
    match UnicodePropertyKind::from_name(&name) {
        Some(kind) => {
            let (property, value) = kind.plan_class();
            build_unicode_predicate_parser("unicode_property", name, property, value)
        }
        None => build_unknown_unicode_parser("unicode_property", name),
    }
}

// The closure owns all three original captures and only borrows them when called.
struct UnicodePredicate<'a> {
    missing_message: &'a String,
    ranges: &'a [ScalarRange],
    mismatch_message: &'a String,
}
fn parse_unicode_class(
    state: &mut ParseState,
    predicate: UnicodePredicate<'_>,
) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let mut chars = start_input.remaining().char_indices();
    let Some((_, ch)) = chars.next() else {
        return Reply::Err {
            error: ParseError::new(predicate.missing_message.clone(), start_input.position()),
            consumed: false,
            committed: false,
        };
    };
    let matched = scalar_matches_ranges(predicate.ranges, ch);
    if matched {
        finish_unicode_character(state, &start_input, ch)
    } else {
        Reply::Err {
            error: ParseError::new(predicate.mismatch_message.clone(), start_input.position()),
            consumed: false,
            committed: false,
        }
    }
}

fn scalar_matches_ranges(ranges: &[ScalarRange], ch: char) -> bool {
    let scalar = ch as u32;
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

fn finish_unicode_character(
    state: &mut ParseState,
    start_input: &Input,
    ch: char,
) -> Reply<ParseValue> {
    let rest = start_input.advance(ch.len_utf8());
    let span = start_input.span_to(&rest);
    state.set_input(rest.clone());
    Reply::Ok {
        value: ParseValue(unsafe { reml_box_char(ch as u32) }),
        span,
        consumed: true,
        committed: false,
        rest,
    }
}

fn unknown_unicode_fail_node(kind: &'static str, name: String, plan_message: String) -> PlanNode {
    PlanNode::Fail {
        diagnostic: Box::new(PlanDiagnostic {
            code: Cow::Owned(format!("parse.{kind}.unknown_name")),
            message: Some(plan_message),
            severity: DiagnosticSeverity::Error,
            cause: DiagnosticCause::Lexical,
            unexpected: Some(name),
            expected: Default::default(),
            context: Default::default(),
            secondary_spans: Vec::new(),
            primary_span: None,
            action: None,
            stage: Some("parser".into()),
            notes: Vec::new(),
            extensions: BTreeMap::new(),
            fix: None,
        }),
    }
}

#[cfg(test)]
#[path = "unicode_classes_tests.rs"]
mod tests;
