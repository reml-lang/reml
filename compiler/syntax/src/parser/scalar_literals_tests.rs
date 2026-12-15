use super::*;
use chumsky::stream::Stream;

fn before_unescape_string_literal(value: &str) -> String {
    let mut out = String::new();
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        let Some(escaped) = chars.next() else {
            out.push('\\');
            break;
        };
        match escaped {
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            '0' => out.push('\0'),
            '\\' => out.push('\\'),
            '"' => out.push('"'),
            'u' => {
                if chars.peek() == Some(&'{') {
                    chars.next();
                    let mut hex = String::new();
                    while let Some(&next) = chars.peek() {
                        if next == '}' {
                            chars.next();
                            break;
                        }
                        hex.push(next);
                        chars.next();
                    }
                    if !hex.is_empty() {
                        if let Ok(codepoint) = u32::from_str_radix(&hex, 16) {
                            if let Some(ch) = char::from_u32(codepoint) {
                                out.push(ch);
                                continue;
                            }
                        }
                    }
                    out.push_str("\\u{");
                    out.push_str(&hex);
                    out.push('}');
                } else {
                    out.push('\\');
                    out.push('u');
                }
            }
            other => {
                out.push('\\');
                out.push(other);
            }
        }
    }
    out
}

fn before_parse_string_literal_value(source: &str, span: Range<usize>) -> String {
    let slice = &source[span.start..span.end];
    if slice.starts_with("r\"") && slice.ends_with('"') && slice.len() >= 3 {
        return slice[2..slice.len() - 1].to_string();
    }
    if slice.starts_with("\"\"\"") && slice.ends_with("\"\"\"") && slice.len() >= 6 {
        return slice[3..slice.len() - 3].to_string();
    }
    let value = if slice.starts_with("\\\"") && slice.ends_with("\\\"") && slice.len() >= 4 {
        &slice[2..slice.len() - 2]
    } else if slice.starts_with('"') && slice.ends_with('"') && slice.len() >= 2 {
        &slice[1..slice.len() - 1]
    } else {
        slice
    };
    before_unescape_string_literal(value)
}

fn before_parse_char_literal_value(source: &str, span: Range<usize>) -> String {
    let slice = &source[span.start..span.end];
    let mut value = if slice.starts_with('\'') && slice.ends_with('\'') && slice.len() >= 2 {
        slice[1..slice.len() - 1].to_string()
    } else {
        slice.to_string()
    };
    if let Some(escaped) = value.strip_prefix('\\') {
        if let Some(hex) = escaped
            .strip_prefix("u{")
            .and_then(|rest| rest.strip_suffix('}'))
        {
            if let Ok(codepoint) = u32::from_str_radix(hex, 16) {
                if let Some(ch) = char::from_u32(codepoint) {
                    return ch.to_string();
                }
            }
        }
        value = match escaped {
            "n" => "\n".to_string(),
            "r" => "\r".to_string(),
            "t" => "\t".to_string(),
            "0" => "\0".to_string(),
            "\\" => "\\".to_string(),
            "'" => "'".to_string(),
            "\"" => "\"".to_string(),
            _ => value,
        };
    }
    value
}

fn before_parse_integer_literal(raw: &str) -> Option<(i64, IntBase)> {
    let normalized = raw.replace('_', "");
    let (digits, radix, base) = if normalized.starts_with("0b") || normalized.starts_with("0B") {
        (&normalized[2..], 2, IntBase::Base2)
    } else if normalized.starts_with("0o") || normalized.starts_with("0O") {
        (&normalized[2..], 8, IntBase::Base8)
    } else if normalized.starts_with("0x") || normalized.starts_with("0X") {
        (&normalized[2..], 16, IntBase::Base16)
    } else {
        (normalized.as_str(), 10, IntBase::Base10)
    };
    if digits.is_empty() {
        return None;
    }
    i64::from_str_radix(digits, radix)
        .ok()
        .map(|value| (value, base))
}

fn before_build_int_literal<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    just(TokenKind::IntLiteral).try_map(move |_, span: Range<usize>| {
        let slice = &source[span.start..span.end];
        let (value, base) = before_parse_integer_literal(slice)
            .ok_or_else(|| Simple::custom(span.clone(), "整数リテラルがUInt64の範囲外です"))?;
        Ok(Expr::literal(
            Literal {
                value: LiteralKind::Int {
                    value: i128::from(value),
                    raw: slice.to_string(),
                    base,
                },
            },
            range_to_span(span),
        ))
    })
}

