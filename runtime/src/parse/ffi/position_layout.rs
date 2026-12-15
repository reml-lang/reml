//! Projects typed LayoutProfile records, sets layout state, and implements non-consuming token and position checks.
use super::{
    bool_from_value, field_ptr, parser_into_ptr, record_field_count, reml_box_i64,
    reml_get_type_tag, reml_parse_parser_t, reml_string_t, string_from_ptr, string_from_value,
    unit_value, ParseValue, REML_TAG_RECORD,
};
use crate::parse::combinator::{self, ParseError, ParseState, Parser, Reply};
use std::ffi::c_void;

/// Converts a layout configuration record to a `LayoutProfile`.
fn layout_profile_from_record(record: *mut c_void) -> Option<combinator::LayoutProfile> {
    if record.is_null()
        || unsafe { reml_get_type_tag(record) } != REML_TAG_RECORD
        || record_field_count(record) != 5
    {
        return None;
    }
    let allow_mixed_tabs = bool_from_value(field_ptr(record, 0))?;
    let dedent_token = string_from_value(field_ptr(record, 1))?;
    let indent_token = string_from_value(field_ptr(record, 2))?;
    let newline_token = string_from_value(field_ptr(record, 3))?;
    let offside = bool_from_value(field_ptr(record, 4))?;
    if indent_token.is_empty()
        || dedent_token.is_empty()
        || newline_token.is_empty()
        || indent_token == dedent_token
        || indent_token == newline_token
        || dedent_token == newline_token
    {
        return None;
    }
    Some(combinator::LayoutProfile {
        indent_token,
        dedent_token,
        newline_token,
        offside,
        allow_mixed_tabs,
    })
}

/// Checks that the column equals the requested value.
#[no_mangle]
pub extern "C" fn reml_std_parse_indent_eq_v1(_column: i64) -> *mut reml_parse_parser_t {
    if _column <= 0 {
        return parser_into_ptr(combinator::fail(format!(
            "indentEq: columnは1以上である必要があります (actual={_column})"
        )));
    }
    let target = _column as usize;
    let parser = Parser::new(move |state| check_indent_column(state, target, IndentCheck::Equal));
    parser_into_ptr(parser)
}

/// Checks that the column exceeds the requested value.
#[no_mangle]
pub extern "C" fn reml_std_parse_indent_gt_v1(_column: i64) -> *mut reml_parse_parser_t {
    if _column <= 0 {
        return parser_into_ptr(combinator::fail(format!(
            "indentGt: columnは1以上である必要があります (actual={_column})"
        )));
    }
    let target = _column as usize;
    let parser = Parser::new(move |state| check_indent_column(state, target, IndentCheck::Greater));
    parser_into_ptr(parser)
}

/// Creates a parser that returns the current column.
#[no_mangle]
pub extern "C" fn reml_std_parse_column_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(read_column);
    parser_into_ptr(parser)
}

/// Sets the layout profile in the parse state.
#[no_mangle]
pub extern "C" fn reml_std_parse_layout_v1(_profile: *mut c_void) -> *mut reml_parse_parser_t {
    let Some(profile) = layout_profile_from_record(_profile) else {
        return std::ptr::null_mut();
    };
    let parser = Parser::new(move |state| apply_layout_profile(state, &profile));
    parser_into_ptr(parser)
}

/// Parses a layout token.
#[export_name = "reml_std_parse_layout_token"]
pub extern "C" fn reml_parse_layout_token(
    _profile: *mut c_void,
    _text: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let text = string_from_ptr(_text);
    let Some(profile) = layout_profile_from_record(_profile) else {
        return std::ptr::null_mut();
    };
    if !profile_has_token(&profile, &text) {
        return parser_into_ptr(combinator::fail(format!(
            "layoutToken: profileに未登録のtokenです (actual={text:?})"
        )));
    }
    parser_into_ptr(combinator::layout_token(text).map(|_| unit_value()))
}

#[derive(Clone, Copy)]
enum IndentCheck {
    Equal,
    Greater,
}
fn check_indent_column(
    state: &mut ParseState,
    target: usize,
    check: IndentCheck,
) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let matches = match check {
        IndentCheck::Equal => start_input.column() == target,
        IndentCheck::Greater => start_input.column() > target,
    };
    if matches {
        let span = start_input.span_to(&start_input);
        Reply::Ok {
            value: unit_value(),
            span,
            consumed: false,
            committed: false,
            rest: start_input,
        }
    } else {
        let message = match check {
            IndentCheck::Equal => "indentEq: 列が一致しません",
            IndentCheck::Greater => "indentGt: 列が不足しています",
        };
        Reply::Err {
            error: ParseError::new(message, start_input.position()),
            consumed: false,
            committed: false,
        }
    }
}

fn read_column(state: &mut ParseState) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let span = start_input.span_to(&start_input);
    Reply::Ok {
        value: ParseValue(unsafe { reml_box_i64(start_input.column() as i64) }),
        span,
        consumed: false,
        committed: false,
        rest: start_input,
    }
}

fn apply_layout_profile(
    state: &mut ParseState,
    profile: &combinator::LayoutProfile,
) -> Reply<ParseValue> {
    state.set_layout_profile(Some(profile.clone()));
    let input = state.input().clone();
    let span = input.span_to(&input);
    Reply::Ok {
        value: unit_value(),
        span,
        consumed: false,
        committed: false,
        rest: input,
    }
}

fn profile_has_token(profile: &combinator::LayoutProfile, text: &str) -> bool {
    !text.is_empty()
        && [
            profile.indent_token.as_str(),
            profile.dedent_token.as_str(),
            profile.newline_token.as_str(),
        ]
        .contains(&text)
}
#[cfg(test)]
#[path = "position_layout_tests.rs"]
mod tests;
