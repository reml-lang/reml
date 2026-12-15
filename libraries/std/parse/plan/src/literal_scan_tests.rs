use super::*;

mod before {
    use super::StringLiteralKind;
    #[derive(Clone, Copy)]
    pub(super) struct LiteralFailure {
        pub(super) code: &'static str,
        pub(super) expected: &'static str,
        pub(super) offset: usize,
    }

    pub(super) fn decode_escaped_literal_body(body: &str) -> Result<String, &'static str> {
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
                'u' => {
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
                    output.push(scalar);
                }
                _ => return Err("known escape"),
            }
        }
        Ok(output)
    }

    pub(super) fn common_dedent(body: &str) -> String {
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
            StringLiteralKind::Escaped => {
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
                        let decoded = decode_escaped_literal_body(body).map_err(|expected| {
                            LiteralFailure {
                                code: "parse.literal.escape_invalid",
                                expected,
                                offset: start + absolute,
                            }
                        })?;
                        return Ok((decoded, start + absolute + 1));
                    }
                }
                Err(LiteralFailure {
                    code: "parse.literal.string_unterminated",
                    expected: "closing quote",
                    offset: input.len(),
                })
            }
            StringLiteralKind::Raw { hashes } => {
                let hashes = "#".repeat(*hashes as usize);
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
                        offset: input.len(),
                    });
                };
                let body_end = body_start + relative_end;
                Ok((
                    remaining[body_start..body_end].into(),
                    start + body_end + suffix.len(),
                ))
            }
            StringLiteralKind::Multiline { dedent } => {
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
                        offset: input.len(),
                    });
                };
                let body_end = body_start + relative_end;
                let body = &remaining[body_start..body_end];
                Ok((
                    if *dedent {
                        common_dedent(body)
                    } else {
                        body.into()
                    },
                    start + body_end + delimiter.len(),
                ))
            }
        }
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
                let decoded =
                    decode_escaped_literal_body(body).map_err(|expected| LiteralFailure {
                        code: "parse.literal.escape_invalid",
                        expected,
                        offset: start + absolute,
                    })?;
                let mut values = decoded.chars();
                let Some(value) = values.next() else {
                    return Err(LiteralFailure {
                        code: "parse.literal.char_empty",
                        expected: "one Unicode scalar value",
                        offset: start + absolute,
                    });
                };
                if values.next().is_some() {
                    return Err(LiteralFailure {
                        code: "parse.literal.char_multiple",
                        expected: "one Unicode scalar value",
                        offset: start + absolute,
                    });
                }
                return Ok((value, start + absolute + 1));
            }
        }
        Err(LiteralFailure {
            code: "parse.literal.char_unterminated",
            expected: "closing single quote",
            offset: input.len(),
        })
    }

    pub(super) fn ascii_digit_for_radix(byte: u8, radix: u8) -> bool {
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
            cursor = exponent_end;
        }
        (has_fraction || has_exponent).then_some(cursor)
    }
}

fn current_error(failure: LiteralFailure) -> (&'static str, &'static str, usize) {
    (failure.code, failure.expected, failure.offset)
}

fn old_error(failure: before::LiteralFailure) -> (&'static str, &'static str, usize) {
    (failure.code, failure.expected, failure.offset)
}

