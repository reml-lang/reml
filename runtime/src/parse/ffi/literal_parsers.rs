//! Private literal construction, input scanning, escape and Unicode decoding, and diagnostics.
use super::{
    box_string_from_str, invalid_text_parser, parser_into_ptr, parser_into_ptr_with_plan,
    primitive_runtime_plan, reml_box_char, reml_parse_parser_t, ParseValue,
};
use crate::parse::combinator::{InputPosition, ParseError, ParseState, Parser, Reply};
use reml_parse_plan::{PlanNode, StringLiteralKind};
use std::{iter::Peekable, str::Chars};

/// Parses an ordinary string literal.
pub(super) fn decode_string_literal_body(body: &str) -> Result<String, &'static str> {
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
                let (scalar, _hex) = read_string_unicode_escape(&mut chars)?;
                output.push(scalar);
            }
            _ => return Err("stringLit: 未知の escape です"),
        }
    }
    Ok(output)
}

pub(super) fn dedent_multiline_body(body: &str) -> String {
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

#[no_mangle]
pub extern "C" fn reml_std_parse_string_lit_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(parse_escaped_string);
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::StringLiteral {
            kind: StringLiteralKind::Escaped,
        }),
    )
}

/// Parses a raw string literal.
#[no_mangle]
pub extern "C" fn reml_std_parse_string_raw_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(parse_raw_string);
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::StringLiteral {
            kind: StringLiteralKind::Raw { hashes: 0 },
        }),
    )
}

/// Parses a raw string literal with hash delimiters.
#[no_mangle]
pub extern "C" fn reml_std_parse_string_raw_hash_v1(_level: i64) -> *mut reml_parse_parser_t {
    let Ok(level) = usize::try_from(_level) else {
        return invalid_text_parser("stringRawHash: hash levelは0以上でなければなりません");
    };
    if level > 255 {
        return invalid_text_parser("stringRawHash: hash level上限255を超えています");
    }
    let parser = Parser::new(move |state| parse_raw_hash_string(state, level));
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::StringLiteral {
            kind: StringLiteralKind::Raw {
                hashes: u32::try_from(level).unwrap_or(u32::MAX),
            },
        }),
    )
}

/// Parses a multiline string literal.
#[no_mangle]
pub extern "C" fn reml_std_parse_string_multiline_v1(_dedent: bool) -> *mut reml_parse_parser_t {
    let parser = Parser::new(move |state| parse_multiline_string(state, _dedent));
    parser_into_ptr_with_plan(
        parser,
        primitive_runtime_plan(PlanNode::StringLiteral {
            kind: StringLiteralKind::Multiline { dedent: _dedent },
        }),
    )
}

/// Parses a character literal.
#[no_mangle]
pub extern "C" fn reml_std_parse_char_lit_v1() -> *mut reml_parse_parser_t {
    let parser = Parser::new(parse_char_literal);
    parser_into_ptr(parser)
}

fn scan_escaped_string_end(remaining: &str) -> Result<usize, LiteralFailure> {
    if !remaining.starts_with('\"') {
        return Err(LiteralFailure {
            message: "stringLit: 開始 \" がありません",
            consumed: false,
        });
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
            return Err(LiteralFailure {
                message: "stringLit: 改行は許可されません",
                consumed: true,
            });
        }
        idx += 1;
    }
    if idx > bytes.len() || bytes.get(idx.saturating_sub(1)) != Some(&b'"') {
        return Err(LiteralFailure {
            message: "stringLit: 終端 \" がありません",
            consumed: true,
        });
    }
    Ok(idx)
}

fn parse_escaped_string(state: &mut ParseState) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let remaining = start_input.remaining();
    let idx = match scan_escaped_string_end(remaining) {
        Ok(idx) => idx,
        Err(failure) => return literal_failure_reply(failure, start_input.position()),
    };
    let rest = start_input.advance(idx);
    let span = start_input.span_to(&rest);
    let decoded = match decode_string_literal_body(&remaining[1..idx - 1]) {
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
}

fn parse_raw_string(state: &mut ParseState) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let remaining = start_input.remaining();
    let mut idx = match scan_raw_string_end(remaining) {
        Ok(index) => index,
        Err(failure) => return literal_failure_reply(failure, start_input.position()),
    };
    let value = box_string_from_str(&remaining[2..idx]);
    idx += 1;
    let rest = start_input.advance(idx);
    let span = start_input.span_to(&rest);
    state.set_input(rest.clone());
    Reply::Ok {
        value,
        span,
        consumed: true,
        committed: false,
        rest,
    }
}

fn parse_raw_hash_string(state: &mut ParseState, level: usize) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let remaining = start_input.remaining();
    let mut prefix = String::from("r");
    prefix.push_str(&"#".repeat(level));
    prefix.push('"');
    let (idx, end_idx) = match scan_raw_hash_end(remaining, &prefix, level) {
        Ok(index) => index,
        Err(failure) => return literal_failure_reply(failure, start_input.position()),
    };
    let value = box_string_from_str(&remaining[prefix.len()..idx]);
    let rest = start_input.advance(end_idx);
    let span = start_input.span_to(&rest);
    state.set_input(rest.clone());
    Reply::Ok {
        value,
        span,
        consumed: true,
        committed: false,
        rest,
    }
}

fn parse_multiline_string(state: &mut ParseState, _dedent: bool) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let remaining = start_input.remaining();
    let mut idx = match scan_multiline_end(remaining) {
        Ok(index) => index,
        Err(failure) => return literal_failure_reply(failure, start_input.position()),
    };
    let body = &remaining[3..idx];
    let decoded = if _dedent {
        dedent_multiline_body(body)
    } else {
        body.to_string()
    };
    let value = box_string_from_str(&decoded);
    idx += 3;
    let rest = start_input.advance(idx);
    let span = start_input.span_to(&rest);
    state.set_input(rest.clone());
    Reply::Ok {
        value,
        span,
        consumed: true,
        committed: false,
        rest,
    }
}

