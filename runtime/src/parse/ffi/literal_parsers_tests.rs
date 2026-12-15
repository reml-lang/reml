//! Compares literal scanning, diagnostics, state, and owned results with the original entry points.
use super::super::{dec_ref, parser_from_ptr, reml_parse_parser_release, FfiParser};
use super::*;
use crate::run_config::RunConfig;
fn before_decode_string_literal_body(body: &str) -> Result<String, &'static str> {
    let mut output = String::new();
    let mut chars = body.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            output.push(ch);
            continue;
        }
        let escaped = chars.next().ok_or("stringLit: escape が未完了です")?;
        match escaped {
            '"' => output.push('"'),
            '\'' => output.push('\''),
            '\\' => output.push('\\'),
            '/' => output.push('/'),
            'b' => output.push('\u{0008}'),
            'f' => output.push('\u{000C}'),
            'n' => output.push('\n'),
            'r' => output.push('\r'),
            't' => output.push('\t'),
            '0' => output.push('\0'),
            'u' => {
                if chars.next() != Some('{') {
                    return Err("stringLit: Unicode escape には `{` が必要です");
                }
                let mut hex = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some(ch) if ch.is_ascii_hexdigit() && hex.len() < 6 => hex.push(ch),
                        _ => return Err("stringLit: Unicode escape が不正です"),
                    }
                }
                if hex.is_empty() {
                    return Err("stringLit: Unicode escape が空です");
                }
                let scalar = u32::from_str_radix(&hex, 16)
                    .ok()
                    .and_then(char::from_u32)
                    .ok_or("stringLit: Unicode scalar が不正です")?;
                output.push(scalar);
            }
            _ => return Err("stringLit: 未知の escape です"),
        }
    }
    Ok(output)
}

fn before_dedent_multiline_body(body: &str) -> String {
    let lines = body.split('\n').collect::<Vec<_>>();
    let indent = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            line.chars()
                .take_while(|character| matches!(character, ' ' | '\t'))
                .count()
        })
        .min()
        .unwrap_or(0);
    lines
        .into_iter()
        .map(|line| {
            if line.trim().is_empty() {
                String::new()
            } else {
                line.chars().skip(indent).collect()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

extern "C" fn before_reml_std_parse_string_lit_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let remaining = start_input.remaining();
        if !remaining.starts_with('\"') {
            return Reply::Err {
                error: ParseError::new("stringLit: 開始 \" がありません", start_input.position()),
                consumed: false,
                committed: false,
            };
        }
        let bytes = remaining.as_bytes();
        let mut idx = 1usize;
        while idx < bytes.len() {
            let b = bytes[idx];
            if b == b'\\' {
                idx = idx.saturating_add(2);
                continue;
            }
            if b == b'"' {
                idx += 1;
                break;
            }
            if b == b'\n' || b == b'\r' {
                return Reply::Err {
                    error: ParseError::new(
                        "stringLit: 改行は許可されません",
                        start_input.position(),
                    ),
                    consumed: true,
                    committed: false,
                };
            }
            idx += 1;
        }
        if idx > bytes.len() || bytes.get(idx.saturating_sub(1)) != Some(&b'"') {
            return Reply::Err {
                error: ParseError::new("stringLit: 終端 \" がありません", start_input.position()),
                consumed: true,
                committed: false,
            };
        }
        let rest = start_input.advance(idx);
        let span = start_input.span_to(&rest);
        let decoded = match before_decode_string_literal_body(&remaining[1..idx - 1]) {
            Ok(decoded) => decoded,
            Err(message) => {
                return Reply::Err {
                    error: ParseError::new(message, start_input.position()),
                    consumed: true,
                    committed: false,
                };
            }
        };
        state.set_input(rest.clone());
        Reply::Ok {
            value: box_string_from_str(&decoded),
            span,
            consumed: true,
            committed: false,
            rest,
        }
    });
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::StringLiteral {
            kind: StringLiteralKind::Escaped,
        }),
    )
}

extern "C" fn before_reml_std_parse_string_raw_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let remaining = start_input.remaining();
        if !remaining.starts_with("r\"") {
            return Reply::Err {
                error: ParseError::new("stringRaw: 開始 r\" がありません", start_input.position()),
                consumed: false,
                committed: false,
            };
        }
        let bytes = remaining.as_bytes();
        let mut idx = 2usize;
        while idx < bytes.len() {
            if bytes[idx] == b'"' {
                let value = box_string_from_str(&remaining[2..idx]);
                idx += 1;
                let rest = start_input.advance(idx);
                let span = start_input.span_to(&rest);
                state.set_input(rest.clone());
                return Reply::Ok {
                    value,
                    span,
                    consumed: true,
                    committed: false,
                    rest,
                };
            }
            idx += 1;
        }
        Reply::Err {
            error: ParseError::new("stringRaw: 終端 \" がありません", start_input.position()),
            consumed: true,
            committed: false,
        }
    });
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::StringLiteral {
            kind: StringLiteralKind::Raw { hashes: 0 },
        }),
    )
}