#[test]
fn literal_scanners_match_original_at_every_valid_offset() {
    let mut corpus: Vec<String> = [
        "",
        "\"\"",
        "\"雪🦀\"tail",
        "\"\\u{10ffff}\"",
        "\"\\u{110000}\"",
        "\"\\u{}\"",
        "\"\\u{1234567}\"",
        "\"\\u{d800}\"",
        "\"\\u123\"",
        "\"\\q\"",
        "\"\\\n\"",
        "\"\\\r\"",
        "\"\\",
        "'🦀'",
        "''",
        "'ab'",
        "'\\u{41}'",
        "'\\u{}'",
        "'\\\n'",
        "'\\'",
        "r\"a\"",
        "r##\"a\"#b\"##x",
        "\"\"\"\n  雪\n\t a\n\n\"\"\"",
        "\"\"\"unterminated",
        "12_3.4_5e-6_7rest",
        "1",
        "1.",
        "1e",
        "1e+",
        "1._2",
        ".1",
        "-1.2",
        "1__2.3",
        "1.2_",
        "1.2e3_",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    let alphabet = [
        '"', '\'', '\\', '#', 'r', 'u', '{', '}', '0', '1', '.', 'e', '+', '-', '_', '\n', '\r',
        '\t', '雪', '🦀',
    ];
    let mut seed = 0x72656d6c6c697475u64;
    for _ in 0..12_000 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let length = (seed % 24) as usize;
        let mut value = String::new();
        for _ in 0..length {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            value.push(alphabet[(seed % alphabet.len() as u64) as usize]);
        }
        corpus.push(value);
    }
    let kinds = [
        StringLiteralKind::Escaped,
        StringLiteralKind::Raw { hashes: 0 },
        StringLiteralKind::Raw { hashes: 1 },
        StringLiteralKind::Raw { hashes: 2 },
        StringLiteralKind::Multiline { dedent: false },
        StringLiteralKind::Multiline { dedent: true },
    ];
    for input in corpus {
        for start in (0..=input.len()).filter(|start| input.is_char_boundary(*start)) {
            for kind in &kinds {
                assert_eq!(
                    parse_string_literal_at(&input, start, kind).map_err(current_error),
                    before::parse_string_literal_at(&input, start, kind).map_err(old_error),
                    "{input:?} at {start} {kind:?}"
                );
            }
            assert_eq!(
                parse_char_literal_at(&input, start).map_err(current_error),
                before::parse_char_literal_at(&input, start).map_err(old_error),
                "{input:?} at {start}"
            );
            assert_eq!(
                scan_float_end(&input, start),
                before::scan_float_end(&input, start),
                "{input:?} at {start}"
            );
        }
        assert_eq!(
            decode_escaped_literal_body(&input),
            before::decode_escaped_literal_body(&input)
        );
        assert_eq!(common_dedent(&input), before::common_dedent(&input));
    }
}

#[test]
fn digit_scanning_preserves_radix_and_underscore_boundaries() {
    for radix in 2..=36 {
        for byte in 0..=u8::MAX {
            assert_eq!(
                ascii_digit_for_radix(byte, radix),
                before::ascii_digit_for_radix(byte, radix)
            );
            let input = [byte, b'_', byte, b'_', b'_', byte];
            for start in 0..=input.len() + 1 {
                assert_eq!(
                    scan_ascii_digits(&input, start, radix),
                    before::scan_ascii_digits(&input, start, radix)
                );
            }
        }
    }
    assert_eq!(scan_ascii_digits(b"1_2__3", 0, 10), (3, 2));
    assert_eq!(scan_ascii_digits(b"_12", 0, 10), (0, 0));
}

#[test]
fn invalid_offsets_and_radices_keep_original_panic_boundary() {
    use std::panic::catch_unwind;
    for start in [1, 2, 4, usize::MAX] {
        let kind = StringLiteralKind::Escaped;
        assert!(catch_unwind(|| parse_string_literal_at("雪", start, &kind)).is_err());
        assert!(catch_unwind(|| before::parse_string_literal_at("雪", start, &kind)).is_err());
        assert!(catch_unwind(|| parse_char_literal_at("雪", start)).is_err());
        assert!(catch_unwind(|| before::parse_char_literal_at("雪", start)).is_err());
        assert_eq!(
            scan_float_end("雪", start),
            before::scan_float_end("雪", start)
        );
    }
    for radix in [0, 1, 37] {
        assert!(catch_unwind(|| ascii_digit_for_radix(b'1', radix)).is_err());
        assert!(catch_unwind(|| before::ascii_digit_for_radix(b'1', radix)).is_err());
    }
}

#[test]
fn unicode_rejection_priority_and_owned_results_are_preserved() {
    for (body, expected) in [
        ("\\", "completed escape"),
        ("\\u1", "Unicode escape with opening brace"),
        ("\\u{", "valid Unicode escape"),
        ("\\u{}", "non-empty Unicode escape"),
        ("\\u{1234567}", "valid Unicode escape"),
        ("\\u{d800}", "Unicode scalar value"),
        ("\\u{110000}", "Unicode scalar value"),
        ("\\q", "known escape"),
    ] {
        assert_eq!(decode_escaped_literal_body(body), Err(expected));
    }
    let input = String::from("前\"🦀\\u{41}\"後");
    let (mut owned, end) = parse_string_literal_at(&input, "前".len(), &StringLiteralKind::Escaped)
        .unwrap_or_else(|_| panic!("有効な文字列"));
    assert_eq!(end, input.len() - "後".len());
    drop(input);
    owned.push('!');
    assert_eq!(owned, "🦀A!");
    assert_eq!(
        parse_char_literal_at("'\\\n'", 0).map_err(current_error),
        Err((
            "parse.literal.char_newline",
            "single-line character literal",
            2
        ))
    );
}
