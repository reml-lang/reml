//! Parses and decodes literal patterns, turning raw strings into regex patterns and preserving the escape rules for regular strings.

use super::scalar_literals::{parse_char_literal_value, parse_integer_magnitude};
use super::{
    range_to_span, CutParserExt, Literal, LiteralKind, Pattern, PatternKind, StringKind, TokenKind,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

fn decode_pattern_string(source: &str, span: Range<usize>) -> (String, StringKind) {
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

pub(super) fn build_bool_literal_pattern(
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

pub(super) fn build_int_literal_pattern<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src {
    just(TokenKind::Minus)
        .or_not()
        .then(just(TokenKind::IntLiteral).map_with_span(|_, span: Range<usize>| span))
        .try_map(|(minus, digits), span: Range<usize>| {
            let slice = &source[digits];
            let invalid = || {
                Simple::custom(
                    span.clone(),
                    "整数パターンがInt64最小値からUInt64最大値の範囲外です",
                )
            };
            let (magnitude, base) = parse_integer_magnitude(slice).ok_or_else(&invalid)?;
            let magnitude = i128::from(magnitude);
            let (value, raw) = if minus.is_some() {
                let value = -magnitude;
                if value < i128::from(i64::MIN) {
                    return Err(invalid());
                }
                (value, format!("-{slice}"))
            } else {
                (magnitude, slice.to_owned())
            };
            Ok(Pattern {
                span: range_to_span(span),
                kind: PatternKind::Literal(Literal {
                    value: LiteralKind::Int { value, raw, base },
                }),
            })
        })
}

pub(super) fn build_float_literal_pattern<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src {
    just(TokenKind::Minus)
        .or_not()
        .then(just(TokenKind::FloatLiteral).map_with_span(|_, span: Range<usize>| span))
        .map_with_span(|(minus, digits), span: Range<usize>| {
            let slice = &source[digits];
            Pattern {
                span: range_to_span(span),
                kind: PatternKind::Literal(Literal {
                    value: LiteralKind::Float {
                        raw: if minus.is_some() {
                            format!("-{slice}")
                        } else {
                            slice.to_owned()
                        },
                    },
                }),
            }
        })
}

pub(super) fn build_string_literal_pattern<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src {
    just(TokenKind::StringLiteral).map_with_span(move |_, span: Range<usize>| {
        let (value, string_kind) = decode_pattern_string(source, span.clone());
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

pub(super) fn build_char_literal_pattern<'src>(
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

pub(super) fn build_unit_literal_pattern(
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

#[cfg(test)]
#[path = "pattern_literals_tests.rs"]
mod tests;