extern "C" fn before_reml_std_parse_string_raw_hash_v1(_level: i64) -> *mut reml_parse_parser_t {
    let Ok(level) = usize::try_from(_level) else {
        return invalid_text_parser("stringRawHash: hash levelは0以上でなければなりません");
    };
    if level > 255 {
        return invalid_text_parser("stringRawHash: hash level上限255を超えています");
    }
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let remaining = start_input.remaining();
        let mut prefix = String::from("r");
        prefix.push_str(&"#".repeat(level));
        prefix.push('"');
        if !remaining.starts_with(&prefix) {
            return Reply::Err {
                error: ParseError::new(
                    "stringRawHash: 開始 r#\" がありません",
                    start_input.position(),
                ),
                consumed: false,
                committed: false,
            };
        }
        let bytes = remaining.as_bytes();
        let mut idx = prefix.len();
        while idx < bytes.len() {
            if bytes[idx] == b'"' {
                let mut end_idx = idx + 1;
                let mut matched = true;
                for _ in 0..level {
                    if bytes.get(end_idx) != Some(&b'#') {
                        matched = false;
                        break;
                    }
                    end_idx += 1;
                }
                if matched {
                    let value = box_string_from_str(&remaining[prefix.len()..idx]);
                    let rest = start_input.advance(end_idx);
                    let span = start_input.span_to(&rest);
                    state.set_input(rest.clone());
                    return Reply::Ok {
                        value,
                        span,
                        consumed: true,
                        committed: false,
                        rest,
                    };
                }
            }
            idx += 1;
        }
        Reply::Err {
            error: ParseError::new(
                "stringRawHash: 終端 \"# がありません",
                start_input.position(),
            ),
            consumed: true,
            committed: false,
        }
    });
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::StringLiteral {
            kind: StringLiteralKind::Raw {
                hashes: u32::try_from(level).unwrap_or(u32::MAX),
            },
        }),
    )
}

extern "C" fn before_reml_std_parse_string_multiline_v1(_dedent: bool) -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let remaining = start_input.remaining();
        if !remaining.starts_with("\"\"\"") {
            return Reply::Err {
                error: ParseError::new(
                    "stringMultiline: 開始 \"\"\" がありません",
                    start_input.position(),
                ),
                consumed: false,
                committed: false,
            };
        }
        let bytes = remaining.as_bytes();
        let mut idx = 3usize;
        while idx + 2 < bytes.len() {
            if bytes[idx] == b'"' && bytes[idx + 1] == b'"' && bytes[idx + 2] == b'"' {
                let body = &remaining[3..idx];
                let decoded = if _dedent {
                    before_dedent_multiline_body(body)
                } else {
                    body.to_string()
                };
                let value = box_string_from_str(&decoded);
                idx += 3;
                let rest = start_input.advance(idx);
                let span = start_input.span_to(&rest);
                state.set_input(rest.clone());
                return Reply::Ok {
                    value,
                    span,
                    consumed: true,
                    committed: false,
                    rest,
                };
            }
            idx += 1;
        }
        Reply::Err {
            error: ParseError::new(
                "stringMultiline: 終端 \"\"\" がありません",
                start_input.position(),
            ),
            consumed: true,
            committed: false,
        }
    });
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::StringLiteral {
            kind: StringLiteralKind::Multiline { dedent: _dedent },
        }),
    )
}

