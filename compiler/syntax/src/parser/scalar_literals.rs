//! Builds scalar literal expressions and decodes values from borrowed source text.

use super::{
    range_to_span, CutParserExt, Expr, FixityKind, IntBase, Literal, LiteralKind, StringKind,
    TokenKind,
};
use crate::parser::parse_error::Simple;
use chumsky::{prelude::*, Parser as ChumskyParser};
use std::ops::Range;

pub(super) fn decode_unicode_escape(hex: &str) -> Option<char> {
    if !(1..=6).contains(&hex.len()) || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
}

fn unescape_string_literal(value: &str) -> String {
    unescape_string(value, |_| {}, |_, _| {})
}

fn unescape_string(
    value: &str,
    mut brace: impl FnMut(usize),
    mut boundary: impl FnMut(usize, usize),
) -> String {
    let mut out = String::new();
    let mut chars = value.char_indices().peekable();
    while let Some((_, ch)) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        let Some((_, escaped)) = chars.next() else {
            out.push('\\');
            break;
        };
        append_escape(escaped, &mut chars, &mut out, &mut brace);
        boundary(
            out.len(),
            chars.peek().map_or(value.len(), |&(offset, _)| offset),
        );
    }
    out
}

fn append_escape(
    escaped: char,
    chars: &mut std::iter::Peekable<std::str::CharIndices<'_>>,
    out: &mut String,
    brace: &mut impl FnMut(usize),
) {
    match escaped {
        'n' => out.push('\n'),
        'r' => out.push('\r'),
        't' => out.push('\t'),
        '0' => out.push('\0'),
        '\\' => out.push('\\'),
        '"' => out.push('"'),
        'u' => append_unicode_escape(chars, out, brace),
        other => {
            out.push('\\');
            out.push(other);
        }
    }
}

fn append_unicode_escape(
    chars: &mut std::iter::Peekable<std::str::CharIndices<'_>>,
    out: &mut String,
    brace: &mut impl FnMut(usize),
) {
    if chars.peek().is_some_and(|&(_, ch)| ch == '{') {
        chars.next();
        let mut hex = String::new();
        while let Some(&(_, next)) = chars.peek() {
            if next == '}' {
                chars.next();
                let decoded = decode_unicode_escape(&hex).unwrap_or(char::REPLACEMENT_CHARACTER);
                if matches!(decoded, '{' | '}') {
                    brace(out.len());
                }
                out.push(decoded);
                return;
            }
            hex.push(next);
            chars.next();
        }
        if let Some(ch) = decode_unicode_escape(&hex) {
            out.push(ch);
            return;
        }
        out.push_str("\\u{");
        out.push_str(&hex);
        out.push('}');
    } else {
        out.push('\\');
        out.push('u');
    }
}

pub(super) struct StringSourceOffsets {
    pub(super) boundaries: Vec<(usize, usize)>,
    pub(super) literal_braces: Vec<usize>,
}

impl StringSourceOffsets {
    pub(super) fn offset(&self, decoded: usize) -> usize {
        let index = self.boundaries.partition_point(|&(end, _)| end <= decoded) - 1;
        let (boundary, source) = self.boundaries[index];
        source + decoded - boundary
    }
}

pub(super) fn string_source_offsets(
    lexeme: &str,
    decoded: &str,
    kind: &StringKind,
) -> Option<StringSourceOffsets> {
    let delimiter = match kind {
        StringKind::Normal if lexeme.starts_with("\\\"") => "\\\"",
        StringKind::Normal => "\"",
        StringKind::Multiline => "\"\"\"",
        StringKind::Raw | StringKind::C => return None,
    };
    let body = lexeme.strip_prefix(delimiter)?.strip_suffix(delimiter)?;
    let prefix = delimiter.len();
    let mut boundaries = vec![(0, prefix)];
    let mut literal_braces = Vec::new();
    if matches!(kind, StringKind::Normal) && body.contains('\\') {
        let value = unescape_string(
            body,
            |offset| literal_braces.push(offset),
            |end, source_end| boundaries.push((end, source_end + prefix)),
        );
        if value != decoded {
            return None;
        }
    } else if body != decoded {
        return None;
    }
    Some(StringSourceOffsets {
        boundaries,
        literal_braces,
    })
}

/// Maps offsets in the value of a string literal to offsets in the literal.
///
/// Reads the literal the same way as `parse_string_literal_value`.
pub(super) fn string_value_offsets(lexeme: &str) -> StringSourceOffsets {
    let start = if let Some(body) = raw_string_body(lexeme) {
        lexeme
            .find('"')
            .map_or(0, |quote| quote + 1)
            .min(lexeme.len() - body.len())
    } else if lexeme.starts_with("\"\"\"") && lexeme.ends_with("\"\"\"") && lexeme.len() >= 6 {
        3
    } else {
        let prefix = if lexeme.starts_with("\\\"") { 2 } else { 1 };
        let body = lexeme
            .get(prefix..lexeme.len().saturating_sub(prefix))
            .unwrap_or_default();
        let mut boundaries = vec![(0, prefix)];
        unescape_string(
            body,
            |_| {},
            |end, source_end| boundaries.push((end, source_end + prefix)),
        );
        return StringSourceOffsets {
            boundaries,
            literal_braces: Vec::new(),
        };
    };
    StringSourceOffsets {
        boundaries: vec![(0, start)],
        literal_braces: Vec::new(),
    }
}

