//! Recursive grammar for pattern forms, independent of the mutually recursive type and expression grammar.

use super::{
    delimited_with_cut, pattern_literals, range_to_span, span_union, CutParserExt, Ident, Pattern,
    PatternKind, PatternRecordField, SlicePatternItem, TokenKind,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

#[derive(Clone)]
enum RecordPatternEntry {
    Field(PatternRecordField),
    Rest,
}

/// Keeps the separators of a written constructor path for compatibility diagnostics.
pub(super) fn build_constructor_name<'src, H, T>(
    head: H,
    tail: T,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src
where
    H: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    T: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    let separator = choice((
        just(TokenKind::Dot).to("."),
        just(TokenKind::ColonColon).to("::"),
    ));
    head.then(separator.then(tail).repeated())
        .map(|(mut name, segments)| {
            for (separator, segment) in segments {
                name.name.push_str(separator);
                name.name.push_str(&segment.name);
                name.span = span_union(name.span, segment.span);
            }
            name
        })
}

pub(super) fn build_pattern<'src, I, Q>(
    source: &'src str,
    ident: I,
    qualified_ident: Q,
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    recursive(|pat| {
        let literal_pattern = build_literal_pattern(source);

        let parenthesized_pattern = build_parenthesized_pattern(&pat);

        let slice_pattern = build_slice_pattern(ident, &pat);

        let wildcard_pattern = build_wildcard_pattern();

        let active_pattern = build_active_pattern(ident, &pat);

        let record_pattern = build_record_pattern(ident, &pat);
        let variant_name =
            super::name_paths::build_contextual_variant(ident).or(qualified_ident);
        let variant_payload = build_tuple_payload(&pat)
            .or(record_pattern.clone().map(|payload| vec![payload]));
        let name_pattern = build_name_pattern(variant_name, variant_payload);

        let base_pattern = choice((
            active_pattern,
            parenthesized_pattern,
            record_pattern,
            slice_pattern,
            name_pattern,
            literal_pattern,
            wildcard_pattern,
        ))
        .boxed();

        let alternative = recursive(|alternative| {
            let binding = build_binding_pattern(ident, &alternative, base_pattern);
            build_range_pattern(binding)
        });
        alternative
            .clone()
            .separated_by(just(TokenKind::Bar))
            .at_least(1)
            .map_with_span(|variants, span: Range<usize>| make_or_pattern(variants, span))
    })
}

fn build_literal_pattern<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src {
    let bool_literal_pattern = pattern_literals::build_bool_literal_pattern();

    let int_literal_pattern = pattern_literals::build_int_literal_pattern(source);

    let float_literal_pattern = pattern_literals::build_float_literal_pattern(source);

    let string_literal_pattern = pattern_literals::build_string_literal_pattern(source);

    let char_literal_pattern = pattern_literals::build_char_literal_pattern(source);

    let unit_literal_pattern = pattern_literals::build_unit_literal_pattern();

    choice((
        bool_literal_pattern,
        int_literal_pattern,
        float_literal_pattern,
        string_literal_pattern,
        char_literal_pattern,
        unit_literal_pattern,
    ))
}

fn build_parenthesized_pattern<'src, P>(
    pat: &P,
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(
        TokenKind::LParen,
        pat.clone().then(
            just(TokenKind::Comma)
                .ignore_then(
                    pat.clone()
                        .cut()
                        .separated_by(just(TokenKind::Comma))
                        .at_least(1)
                        .allow_trailing(),
                )
                .or_not(),
        ),
        TokenKind::RParen,
    )
    .map_with_span(|(first, tail), span: Range<usize>| Pattern {
        span: range_to_span(span),
        kind: match tail {
            Some(tail) => PatternKind::Tuple {
                elements: std::iter::once(first).chain(tail).collect(),
            },
            None => first.kind,
        },
    })
}

fn build_slice_pattern<'src, I, P>(
    ident: I,
    pat: &P,
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
{
    let slice_rest = just(TokenKind::DotDot)
        .ignore_then(ident.or_not())
        .map(|ident| SlicePatternItem::Rest { ident });
    let slice_element = slice_rest.or(pat.clone().map(SlicePatternItem::Element));

    delimited_with_cut(
        TokenKind::LBracket,
        slice_element
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RBracket,
    )
    .map_with_span(|elements, span: Range<usize>| Pattern {
        span: range_to_span(span),
        kind: PatternKind::Slice { elements },
    })
}

fn build_tuple_payload<'src, P>(
    pat: &P,
) -> impl ChumskyParser<TokenKind, Vec<Pattern>, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(
        TokenKind::LParen,
        pat.clone()
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RParen,
    )
}

fn build_name_pattern<'src, Q, P>(
    qualified_ident: Q,
    payload: P,
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src
where
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + 'src,
    P: ChumskyParser<TokenKind, Vec<Pattern>, Error = Simple<TokenKind>> + Clone + 'src,
{
    qualified_ident
        .then(payload.or_not())
        .map(|(mut name, args)| {
            let qualified = name.name.contains('.') || name.name.contains("::");
            if !qualified && args.is_none() {
                return Pattern {
                    span: name.span,
                    kind: PatternKind::Var(name),
                };
            }
            let source_spelling = if name.name.contains('.') {
                let normalized = name.name.replace('.', "::");
                Some(std::mem::replace(&mut name.name, normalized))
            } else {
                None
            };
            Pattern {
                span: name.span,
                kind: PatternKind::Constructor {
                    name,
                    args: args.unwrap_or_default(),
                    source_spelling,
                },
            }
        })
}

fn build_wildcard_pattern<'src>(
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src {
    just(TokenKind::Underscore).map_with_span(|_, span: Range<usize>| Pattern {
        span: range_to_span(span),
        kind: PatternKind::Wildcard,
    })
}