extern "C" fn before_reml_std_parse_char_lit_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| {
        let start_input = state.input().clone();
        let remaining = start_input.remaining();
        if !remaining.starts_with('\'') {
            return Reply::Err {
                error: ParseError::new("charLit: 開始 ' がありません", start_input.position()),
                consumed: false,
                committed: false,
            };
        }
        let bytes = remaining.as_bytes();
        let mut idx = 1usize;
        if idx >= bytes.len() {
            return Reply::Err {
                error: ParseError::new("charLit: 文字がありません", start_input.position()),
                consumed: true,
                committed: false,
            };
        }
        let rest = &remaining[idx..];
        let mut chars = rest.chars();
        let Some(ch) = chars.next() else {
            return Reply::Err {
                error: ParseError::new("charLit: 文字がありません", start_input.position()),
                consumed: true,
                committed: false,
            };
        };
        if ch == '\n' || ch == '\r' {
            return Reply::Err {
                error: ParseError::new("charLit: 改行は許可されません", start_input.position()),
                consumed: true,
                committed: false,
            };
        }
        if ch == '\\' {
            let escape = &remaining[idx + 1..];
            let mut escape_chars = escape.chars();
            let Some(esc) = escape_chars.next() else {
                return Reply::Err {
                    error: ParseError::new(
                        "charLit: エスケープが終端していません",
                        start_input.position(),
                    ),
                    consumed: true,
                    committed: false,
                };
            };
            if esc == 'u' {
                if !escape.starts_with("u{") {
                    return Reply::Err {
                        error: ParseError::new(
                            "charLit: 無効な Unicode エスケープです",
                            start_input.position(),
                        ),
                        consumed: true,
                        committed: false,
                    };
                }
                let mut hex_idx = idx + 3;
                let mut saw_digit = false;
                while hex_idx < bytes.len() {
                    let b = bytes[hex_idx];
                    if b == b'}' {
                        if !saw_digit {
                            return Reply::Err {
                                error: ParseError::new(
                                    "charLit: Unicode エスケープが空です",
                                    start_input.position(),
                                ),
                                consumed: true,
                                committed: false,
                            };
                        }
                        hex_idx += 1;
                        idx = hex_idx;
                        break;
                    }
                    if b.is_ascii_hexdigit() {
                        saw_digit = true;
                        hex_idx += 1;
                    } else {
                        return Reply::Err {
                            error: ParseError::new(
                                "charLit: Unicode エスケープが不正です",
                                start_input.position(),
                            ),
                            consumed: true,
                            committed: false,
                        };
                    }
                }
                if idx == 1 {
                    return Reply::Err {
                        error: ParseError::new(
                            "charLit: Unicode エスケープが終端していません",
                            start_input.position(),
                        ),
                        consumed: true,
                        committed: false,
                    };
                }
            } else {
                idx += 1 + esc.len_utf8();
            }
        } else {
            idx += ch.len_utf8();
        }
        if idx >= bytes.len() || bytes[idx] != b'\'' {
            return Reply::Err {
                error: ParseError::new("charLit: 終端 ' がありません", start_input.position()),
                consumed: true,
                committed: false,
            };
        }
        let decoded = match before_decode_string_literal_body(&remaining[1..idx]) {
            Ok(value) => value,
            Err(message) => {
                return Reply::Err {
                    error: ParseError::new(message, start_input.position()),
                    consumed: true,
                    committed: false,
                };
            }
        };
        let mut decoded_chars = decoded.chars();
        let Some(value) = decoded_chars.next() else {
            return Reply::Err {
                error: ParseError::new("charLit: 文字がありません", start_input.position()),
                consumed: true,
                committed: false,
            };
        };
        if decoded_chars.next().is_some() {
            return Reply::Err {
                error: ParseError::new("charLit: 複数文字は許可されません", start_input.position()),
                consumed: true,
                committed: false,
            };
        }
        idx += 1;
        let rest = start_input.advance(idx);
        let span = start_input.span_to(&rest);
        state.set_input(rest.clone());
        Reply::Ok {
            value: ParseValue(unsafe { reml_box_char(value as u32) }),
            span,
            consumed: true,
            committed: false,
            rest,
        }
    });
    parser_into_ptr(parser)
}

