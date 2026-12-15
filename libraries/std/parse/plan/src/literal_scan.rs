//! Literal scanning and decoding. Borrows input only and keeps no evaluator, host, or layout state.

use super::StringLiteralKind;

#[derive(Clone, Copy)]
pub(super) struct LiteralFailure {
    pub(super) code: &'static str,
    pub(super) expected: &'static str,
    pub(super) offset: usize,
}

fn decode_escaped_literal_body(body: &str) -> Result<String, &'static str> {
    let mut output = String::new();
    let mut chars = body.chars().peekable();
    while let Some(character) = chars.next() {
        if character != '\\' {
            output.push(character);
            continue;
        }
        let escaped = chars.next().ok_or("completed escape")?;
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
            'u' => output.push(decode_unicode_escape(&mut chars)?),
            _ => return Err("known escape"),
        }
    }
    Ok(output)
}

fn decode_unicode_escape(
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
) -> Result<char, &'static str> {
    if chars.next() != Some('{') {
        return Err("Unicode escape with opening brace");
    }
    let mut hex = String::new();
    loop {
        match chars.next() {
            Some('}') => break,
            Some(character) if character.is_ascii_hexdigit() && hex.len() < 6 => {
                hex.push(character);
            }
            _ => return Err("valid Unicode escape"),
        }
    }
    if hex.is_empty() {
        return Err("non-empty Unicode escape");
    }
    let scalar = u32::from_str_radix(&hex, 16)
        .ok()
        .and_then(char::from_u32)
        .ok_or("Unicode scalar value")?;
    Ok(scalar)
}