fn before_build_bool_literal(
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone {
    choice((
        just(TokenKind::KeywordTrue)
            .map_with_span(move |_, span: Range<usize>| Expr::bool(true, range_to_span(span))),
        just(TokenKind::KeywordFalse)
            .map_with_span(move |_, span: Range<usize>| Expr::bool(false, range_to_span(span))),
    ))
}

fn before_build_float_literal<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    just(TokenKind::FloatLiteral).map_with_span(move |_, span: Range<usize>| {
        let slice = &source[span.start..span.end];
        Expr::float(slice.to_string(), range_to_span(span))
    })
}

fn before_build_string_literal<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    just(TokenKind::StringLiteral).map_with_span(move |_, span: Range<usize>| {
        let slice = &source[span.start..span.end];
        let string_kind = if slice.starts_with("r\"") {
            StringKind::Raw
        } else if slice.starts_with("\"\"\"") {
            StringKind::Multiline
        } else {
            StringKind::Normal
        };
        Expr::literal(
            Literal {
                value: LiteralKind::String {
                    value: before_parse_string_literal_value(source, span.clone()),
                    string_kind,
                },
            },
            range_to_span(span),
        )
    })
}

fn before_build_char_literal<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    just(TokenKind::CharLiteral).map_with_span(move |_, span: Range<usize>| {
        Expr::literal(
            Literal {
                value: LiteralKind::Char {
                    value: before_parse_char_literal_value(source, span.clone()),
                },
            },
            range_to_span(span),
        )
    })
}

