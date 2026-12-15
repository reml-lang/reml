//! Parses qualified and effect names with a standalone grammar, preserving separators and spans.

use super::{range_to_span, span_union, Ident, QualifiedName, TokenKind};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

pub(super) fn merge_qualified_ident(first: Ident, rest: Vec<Ident>) -> Ident {
    rest.into_iter().fold(first, |mut acc, segment| {
        acc.name.push_str("::");
        acc.name.push_str(&segment.name);
        acc.span = span_union(acc.span, segment.span);
        acc
    })
}

pub(super) fn build_contextual_variant<'src, I>(
    ident: I,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    just(TokenKind::Dot)
        .ignore_then(ident)
        .map_with_span(|mut ident, span: Range<usize>| {
            ident.name.insert(0, '.');
            ident.span = range_to_span(span);
            ident
        })
}

pub(super) fn merge_dotted_ident(first: Ident, rest: Vec<Ident>) -> Ident {
    rest.into_iter().fold(first, |mut acc, segment| {
        acc.name.push('.');
        acc.name.push_str(&segment.name);
        acc.span = span_union(acc.span, segment.span);
        acc
    })
}

pub(super) fn build_qualified_ident<'src, P, Q, R>(
    ident: P,
    separator: Q,
    qualified_tail_ident: R,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src
where
    P: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    Q: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Copy + 'src,
    R: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    ident
        .then(separator.ignore_then(qualified_tail_ident).repeated())
        .map(|(first, rest)| merge_qualified_ident(first, rest))
}

pub(super) fn build_effect_ident<'src, P, Q>(
    effect_segment: P,
    separator: Q,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src
where
    P: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    Q: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Copy + 'src,
{
    effect_segment
        .then(separator.ignore_then(effect_segment).repeated())
        .map(|(first, rest)| merge_qualified_ident(first, rest))
}

pub(super) fn build_qualified_name<'src, P, Q, R>(
    ident: P,
    separator: Q,
    qualified_tail_ident: R,
) -> impl ChumskyParser<TokenKind, QualifiedName, Error = Simple<TokenKind>> + Copy + 'src
where
    P: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    Q: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Copy + 'src,
    R: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    ident
        .then(separator.ignore_then(qualified_tail_ident).repeated())
        .map_with_span(|(first, rest), span: Range<usize>| {
            let mut segments = Vec::with_capacity(1 + rest.len());
            segments.push(first);
            segments.extend(rest);
            QualifiedName {
                segments,
                span: range_to_span(span),
            }
        })
}

pub(super) fn build_dotted_ident<'src, P, Q>(
    ident: P,
    qualified_tail_ident: Q,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src
where
    P: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    ident
        .then(
            just(TokenKind::Dot)
                .ignore_then(qualified_tail_ident)
                .repeated(),
        )
        .map(|(first, rest)| merge_dotted_ident(first, rest))
}

#[cfg(test)]
#[path = "name_paths_tests.rs"]
mod tests;
