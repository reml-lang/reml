use super::super::scalar_literals::parse_integer_literal;
use super::*;
use chumsky::stream::Stream;

fn before_decode_pattern_string(source: &str, span: Range<usize>) -> (String, StringKind) {
    let slice = &source[span.start..span.end];
    if slice.starts_with("r\"") && slice.ends_with('"') && slice.len() >= 3 {
        (slice[2..slice.len() - 1].to_string(), StringKind::Raw)
    } else if slice.starts_with("\"\"\"") && slice.ends_with("\"\"\"") && slice.len() >= 6 {
        (slice[3..slice.len() - 3].to_string(), StringKind::Multiline)
    } else if slice.starts_with('"') && slice.ends_with('"') && slice.len() >= 2 {
        (
            slice[1..slice.len() - 1].replace("\\\"", "\""),
            StringKind::Normal,
        )
    } else {
        (slice.replace("\\\"", "\""), StringKind::Normal)
    }
}

fn before_build_bool_literal_pattern(
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone {
    choice((
        just(TokenKind::KeywordTrue).map_with_span(|_, span: Range<usize>| Pattern {
            span: range_to_span(span),
            kind: PatternKind::Literal(Literal {
                value: LiteralKind::Bool { value: true },
            }),
        }),
        just(TokenKind::KeywordFalse).map_with_span(|_, span: Range<usize>| Pattern {
            span: range_to_span(span),
            kind: PatternKind::Literal(Literal {
                value: LiteralKind::Bool { value: false },
            }),
        }),
    ))
}

fn before_build_int_literal_pattern<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src {
    just(TokenKind::IntLiteral).try_map(|_, span: Range<usize>| {
        let slice = &source[span.start..span.end];
        let (value, base) = parse_integer_literal(slice)
            .ok_or_else(|| Simple::custom(span.clone(), "整数リテラルがi64範囲外です"))?;
        Ok(Pattern {
            span: range_to_span(span),
            kind: PatternKind::Literal(Literal {
                value: LiteralKind::Int {
                    value: i128::from(value),
                    raw: slice.to_string(),
                    base,
                },
            }),
        })
    })
}

fn before_build_float_literal_pattern<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src {
    just(TokenKind::FloatLiteral).map_with_span(|_, span: Range<usize>| {
        let slice = &source[span.start..span.end];
        Pattern {
            span: range_to_span(span),
            kind: PatternKind::Literal(Literal {
                value: LiteralKind::Float {
                    raw: slice.to_string(),
                },
            }),
        }
    })
}

fn before_build_string_literal_pattern<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src {
    just(TokenKind::StringLiteral).map_with_span(move |_, span: Range<usize>| {
        let (value, string_kind) = before_decode_pattern_string(source, span.clone());
        let span = range_to_span(span);
        let kind = if matches!(string_kind, StringKind::Raw) {
            PatternKind::Regex {
                pattern: value.clone(),
                string_kind: string_kind.clone(),
            }
        } else {
            PatternKind::Literal(Literal {
                value: LiteralKind::String {
                    value: value.clone(),
                    string_kind: string_kind.clone(),
                },
            })
        };
        Pattern { span, kind }
    })
}

fn before_build_char_literal_pattern<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src {
    just(TokenKind::CharLiteral).map_with_span(move |_, span: Range<usize>| Pattern {
        span: range_to_span(span.clone()),
        kind: PatternKind::Literal(Literal {
            value: LiteralKind::Char {
                value: parse_char_literal_value(source, span),
            },
        }),
    })
}

fn before_build_unit_literal_pattern(
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone {
    just(TokenKind::LParen)
        .ignore_then(just(TokenKind::RParen).cut())
        .map_with_span(|_, span: Range<usize>| Pattern {
            span: range_to_span(span),
            kind: PatternKind::Literal(Literal {
                value: LiteralKind::Unit,
            }),
        })
}

type Outcome = (
    bool,
    serde_json::Value,
    Vec<(Range<usize>, String, Vec<String>, Option<TokenKind>)>,
);
fn outcome<P>(parser: P, input: &str, tokens: &[(TokenKind, Range<usize>)]) -> Outcome
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>>,
{
    let (ast, errors) = parser.parse_recovery(Stream::from_iter(
        input.len()..input.len(),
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
    (ast.is_some(), serde_json::to_value(ast).unwrap(), errors)
}
#[test]
fn literal_patterns_preserve_regex_conversion_escape_rules_and_error_spans() {
    let tags = [
        TokenKind::Identifier,
        TokenKind::UpperIdentifier,
        TokenKind::IntLiteral,
        TokenKind::FloatLiteral,
        TokenKind::StringLiteral,
        TokenKind::CharLiteral,
        TokenKind::KeywordTrue,
        TokenKind::KeywordFalse,
        TokenKind::LParen,
        TokenKind::RParen,
        TokenKind::Unknown,
    ];
    for word in [
        "",
        "あ",
        "0",
        "0xFF_FF",
        "9223372036854775807",
        "9223372036854775808",
        "0b2",
        "0x",
        "1.25e-2",
        "'あ'",
        "'\\u{1F600}'",
        "'\\n'",
        "\"a\\nあ\"",
        "r\"{a}\\n\"",
        "\"\"\"a\nb\"\"\"",
        "\\\"x\\\"",
    ] {
        let input = format!("あ{word}尾");
        let range = 3..3 + word.len();
        for tag in tags {
            let tokens = [(tag, range.clone())];
            macro_rules! compare{($name:ident,$before:ident$(,$arg:expr)*)=>{assert_eq!(outcome($name($($arg),*),&input,&tokens),outcome($before($($arg),*),&input,&tokens),"{} {tag:?} {word:?}",stringify!($name));};}
            compare!(
                build_bool_literal_pattern,
                before_build_bool_literal_pattern
            );
            let int = outcome(build_int_literal_pattern(&input), &input, &tokens);
            let int_before = outcome(before_build_int_literal_pattern(&input), &input, &tokens);
            if int_before.0 {
                assert_eq!(int, int_before);
            } else {
                assert_eq!(
                    int.0,
                    tag == TokenKind::IntLiteral && word == "9223372036854775808"
                );
            }
            if tag == TokenKind::FloatLiteral {
                compare!(
                    build_float_literal_pattern,
                    before_build_float_literal_pattern,
                    &input
                );
            } else {
                assert!(!outcome(build_float_literal_pattern(&input), &input, &tokens).0);
            }
            compare!(
                build_string_literal_pattern,
                before_build_string_literal_pattern,
                &input
            );
            compare!(
                build_char_literal_pattern,
                before_build_char_literal_pattern,
                &input
            );
            compare!(
                build_unit_literal_pattern,
                before_build_unit_literal_pattern
            );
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
            outcome(build_unit_literal_pattern(), "()x", &tokens),
            outcome(before_build_unit_literal_pattern(), "()x", &tokens)
        );
    }
}
#[test]
fn pattern_string_decoder_preserves_pattern_specific_quoting_rules() {
    let alphabet = ['a', 'あ', '\\', 'n', '"', '{', '}'];
    for a in alphabet {
        for b in alphabet {
            for c in alphabet {
                let value: String = [a, b, c].into_iter().collect();
                for literal in [
                    value.clone(),
                    format!("\"{value}\""),
                    format!("r\"{value}\""),
                    format!("\"\"\"{value}\"\"\""),
                ] {
                    assert_eq!(
                        serde_json::to_value(decode_pattern_string(&literal, 0..literal.len()))
                            .unwrap(),
                        serde_json::to_value(before_decode_pattern_string(
                            &literal,
                            0..literal.len()
                        ))
                        .unwrap()
                    );
                }
            }
        }
    }
    let normal = "\"a\\n\"";
    assert_eq!(decode_pattern_string(normal, 0..normal.len()).0, "a\\n");
    assert_eq!(
        super::super::scalar_literals::parse_string_literal_value(normal, 0..normal.len()),
        "a\n"
    );
    let raw = "r\"{a}\\n\"";
    let tokens = [(TokenKind::StringLiteral, 0..raw.len())];
    let (ast, errors) = build_string_literal_pattern(raw)
        .parse_recovery(Stream::from_iter(raw.len()..raw.len(), tokens.into_iter()));
    assert!(errors.is_empty());
    assert!(matches!(ast.unwrap().kind, PatternKind::Regex { .. }));
}