fn observe(parser: &FfiParser, input: &str) -> String {
    let mut state = ParseState::new(input, RunConfig::default());
    match parser.parse(&mut state) {
        Reply::Ok {
            value,
            span,
            consumed,
            committed,
            rest,
        } => {
            let output = format!(
                "ok:{value:?}:{span:?}:{consumed}:{committed}:{:?}:{:?}",
                rest.position(),
                state.input().position()
            );
            unsafe {
                dec_ref(value.ptr());
            }
            output
        }
        Reply::Err {
            error,
            consumed,
            committed,
        } => format!(
            "err:{error:?}:{consumed}:{committed}:{:?}",
            state.input().position()
        ),
    }
}
fn observe_outcome(parser: &FfiParser, input: &str) -> String {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| observe(parser, input))) {
        Ok(result) => result,
        Err(payload) => {
            let message = payload
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| payload.downcast_ref::<&str>().copied())
                .unwrap_or("非文字列panic");
            format!("panic:{message}")
        }
    }
}
fn compare(before: *mut reml_parse_parser_t, current: *mut reml_parse_parser_t, inputs: &[&str]) {
    let a = parser_from_ptr(before).unwrap();
    let b = parser_from_ptr(current).unwrap();
    for input in inputs {
        assert_eq!(
            observe_outcome(&a, input),
            observe_outcome(&b, input),
            "input {input:?}"
        );
    }
    drop(a);
    drop(b);
    reml_parse_parser_release(before);
    reml_parse_parser_release(current);
}
#[test]
fn all_literal_parsers_match_legacy_boundary_diagnostics_and_state() {
    compare(
        before_reml_std_parse_char_lit_v1(),
        reml_std_parse_char_lit_v1(),
        &[
            "",
            "x",
            "'",
            "''",
            "'a'",
            "'ab'",
            "'é'",
            "'😀'",
            "'\\n'",
            "'\\0'",
            "'\\q'",
            "'\\u'",
            "'\\u{}'",
            "'\\u{3042}'",
            "'\\u{1f600}'",
            "'\\u{d800}'",
            "'\\u{110000}'",
            "'\\u{0000000}'",
            "'\\u{12g}'",
            "'\\u{12",
            "'\\",
            "'\\é'",
            "'a'x",
            "'\\n'x",
            "'\\u{3042}'x",
            "'\n'",
            "'\r'",
        ],
    );
    compare(
        before_reml_std_parse_string_lit_v1(),
        reml_std_parse_string_lit_v1(),
        &[
            "",
            "x",
            "\"",
            "\"\"",
            "\"a\"",
            "\"é😀\"x",
            "\"\\n\"",
            "\"\\0\"",
            "\"\\q\"",
            "\"\\u{}\"",
            "\"\\u{3042}\"",
            "\"\\u{1f600}\"",
            "\"\\u{d800}\"",
            "\"\\u{110000}\"",
            "\"\\u{0000000}\"",
            "\"\\u{12g}\"",
            "\"unterminated",
            "\"\\",
            "\"a\nb\"",
        ],
    );
    compare(
        before_reml_std_parse_string_raw_v1(),
        reml_std_parse_string_raw_v1(),
        &[
            "",
            "r",
            "r\"",
            "r\"\"",
            "r\"é😀\"x",
            "r\"a\\nb\"",
            "r\"a\nb\"",
            "r\"x",
        ],
    );
    for level in [-1, 0, 1, 2, 255, 256] {
        compare(
            before_reml_std_parse_string_raw_hash_v1(level),
            reml_std_parse_string_raw_hash_v1(level),
            &[
                "",
                "r\"\"",
                "r#\"\"#",
                "r##\"a\"#b\"##",
                "r#\"é😀\"#x",
                "r#\"x",
                "r#\"a\"",
                "r#\"a\"##",
            ],
        );
    }
    for dedent in [false, true] {
        compare(
            before_reml_std_parse_string_multiline_v1(dedent),
            reml_std_parse_string_multiline_v1(dedent),
            &[
                "",
                "\"\"\"",
                "\"\"\"\"\"\"",
                "\"\"\"a\"\"\"x",
                "\"\"\"  a\n    b\n\"\"\"",
                "\"\"\"\tあ\n\t😀\"\"\"",
                "\"\"\"a\"\"",
                "\"\"\"a\\nb\"\"\"",
            ],
        );
    }
}
#[test]
fn escape_unicode_and_dedent_output_matches_original_implementation() {
    for body in [
        "plain",
        "é😀",
        "\"",
        "\\",
        "\\n",
        "\\0",
        "\\u{3042}",
        "\\u{1f600}",
        "\\u{}",
        "\\u{d800}",
        "\\u{110000}",
        "\\u{0000000}",
        "\\u{0g}",
        "\\u{",
        "\\u0",
        "\\q",
    ] {
        assert_eq!(
            before_decode_string_literal_body(body),
            decode_string_literal_body(body),
            "body {body:?}"
        );
    }
    for body in [
        "",
        "  a\\n    b\\n",
        "  a\n    b\n",
        "\tあ\n\t\t😀",
        " \n\t\n",
        "a\r\n b",
    ] {
        assert_eq!(
            before_dedent_multiline_body(body),
            dedent_multiline_body(body)
        );
    }
}
#[test]
fn long_literal_timing_comparison_preserves_owned_results() {
    use std::{hint::black_box, time::Instant};
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let text = format!("\"{}\"", "\\u{1f600}".repeat(4096));
            compare(
                before_reml_std_parse_string_lit_v1(),
                reml_std_parse_string_lit_v1(),
                &[&text],
            );
        })
        .unwrap()
        .join()
        .unwrap();
    let before = before_reml_std_parse_string_lit_v1();
    let current = reml_std_parse_string_lit_v1();
    let a = parser_from_ptr(before).unwrap();
    let b = parser_from_ptr(current).unwrap();
    let text = "\"a\\u{3042}\\n😀\"";
    for round in 0..5 {
        let mut times = [0u128; 2];
        let mut sums = [0usize; 2];
        for index in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
            let start = Instant::now();
            let parser = if index == 0 { &a } else { &b };
            for _ in 0..2000 {
                sums[index] += black_box(observe(parser, text).len());
            }
            times[index] = start.elapsed().as_nanos();
        }
        assert_eq!(sums[0], sums[1]);
        println!(
            "CMR_LITERAL_PERF round={round} before_ns={} current_ns={} bytes={}",
            times[0], times[1], sums[0]
        );
    }
    drop(a);
    drop(b);
    reml_parse_parser_release(before);
    reml_parse_parser_release(current);
}
