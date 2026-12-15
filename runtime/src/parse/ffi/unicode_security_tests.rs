//! Compares boundaries, Reply values, and warning transport with the original Unicode checks.
use super::*;
pub extern "C" fn before_reml_std_parse_identifier_v1() -> *mut reml_parse_parser_t {
    parser_into_ptr(combinator::identifier_value().map(|value| box_string_from_str(&value)))
}

fn before_is_bidi_control(ch: char) -> bool {
    matches!(
        ch as u32,
        0x200E | 0x200F | 0x202A..=0x202E | 0x2066..=0x2069
    )
}

pub extern "C" fn before_reml_std_parse_forbid_bidi_controls_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        for ch in start_input.remaining().chars() {
            if before_is_bidi_control(ch) {
                return Reply::Err {
                    error: ParseError::new("bidi control is forbidden", start_input.position()),
                    consumed: false,
                    committed: false,
                };
            }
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
    });
    parser_into_ptr(parser)
}

pub extern "C" fn before_reml_parse_require_nfc(value: *const reml_string_t) -> *mut c_void {
    let value = string_from_ptr(value);
    unsafe {
        if is_nfc(&value) {
            reml_result_ok_payload(box_string_from_str(&value).ptr())
        } else {
            reml_result_err_payload(box_string_from_str("input is not NFC-normalized").ptr())
        }
    }
}

fn before_confusable_script(ch: char) -> Option<&'static str> {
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

pub extern "C" fn before_reml_parse_warn_confusable(value: *const reml_string_t) -> *mut c_void {
    let value = string_from_ptr(value);
    let scripts = value
        .chars()
        .filter_map(before_confusable_script)
        .collect::<BTreeSet<_>>();
    let japanese_only = scripts
        .iter()
        .all(|script| matches!(*script, "Han" | "Hiragana" | "Katakana"));
    let security_sensitive = scripts
        .iter()
        .any(|script| matches!(*script, "Latin" | "Greek" | "Cyrillic"));
    if scripts.len() > 1 && (security_sensitive || !japanese_only) {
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
        crate::emit_runtime_warning(
            "unicode.confusable",
            "identifier mixes visually confusable Unicode scripts",
            extensions,
        );
    }
    std::ptr::null_mut()
}