fn scan_char_unicode_end(
    bytes: &[u8],
    mut idx: usize,
    escape: &str,
) -> Result<usize, LiteralFailure> {
    if !escape.starts_with("u{") {
        return Err(LiteralFailure {
            message: "charLit: 無効な Unicode エスケープです",
            consumed: true,
        });
    }
    let mut hex_idx = idx + 3;
    let mut saw_digit = false;
    while hex_idx < bytes.len() {
        let b = bytes[hex_idx];
        if b == b'}' {
            if !saw_digit {
                return Err(LiteralFailure {
                    message: "charLit: Unicode エスケープが空です",
                    consumed: true,
                });
            }
            hex_idx += 1;
            idx = hex_idx;
            break;
        }
        if b.is_ascii_hexdigit() {
            saw_digit = true;
            hex_idx += 1;
        } else {
            return Err(LiteralFailure {
                message: "charLit: Unicode エスケープが不正です",
                consumed: true,
            });
        }
    }
    if idx == 1 {
        return Err(LiteralFailure {
            message: "charLit: Unicode エスケープが終端していません",
            consumed: true,
        });
    }
    Ok(idx)
}

fn scan_char_literal_end(remaining: &str) -> Result<usize, LiteralFailure> {
    if !remaining.starts_with('\'') {
        return Err(LiteralFailure {
            message: "charLit: 開始 ' がありません",
            consumed: false,
        });
    }
    let bytes = remaining.as_bytes();
    let mut idx = 1usize;
    if idx >= bytes.len() {
        return Err(LiteralFailure {
            message: "charLit: 文字がありません",
            consumed: true,
        });
    }
    let rest = &remaining[idx..];
    let mut chars = rest.chars();
    let Some(ch) = chars.next() else {
        return Err(LiteralFailure {
            message: "charLit: 文字がありません",
            consumed: true,
        });
    };
    if ch == '\n' || ch == '\r' {
        return Err(LiteralFailure {
            message: "charLit: 改行は許可されません",
            consumed: true,
        });
    }
    if ch == '\\' {
        let escape = &remaining[idx + 1..];
        let mut escape_chars = escape.chars();
        let Some(esc) = escape_chars.next() else {
            return Err(LiteralFailure {
                message: "charLit: エスケープが終端していません",
                consumed: true,
            });
        };
        if esc == 'u' {
            idx = scan_char_unicode_end(bytes, idx, escape)?;
        } else {
            idx += 1 + esc.len_utf8();
        }
    } else {
        idx += ch.len_utf8();
    }
    if idx >= bytes.len() || bytes[idx] != b'\'' {
        return Err(LiteralFailure {
            message: "charLit: 終端 ' がありません",
            consumed: true,
        });
    }
    Ok(idx)
}

fn parse_char_literal(state: &mut ParseState) -> Reply<ParseValue> {
    let start_input = state.input().clone();
    let remaining = start_input.remaining();
    let mut idx = match scan_char_literal_end(remaining) {
        Ok(idx) => idx,
        Err(failure) => return literal_failure_reply(failure, start_input.position()),
    };
    let decoded = match decode_string_literal_body(&remaining[1..idx]) {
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
}

struct LiteralFailure {
    message: &'static str,
    consumed: bool,
}
fn literal_failure_reply<T>(failure: LiteralFailure, position: InputPosition) -> Reply<T> {
    Reply::Err {
        error: ParseError::new(failure.message, position),
        consumed: failure.consumed,
        committed: false,
    }
}

fn read_string_unicode_escape(
    chars: &mut Peekable<Chars<'_>>,
) -> Result<(char, String), &'static str> {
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
    Ok((scalar, hex))
}

fn scan_raw_string_end(remaining: &str) -> Result<usize, LiteralFailure> {
    if !remaining.starts_with("r\"") {
        return Err(LiteralFailure {
            message: "stringRaw: 開始 r\" がありません",
            consumed: false,
        });
    }
    let bytes = remaining.as_bytes();
    let mut idx = 2usize;
    while idx < bytes.len() {
        if bytes[idx] == b'"' {
            return Ok(idx);
        }
        idx += 1;
    }
    Err(LiteralFailure {
        message: "stringRaw: 終端 \" がありません",
        consumed: true,
    })
}

fn scan_raw_hash_end(
    remaining: &str,
    prefix: &str,
    level: usize,
) -> Result<(usize, usize), LiteralFailure> {
    if !remaining.starts_with(prefix) {
        return Err(LiteralFailure {
            message: "stringRawHash: 開始 r#\" がありません",
            consumed: false,
        });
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
                return Ok((idx, end_idx));
            }
        }
        idx += 1;
    }
    Err(LiteralFailure {
        message: "stringRawHash: 終端 \"# がありません",
        consumed: true,
    })
}

fn scan_multiline_end(remaining: &str) -> Result<usize, LiteralFailure> {
    if !remaining.starts_with("\"\"\"") {
        return Err(LiteralFailure {
            message: "stringMultiline: 開始 \"\"\" がありません",
            consumed: false,
        });
    }
    let bytes = remaining.as_bytes();
    let mut idx = 3usize;
    while idx + 2 < bytes.len() {
        if bytes[idx] == b'"' && bytes[idx + 1] == b'"' && bytes[idx + 2] == b'"' {
            return Ok(idx);
        }
        idx += 1;
    }
    Err(LiteralFailure {
        message: "stringMultiline: 終端 \"\"\" がありません",
        consumed: true,
    })
}

#[cfg(test)]
#[path = "literal_parsers_tests.rs"]
mod tests;