fn before_build_fixity_literal(
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone {
    choice((
        just(TokenKind::FixityPrefix).to(FixityKind::Prefix),
        just(TokenKind::FixityPostfix).to(FixityKind::Postfix),
        just(TokenKind::FixityInfixLeft).to(FixityKind::InfixLeft),
        just(TokenKind::FixityInfixRight).to(FixityKind::InfixRight),
        just(TokenKind::FixityInfixNonassoc).to(FixityKind::InfixNonassoc),
        just(TokenKind::FixityTernary).to(FixityKind::Ternary),
    ))
    .map_with_span(|kind, span: Range<usize>| Expr::fixity(kind, range_to_span(span)))
}

fn before_build_unit_literal(
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone {
    just(TokenKind::LParen)
        .ignore_then(just(TokenKind::RParen).cut())
        .map_with_span(|_, span: Range<usize>| {
            Expr::literal(
                Literal {
                    value: LiteralKind::Unit,
                },
                range_to_span(span),
            )
        })
}

type ScalarOutcome = (
    serde_json::Value,
    Vec<(Range<usize>, String, Vec<String>, Option<TokenKind>)>,
);

fn outcome<P>(parser: P, source: &str, tokens: &[(TokenKind, Range<usize>)]) -> ScalarOutcome
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>>,
{
    let (ast, errors) = parser.parse_recovery(Stream::from_iter(
        source.len()..source.len(),
        tokens.iter().cloned(),
    ));
    let errors = errors
        .into_iter()
        .map(|error| {
            let mut expected: Vec<_> = error.expected().map(|token| format!("{token:?}")).collect();
            expected.sort();
            (
                error.span(),
                format!("{:?}", error.reason()),
                expected,
                error.found().copied(),
            )
        })
        .collect();
    (serde_json::to_value(ast).unwrap(), errors)
}

#[test]
fn scalar_literal_builders_preserve_legacy_choices_ast_and_error_spans() {
    let cases = [
        "",
        "0",
        "0xFF_FF",
        "9223372036854775807",
        "0b2",
        "0x",
        "1.25e-2",
        "あ",
        "'あ'",
        "'\\n'",
        "'\\u{1F600}'",
        "\"a\\nあ\"",
        "r\"{a}\\n\"",
        "\"\"\"a\nb\"\"\"",
        "\\\"x\\\"",
        "()",
    ];
    let tags = [
        TokenKind::Identifier,
        TokenKind::IntLiteral,
        TokenKind::FloatLiteral,
        TokenKind::StringLiteral,
        TokenKind::CharLiteral,
        TokenKind::KeywordTrue,
        TokenKind::KeywordFalse,
        TokenKind::LParen,
        TokenKind::RParen,
        TokenKind::FixityPrefix,
        TokenKind::FixityPostfix,
        TokenKind::FixityInfixLeft,
        TokenKind::FixityInfixRight,
        TokenKind::FixityInfixNonassoc,
        TokenKind::FixityTernary,
    ];
    for input in cases {
        for tag in tags {
            let tokens = [(tag, 0..input.len())];
            macro_rules! compare { ($name:ident, $before:ident $(, $arg:expr)*) => { assert_eq!(outcome($name($($arg),*), input, &tokens), outcome($before($($arg),*), input, &tokens), "{} {tag:?} {input:?}", stringify!($name)); }; }
            compare!(build_int_literal, before_build_int_literal, input);
            compare!(build_bool_literal, before_build_bool_literal);
            compare!(build_float_literal, before_build_float_literal, input);
            compare!(build_string_literal, before_build_string_literal, input);
            compare!(build_char_literal, before_build_char_literal, input);
            compare!(build_fixity_literal, before_build_fixity_literal);
            compare!(build_unit_literal, before_build_unit_literal);
        }
    }
    for tokens in [
        vec![],
        vec![(TokenKind::LParen, 0..1)],
        vec![(TokenKind::LParen, 0..1), (TokenKind::RParen, 1..2)],
        vec![(TokenKind::LParen, 0..1), (TokenKind::Identifier, 1..2)],
        vec![
            (TokenKind::LParen, 0..1),
            (TokenKind::RParen, 1..2),
            (TokenKind::Identifier, 2..3),
        ],
    ] {
        assert_eq!(
            outcome(build_unit_literal(), "()x", &tokens),
            outcome(before_build_unit_literal(), "()x", &tokens)
        );
    }
}

#[test]
fn integer_expression_preserves_values_through_u64_max() {
    for input in ["18446744073709551615", "0xffff_ffff_ffff_ffff"] {
        let (ast, errors) = outcome(
            build_int_literal(input),
            input,
            &[(TokenKind::IntLiteral, 0..input.len())],
        );
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            ast["kind"]["value"]["value"].as_u64(),
            Some(u64::MAX),
            "{ast}"
        );
    }
    let input = "18446744073709551616";
    let (_, errors) = outcome(
        build_int_literal(input),
        input,
        &[(TokenKind::IntLiteral, 0..input.len())],
    );
    assert!(!errors.is_empty());
}

#[test]
fn scalar_decoders_preserve_unicode_incomplete_escapes_and_radices() {
    let alphabet = ['a', 'あ', '\\', 'n', 'u', '{', '}', '0', 'F'];
    for a in alphabet {
        for b in alphabet {
            for c in alphabet {
                let input: String = [a, b, c].into_iter().collect();
                assert_eq!(
                    unescape_string_literal(&input),
                    before_unescape_string_literal(&input)
                );
                for wrapped in [
                    input.clone(),
                    format!("\"{input}\""),
                    format!("r\"{input}\""),
                    format!("\"\"\"{input}\"\"\""),
                    format!("'{input}'"),
                ] {
                    assert_eq!(
                        parse_string_literal_value(&wrapped, 0..wrapped.len()),
                        before_parse_string_literal_value(&wrapped, 0..wrapped.len())
                    );
                    assert_eq!(
                        parse_char_literal_value(&wrapped, 0..wrapped.len()),
                        before_parse_char_literal_value(&wrapped, 0..wrapped.len())
                    );
                }
            }
        }
    }
    for raw in [
        "",
        "0",
        "-1",
        "1_000",
        "0B10",
        "0O777",
        "0Xff",
        "0b2",
        "0x",
        "9223372036854775807",
        "9223372036854775808",
        "_0_",
        "あ",
        "\\u{1F600}",
        "\\u{",
    ] {
        assert_eq!(
            serde_json::to_value(parse_integer_literal(raw)).unwrap(),
            serde_json::to_value(before_parse_integer_literal(raw)).unwrap()
        );
        assert_eq!(
            unescape_string_literal(raw),
            before_unescape_string_literal(raw)
        );
    }

    for raw in ["\\u{}", "\\u{D800}", "\\u{110000}", "\\u{0000041}"] {
        assert_eq!(unescape_string_literal(raw), "\u{FFFD}");
    }
}