/// `r"..."` と `r#"..."#` の中身。生文字列でなければ `None`。
pub(super) fn raw_string_body(lexeme: &str) -> Option<&str> {
    let rest = lexeme.strip_prefix('r')?;
    let quoted = rest.trim_start_matches('#');
    let hashes = &rest[..rest.len() - quoted.len()];
    quoted
        .strip_prefix('"')?
        .strip_suffix(hashes)?
        .strip_suffix('"')
}

pub(super) fn parse_string_literal_value(source: &str, span: Range<usize>) -> String {
    let slice = &source[span.start..span.end];
    if let Some(body) = raw_string_body(slice) {
        return body.to_string();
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
    unescape_string_literal(value)
}
pub(super) fn parse_char_literal_value(source: &str, span: Range<usize>) -> String {
    let slice = &source[span.start..span.end];
    let mut value = if slice.starts_with('\'') && slice.ends_with('\'') && slice.len() >= 2 {
        slice[1..slice.len() - 1].to_string()
    } else {
        slice.to_string()
    };
    if let Some(escaped) = value.strip_prefix('\\') {
        if let Some(ch) = escaped
            .strip_prefix("u{")
            .and_then(|rest| rest.strip_suffix('}'))
            .and_then(decode_unicode_escape)
        {
            return ch.to_string();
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
pub(super) fn parse_integer_literal(raw: &str) -> Option<(i64, IntBase)> {
    let normalized = raw.replace('_', "");
    let (digits, radix, base) = integer_parts(&normalized);
    i64::from_str_radix(digits, radix)
        .ok()
        .map(|value| (value, base))
}

pub(super) fn parse_integer_magnitude(raw: &str) -> Option<(u64, IntBase)> {
    let normalized = raw.replace('_', "");
    let (digits, radix, base) = integer_parts(&normalized);
    u64::from_str_radix(digits, radix)
        .ok()
        .map(|value| (value, base))
}

fn integer_parts(normalized: &str) -> (&str, u32, IntBase) {
    if normalized.starts_with("0b") || normalized.starts_with("0B") {
        (&normalized[2..], 2, IntBase::Base2)
    } else if normalized.starts_with("0o") || normalized.starts_with("0O") {
        (&normalized[2..], 8, IntBase::Base8)
    } else if normalized.starts_with("0x") || normalized.starts_with("0X") {
        (&normalized[2..], 16, IntBase::Base16)
    } else {
        (normalized, 10, IntBase::Base10)
    }
}

pub(super) fn build_int_literal<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    just(TokenKind::IntLiteral).try_map(move |_, span: Range<usize>| {
        let slice = &source[span.start..span.end];
        let (value, base) = parse_integer_magnitude(slice)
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

pub(super) fn build_bool_literal(
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone {
    choice((
        just(TokenKind::KeywordTrue)
            .map_with_span(move |_, span: Range<usize>| Expr::bool(true, range_to_span(span))),
        just(TokenKind::KeywordFalse)
            .map_with_span(move |_, span: Range<usize>| Expr::bool(false, range_to_span(span))),
    ))
}

pub(super) fn build_float_literal<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    just(TokenKind::FloatLiteral).map_with_span(move |_, span: Range<usize>| {
        let slice = &source[span.start..span.end];
        Expr::float(slice.to_string(), range_to_span(span))
    })
}

pub(super) fn build_string_literal<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    just(TokenKind::StringLiteral).map_with_span(move |_, span: Range<usize>| {
        let slice = &source[span.start..span.end];
        let string_kind = if raw_string_body(slice).is_some() {
            StringKind::Raw
        } else if slice.starts_with("\"\"\"") {
            StringKind::Multiline
        } else {
            StringKind::Normal
        };
        Expr::literal(
            Literal {
                value: LiteralKind::String {
                    value: parse_string_literal_value(source, span.clone()),
                    string_kind,
                },
            },
            range_to_span(span),
        )
    })
}

pub(super) fn build_c_string_literal<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let prefix = just(TokenKind::Identifier).try_map(move |_, span: Range<usize>| {
        (&source[span.clone()] == "c")
            .then_some(span.clone())
            .ok_or_else(|| Simple::custom(span, "C 文字列の接頭辞は c です"))
    });
    prefix.then(just(TokenKind::StringLiteral).map_with_span(|_, span: Range<usize>| span))
        .try_map(move |(prefix, literal), span: Range<usize>| {
            let lexeme = &source[literal.clone()];
            if prefix.end != literal.start || !lexeme.starts_with('"') || lexeme.starts_with("\"\"\"") {
                return Err(Simple::custom(span, "C 文字列は c に続けて二重引用符で記述してください"));
            }
            let value = parse_string_literal_value(source, literal.clone());
            Ok(Expr::literal(
                Literal { value: LiteralKind::String { value, string_kind: StringKind::C } },
                range_to_span(span),
            ))
        })
}

pub(super) fn build_char_literal<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    just(TokenKind::CharLiteral).map_with_span(move |_, span: Range<usize>| {
        Expr::literal(
            Literal {
                value: LiteralKind::Char {
                    value: parse_char_literal_value(source, span.clone()),
                },
            },
            range_to_span(span),
        )
    })
}

pub(super) fn build_fixity_literal(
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

pub(super) fn build_unit_literal(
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

#[cfg(test)]
#[path = "scalar_literals_tests.rs"]
mod tests;
