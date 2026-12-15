//! Non-consuming Unicode identifier checks, NFC results, and mixed-script diagnostics.
use super::native_strings::{box_string_from_str, string_from_ptr};
use super::parser_handles::parser_into_ptr;
use super::{
    reml_parse_parser_t, reml_result_err_payload, reml_result_ok_payload, reml_string_t,
    unit_value, ParseValue,
};
use crate::parse::combinator::{self, Input, ParseError, Parser, Reply};
use serde_json::{Map, Value};
use std::{collections::BTreeSet, ffi::c_void};
use unicode_normalization::is_nfc;

/// Creates a parser for identifiers.
#[no_mangle]
pub extern "C" fn reml_std_parse_identifier_v1() -> *mut reml_parse_parser_t {
    parser_into_ptr(combinator::identifier_value().map(|value| box_string_from_str(&value)))
}

/// Checks whether a character is a bidirectional control.
fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch as u32,
        0x200E | 0x200F | 0x202A..=0x202E | 0x2066..=0x2069
    )
}

fn bidi_control_error(start_input: &Input) -> Option<ParseError> {
    for ch in start_input.remaining().chars() {
        if is_bidi_control(ch) {
            return Some(ParseError::new(
                "bidi control is forbidden",
                start_input.position(),
            ));
        }
    }
    None
}
fn forbid_bidi_reply(start_input: Input) -> Reply<ParseValue> {
    if let Some(error) = bidi_control_error(&start_input) {
        return Reply::Err {
            error,
            consumed: false,
            committed: false,
        };
    }
    let rest = start_input.clone();
    let span = start_input.span_to(&rest);
    Reply::Ok {
        value: unit_value(),
        span,
        consumed: false,
        committed: false,
        rest,
    }
}
/// Fails if the input contains bidirectional controls.
#[no_mangle]
pub extern "C" fn reml_std_parse_forbid_bidi_controls_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| forbid_bidi_reply(state.input().clone()));
    parser_into_ptr(parser)
}

/// Returns Ok only for NFC input.
#[export_name = "reml_std_parse_require_nfc"]
pub extern "C" fn reml_parse_require_nfc(value: *const reml_string_t) -> *mut c_void {
    let value = string_from_ptr(value);
    unsafe {
        if is_nfc(&value) {
            reml_result_ok_payload(box_string_from_str(&value).ptr())
        } else {
            reml_result_err_payload(box_string_from_str("input is not NFC-normalized").ptr())
        }
    }
}

pub(super) fn confusable_script(ch: char) -> Option<&'static str> {
    let code = ch as u32;
    if matches!(code, 0x0041..=0x005A | 0x0061..=0x007A | 0x00C0..=0x024F | 0x1E00..=0x1EFF) {
        Some("Latin")
    } else if matches!(code, 0x0370..=0x03FF | 0x1F00..=0x1FFF) {
        Some("Greek")
    } else if matches!(code, 0x0400..=0x052F | 0x2DE0..=0x2DFF | 0xA640..=0xA69F) {
        Some("Cyrillic")
    } else if matches!(code, 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF) {
        Some("Han")
    } else if (0x3040..=0x309F).contains(&code) {
        Some("Hiragana")
    } else if matches!(code, 0x30A0..=0x30FF | 0x31F0..=0x31FF) {
        Some("Katakana")
    } else {
        None
    }
}

fn confusable_scripts(value: &str) -> BTreeSet<&'static str> {
    value
        .chars()
        .filter_map(confusable_script)
        .collect::<BTreeSet<_>>()
}
fn should_warn(scripts: &BTreeSet<&'static str>) -> bool {
    let japanese_only = scripts
        .iter()
        .all(|script| matches!(*script, "Han" | "Hiragana" | "Katakana"));
    let security_sensitive = scripts
        .iter()
        .any(|script| matches!(*script, "Latin" | "Greek" | "Cyrillic"));
    scripts.len() > 1 && (security_sensitive || !japanese_only)
}
fn warning_extensions(value: String, scripts: BTreeSet<&'static str>) -> Map<String, Value> {
    let mut extensions = Map::new();
    extensions.insert("identifier".into(), Value::String(value));
    extensions.insert(
        "scripts".into(),
        Value::Array(
            scripts
                .into_iter()
                .map(|script| Value::String(script.to_owned()))
                .collect(),
        ),
    );
    extensions
}
/// Emits a structured warning for mixed scripts involving Latin, Greek, or Cyrillic.
#[export_name = "reml_std_parse_warn_confusable"]
pub extern "C" fn reml_parse_warn_confusable(value: *const reml_string_t) -> *mut c_void {
    let value = string_from_ptr(value);
    let scripts = confusable_scripts(&value);
    if should_warn(&scripts) {
        let extensions = warning_extensions(value, scripts);
        crate::emit_runtime_warning(
            "unicode.confusable",
            "identifier mixes visually confusable Unicode scripts",
            extensions,
        );
    }
    std::ptr::null_mut()
}

#[cfg(test)]
#[path = "unicode_security_tests.rs"]
mod tests;