fn build_active_pattern<'src, I, P>(
    ident: I,
    pat: &P,
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
{
    let active_pattern_suffix = just(TokenKind::Bar).ignore_then(
        just(TokenKind::Underscore)
            .ignore_then(just(TokenKind::Bar))
            .to(true)
            .or_not()
            .map(|is_partial| is_partial.unwrap_or(false)),
    );

    let active_pattern_head = just(TokenKind::LParen)
        .ignore_then(just(TokenKind::Bar))
        .ignore_then(ident)
        .then(active_pattern_suffix)
        .then_ignore(just(TokenKind::RParen).cut());

    active_pattern_head
        .then(pat.clone().or_not())
        .map_with_span(
            |((name, is_partial), argument), span: Range<usize>| Pattern {
                span: range_to_span(span),
                kind: PatternKind::ActivePattern {
                    name,
                    is_partial,
                    argument: argument.map(Box::new),
                },
            },
        )
}

fn build_record_pattern<'src, I, P>(
    ident: I,
    pat: &P,
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
{
    let record_field_alias = ident.map(|field_ident| PatternRecordField {
        key: field_ident,
        value: None,
    });

    let record_field_with_pattern = ident.then(
        just(TokenKind::Colon)
            .ignore_then(pat.clone().cut())
            .map(Box::new)
            .or_not(),
    );

    let record_field = record_field_with_pattern
        .map(|(key, value)| PatternRecordField { key, value })
        .or(record_field_alias);

    delimited_with_cut(
        TokenKind::LBrace,
        record_field
            .map(RecordPatternEntry::Field)
            .or(just(TokenKind::DotDot).map(|_| RecordPatternEntry::Rest))
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RBrace,
    )
    .map_with_span(|entries, span: Range<usize>| make_record_pattern(entries, span))
}

fn build_binding_pattern<'src, I, P, B>(
    ident: I,
    alternative: &P,
    base_pattern: B,
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
{
    let base_pattern_for_as = base_pattern.clone();
    let base_pattern_for_choice = base_pattern.clone();
    choice((
        ident
            .then_ignore(just(TokenKind::At))
            .then(alternative.clone())
            .map_with_span(|(name, pattern), span: Range<usize>| Pattern {
                span: range_to_span(span),
                kind: PatternKind::Binding {
                    name,
                    pattern: Box::new(pattern),
                    via_at: true,
                },
            }),
        base_pattern_for_as
            .then(just(TokenKind::KeywordAs).ignore_then(ident))
            .map_with_span(|(pattern, name), span: Range<usize>| Pattern {
                span: range_to_span(span),
                kind: PatternKind::Binding {
                    name,
                    pattern: Box::new(pattern),
                    via_at: false,
                },
            }),
        base_pattern_for_choice,
    ))
}

fn build_range_pattern<'src, B>(
    binding_pattern: B,
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src
where
    B: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
{
    let range_with_start = binding_pattern
        .clone()
        .then(
            just(TokenKind::DotDot)
                .then(just(TokenKind::Assign).or_not())
                .then(binding_pattern.clone().or_not()),
        )
        .map_with_span(
            |(start, ((_, inclusive_opt), end)), span: Range<usize>| Pattern {
                span: range_to_span(span),
                kind: PatternKind::Range {
                    start: Some(Box::new(start)),
                    end: end.map(Box::new),
                    inclusive: inclusive_opt.is_some(),
                },
            },
        );

    let range_without_start = just(TokenKind::DotDot)
        .then(just(TokenKind::Assign).or_not())
        .then(binding_pattern.clone().or_not())
        .map_with_span(|((_, inclusive_opt), end), span: Range<usize>| Pattern {
            span: range_to_span(span),
            kind: PatternKind::Range {
                start: None,
                end: end.map(Box::new),
                inclusive: inclusive_opt.is_some(),
            },
        });

    choice((range_with_start, range_without_start, binding_pattern))
}

fn make_record_pattern(entries: Vec<RecordPatternEntry>, span: Range<usize>) -> Pattern {
    let mut fields = Vec::new();
    let mut has_rest = false;
    for entry in entries {
        match entry {
            RecordPatternEntry::Field(field) => fields.push(field),
            RecordPatternEntry::Rest => has_rest = true,
        }
    }
    Pattern {
        span: range_to_span(span),
        kind: PatternKind::Record { fields, has_rest },
    }
}

fn make_or_pattern(mut variants: Vec<Pattern>, span: Range<usize>) -> Pattern {
    if variants.len() == 1 {
        variants.pop().unwrap()
    } else {
        Pattern {
            span: range_to_span(span),
            kind: PatternKind::Or { variants },
        }
    }
}

pub(super) fn build_variable_pattern<'src, I>(
    ident: I,
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Copy + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    ident.map(|ident| Pattern {
        span: ident.span,
        kind: PatternKind::Var(ident),
    })
}

/// This recursive parser excludes or-patterns so the bar can delimit lambda parameters.
pub(super) fn build_lambda_parameter_pattern<'src, I>(
    ident: I,
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    recursive(|pat| {
        let wildcard_pattern = build_wildcard_pattern();

        let var_pattern = build_variable_pattern(ident);

        let tuple_pattern = delimited_with_cut(
            TokenKind::LParen,
            pat.clone()
                .cut()
                .separated_by(just(TokenKind::Comma))
                .at_least(2)
                .allow_trailing(),
            TokenKind::RParen,
        )
        .map_with_span(|elements, span: Range<usize>| Pattern {
            span: range_to_span(span),
            kind: PatternKind::Tuple { elements },
        });

        choice((tuple_pattern, var_pattern, wildcard_pattern))
    })
}

#[cfg(test)]
#[path = "pattern_grammar_tests.rs"]
mod tests;