fn common_dedent(body: &str) -> String {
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

pub(super) fn parse_string_literal_at(
    input: &str,
    start: usize,
    kind: &StringLiteralKind,
) -> Result<(String, usize), LiteralFailure> {
    let remaining = &input[start..];
    match kind {
        StringLiteralKind::Escaped => parse_escaped_string(remaining, start, input.len()),
        StringLiteralKind::Raw { hashes } => {
            parse_raw_string(remaining, start, input.len(), *hashes)
        }
        StringLiteralKind::Multiline { dedent } => {
            parse_multiline_string(remaining, start, input.len(), *dedent)
        }
    }
}

fn parse_escaped_string(
    remaining: &str,
    start: usize,
    input_len: usize,
) -> Result<(String, usize), LiteralFailure> {
    if !remaining.starts_with('"') {
        return Err(LiteralFailure {
            code: "parse.literal.string_open",
            expected: "opening quote",
            offset: start,
        });
    }
    let mut escaped = false;
    for (offset, character) in remaining[1..].char_indices() {
        let absolute = 1 + offset;
        if matches!(character, '\n' | '\r') {
            return Err(LiteralFailure {
                code: "parse.literal.string_newline",
                expected: "single-line string",
                offset: start + absolute,
            });
        }
        if escaped {
            escaped = false;
            continue;
        }
        if character == '\\' {
            escaped = true;
            continue;
        }
        if character == '"' {
            let body = &remaining[1..absolute];
            let decoded = decode_escaped_literal_body(body).map_err(|expected| LiteralFailure {
                code: "parse.literal.escape_invalid",
                expected,
                offset: start + absolute,
            })?;
            return Ok((decoded, start + absolute + 1));
        }
    }
    Err(LiteralFailure {
        code: "parse.literal.string_unterminated",
        expected: "closing quote",
        offset: input_len,
    })
}

fn parse_raw_string(
    remaining: &str,
    start: usize,
    input_len: usize,
    hashes: u32,
) -> Result<(String, usize), LiteralFailure> {
    let hashes = "#".repeat(hashes as usize);
    let prefix = format!("r{hashes}\"");
    let suffix = format!("\"{hashes}");
    if !remaining.starts_with(&prefix) {
        return Err(LiteralFailure {
            code: "parse.literal.raw_open",
            expected: "raw string opening delimiter",
            offset: start,
        });
    }
    let body_start = prefix.len();
    let Some(relative_end) = remaining[body_start..].find(&suffix) else {
        return Err(LiteralFailure {
            code: "parse.literal.raw_unterminated",
            expected: "raw string closing delimiter",
            offset: input_len,
        });
    };
    let body_end = body_start + relative_end;
    Ok((
        remaining[body_start..body_end].into(),
        start + body_end + suffix.len(),
    ))
}

fn parse_multiline_string(
    remaining: &str,
    start: usize,
    input_len: usize,
    dedent: bool,
) -> Result<(String, usize), LiteralFailure> {
    let delimiter = "\"\"\"";
    if !remaining.starts_with(delimiter) {
        return Err(LiteralFailure {
            code: "parse.literal.multiline_open",
            expected: "multiline opening delimiter",
            offset: start,
        });
    }
    let body_start = delimiter.len();
    let Some(relative_end) = remaining[body_start..].find(delimiter) else {
        return Err(LiteralFailure {
            code: "parse.literal.multiline_unterminated",
            expected: "multiline closing delimiter",
            offset: input_len,
        });
    };
    let body_end = body_start + relative_end;
    let body = &remaining[body_start..body_end];
    Ok((
        if dedent {
            common_dedent(body)
        } else {
            body.into()
        },
        start + body_end + delimiter.len(),
    ))
}

pub(super) fn parse_char_literal_at(
    input: &str,
    start: usize,
) -> Result<(char, usize), LiteralFailure> {
    let remaining = &input[start..];
    if !remaining.starts_with('\'') {
        return Err(LiteralFailure {
            code: "parse.literal.char_open",
            expected: "opening single quote",
            offset: start,
        });
    }
    let mut escaped = false;
    for (offset, character) in remaining[1..].char_indices() {
        let absolute = 1 + offset;
        if matches!(character, '\n' | '\r') {
            return Err(LiteralFailure {
                code: "parse.literal.char_newline",
                expected: "single-line character literal",
                offset: start + absolute,
            });
        }
        if escaped {
            escaped = false;
            continue;
        }
        if character == '\\' {
            escaped = true;
            continue;
        }
        if character == '\'' {
            let body = &remaining[1..absolute];
            let value = decode_char_body(body, start + absolute)?;
            return Ok((value, start + absolute + 1));
        }
    }
    Err(LiteralFailure {
        code: "parse.literal.char_unterminated",
        expected: "closing single quote",
        offset: input.len(),
    })
}

fn decode_char_body(body: &str, offset: usize) -> Result<char, LiteralFailure> {
    let decoded = decode_escaped_literal_body(body).map_err(|expected| LiteralFailure {
        code: "parse.literal.escape_invalid",
        expected,
        offset,
    })?;
    let mut values = decoded.chars();
    let Some(value) = values.next() else {
        return Err(LiteralFailure {
            code: "parse.literal.char_empty",
            expected: "one Unicode scalar value",
            offset,
        });
    };
    if values.next().is_some() {
        return Err(LiteralFailure {
            code: "parse.literal.char_multiple",
            expected: "one Unicode scalar value",
            offset,
        });
    }
    Ok(value)
}

fn ascii_digit_for_radix(byte: u8, radix: u8) -> bool {
    (byte as char).is_digit(u32::from(radix))
}

pub(super) fn scan_ascii_digits(bytes: &[u8], mut cursor: usize, radix: u8) -> (usize, usize) {
    let mut digits = 0;
    while cursor < bytes.len() {
        if ascii_digit_for_radix(bytes[cursor], radix) {
            cursor += 1;
            digits += 1;
        } else if bytes[cursor] == b'_'
            && digits > 0
            && bytes
                .get(cursor + 1)
                .is_some_and(|next| ascii_digit_for_radix(*next, radix))
        {
            cursor += 1;
        } else {
            break;
        }
    }
    (cursor, digits)
}

pub(super) fn scan_float_end(input: &str, start: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut cursor = start;
    if bytes
        .get(cursor)
        .is_some_and(|byte| matches!(byte, b'+' | b'-'))
    {
        cursor += 1;
    }
    let (integer_end, integer_digits) = scan_ascii_digits(bytes, cursor, 10);
    if integer_digits == 0 {
        return None;
    }
    cursor = integer_end;
    let mut has_fraction = false;
    if bytes.get(cursor) == Some(&b'.') {
        has_fraction = true;
        let (fraction_end, fraction_digits) = scan_ascii_digits(bytes, cursor + 1, 10);
        if fraction_digits == 0 {
            return None;
        }
        cursor = fraction_end;
    }
    let mut has_exponent = false;
    if bytes
        .get(cursor)
        .is_some_and(|byte| matches!(byte, b'e' | b'E'))
    {
        has_exponent = true;
        cursor = scan_float_exponent(bytes, cursor)?;
    }
    (has_fraction || has_exponent).then_some(cursor)
}

fn scan_float_exponent(bytes: &[u8], mut cursor: usize) -> Option<usize> {
    cursor += 1;
    if bytes
        .get(cursor)
        .is_some_and(|byte| matches!(byte, b'+' | b'-'))
    {
        cursor += 1;
    }
    let (exponent_end, exponent_digits) = scan_ascii_digits(bytes, cursor, 10);
    if exponent_digits == 0 {
        return None;
    }
    Some(exponent_end)
}

#[cfg(test)]
#[path = "literal_scan_tests.rs"]
mod tests;