use super::super::{dec_ref, parser_from_ptr, reml_parse_parser_release};
use crate::parse::combinator::ParseState;
use crate::run_config::RunConfig;
fn arg(value: &str) -> reml_string_t {
    reml_string_t {
        data: value.as_ptr(),
        length: value.len() as i64,
    }
}
#[test]
fn unicode_classification_matches_original_ranges_for_every_scalar() {
    for code in 0..=0x10ffff {
        if let Some(ch) = char::from_u32(code) {
            assert_eq!(is_bidi_control(ch), before_is_bidi_control(ch));
            assert_eq!(confusable_script(ch), before_confusable_script(ch));
        }
    }
}
#[test]
fn bidi_nonconsuming_reply_and_identifier_preserve_utf8_position_and_state() {
    for (old, current, owned) in [
        (
            before_reml_std_parse_identifier_v1(),
            reml_std_parse_identifier_v1(),
            true,
        ),
        (
            before_reml_std_parse_forbid_bidi_controls_v1(),
            reml_std_parse_forbid_bidi_controls_v1(),
            false,
        ),
    ] {
        let parsers = [
            parser_from_ptr(old).unwrap(),
            parser_from_ptr(current).unwrap(),
        ];
        for source in [
            "",
            "hello_1!",
            "日本語αа",
            "1x",
            "e\u{301}",
            "é",
            "\r\nあ\u{200e}x",
            "あ\u{200f}",
            "x\u{202a}x\u{202e}",
            "\u{2066}x\u{2069}",
            "\u{2029}",
        ] {
            for offset in source
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(source.len()))
            {
                let mut snapshots = Vec::new();
                for parser in &parsers {
                    let mut state = ParseState::new(source, RunConfig::default());
                    state.set_input(state.input().advance(offset));
                    let reply = parser.parse(&mut state);
                    snapshots.push((
                        format!("{reply:?}"),
                        state.input().position(),
                        state.recovered,
                        state.memo.len(),
                        format!("{:?}", state.take_diagnostics()),
                    ));
                    if owned {
                        if let Reply::Ok { value, .. } = reply {
                            unsafe {
                                dec_ref(value.ptr());
                            }
                        }
                    }
                }
                assert_eq!(snapshots[0], snapshots[1]);
            }
        }
        drop(parsers);
        reml_parse_parser_release(old);
        reml_parse_parser_release(current);
    }
}
#[test]
fn nfc_preserves_input_carriers_normalization_acceptance_and_native_ownership() {
    let bad = [0xff, 0xfe];
    let invalid = reml_string_t {
        data: bad.as_ptr(),
        length: 2,
    };
    let absent = reml_string_t {
        data: std::ptr::null(),
        length: 1,
    };
    let negative = reml_string_t {
        data: std::ptr::dangling(),
        length: -1,
    };
    for text in [
        std::ptr::null(),
        &arg(""),
        &arg("é"),
        &arg("e\u{301}"),
        &arg("日本語"),
        &arg("\u{212b}"),
        &invalid,
        &absent,
        &negative,
    ] {
        let old = before_reml_parse_require_nfc(text);
        let current = reml_parse_require_nfc(text);
        assert_eq!(ParseValue(old), ParseValue(current));
        unsafe {
            dec_ref(old);
            dec_ref(current);
        }
    }
    for text in ["é", "e\u{301}"] {
        let owned = text.to_owned();
        let old = before_reml_parse_require_nfc(&arg(&owned));
        let current = reml_parse_require_nfc(&arg(&owned));
        drop(owned);
        assert_eq!(ParseValue(old), ParseValue(current));
        unsafe {
            dec_ref(old);
            dec_ref(current);
        }
    }
}
fn warning_snapshot(value: *const reml_string_t, before: bool) -> Vec<String> {
    let _ = crate::take_runtime_abi_diagnostics();
    let result = if before {
        before_reml_parse_warn_confusable(value)
    } else {
        reml_parse_warn_confusable(value)
    };
    assert!(result.is_null());
    crate::take_runtime_abi_diagnostics()
        .into_iter()
        .map(|d| format!("{d:?}"))
        .collect()
}
#[test]
fn mixed_script_preserves_japanese_exception_warning_fields_and_transport_order() {
    for a in ["", "a", "α", "а", "漢", "あ", "ア", "1"] {
        for b in ["", "a", "α", "а", "漢", "あ", "ア", "1"] {
            for c in ["", "a", "α", "а", "漢", "あ", "ア", "1"] {
                let owned = format!("{a}{b}{c}");
                assert_eq!(
                    warning_snapshot(&arg(&owned), true),
                    warning_snapshot(&arg(&owned), false)
                );
            }
        }
    }
    let bad = [0xff];
    let invalid = reml_string_t {
        data: bad.as_ptr(),
        length: 1,
    };
    let negative = reml_string_t {
        data: std::ptr::dangling(),
        length: -1,
    };
    for text in [std::ptr::null(), &invalid, &negative] {
        assert_eq!(warning_snapshot(text, true), warning_snapshot(text, false));
    }
    let _ = crate::take_runtime_abi_diagnostics();
    before_reml_parse_warn_confusable(&arg("aа"));
    before_reml_parse_warn_confusable(&arg("α漢"));
    let old = format!("{:?}", crate::take_runtime_abi_diagnostics());
    reml_parse_warn_confusable(&arg("aа"));
    reml_parse_warn_confusable(&arg("α漢"));
    let current = format!("{:?}", crate::take_runtime_abi_diagnostics());
    assert_eq!(old, current);
    assert!(warning_snapshot(&arg("漢あア"), false).is_empty());
    let warnings = warning_snapshot(&arg("aа"), false);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("unicode.confusable"));
}
