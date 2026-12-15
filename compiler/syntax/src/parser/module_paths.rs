//! Parses module path anchors, segments, and relative heads with a standalone grammar.

use super::{range_to_span, Ident, ModulePath, RelativeHead, Span, TokenKind};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

pub(super) fn build_module_path_segment<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src {
    choice((
        just(TokenKind::Identifier),
        just(TokenKind::UpperIdentifier),
        just(TokenKind::KeywordThen),
    ))
    .map_with_span(move |_, span: Range<usize>| {
        let slice = &source[span.start..span.end];
        Ident {
            name: slice.to_string(),
            span: range_to_span(span),
        }
    })
}

pub(super) fn build_module_path_root<'src, P>(
    module_path_segment: P,
) -> impl ChumskyParser<TokenKind, (ModulePath, Span), Error = Simple<TokenKind>> + Copy + 'src
where
    P: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    just(TokenKind::ColonColon)
        .then(
            module_path_segment
                .separated_by(just(TokenKind::Dot))
                .at_least(1),
        )
        .map(|(_, segments)| segments)
        .map_with_span(|segments, span: Range<usize>| {
            (ModulePath::Root { segments }, range_to_span(span))
        })
}

pub(super) fn build_module_path_super<'src>(
) -> impl ChumskyParser<TokenKind, (RelativeHead, Span), Error = Simple<TokenKind>> + Copy + 'src {
    just(TokenKind::KeywordSuper)
        .then(
            just(TokenKind::Dot)
                .ignore_then(just(TokenKind::KeywordSuper))
                .repeated(),
        )
        .map_with_span(|(_, supers), span: Range<usize>| {
            (
                RelativeHead::Super(1 + supers.len() as u32),
                range_to_span(span),
            )
        })
}

pub(super) fn build_module_path_self<'src>(
) -> impl ChumskyParser<TokenKind, (RelativeHead, Span), Error = Simple<TokenKind>> + Copy + 'src {
    just(TokenKind::KeywordSelf)
        .map_with_span(|_, span: Range<usize>| (RelativeHead::Self_, range_to_span(span)))
}

pub(super) fn build_module_path_head_ident<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src {
    choice((
        just(TokenKind::Identifier),
        just(TokenKind::UpperIdentifier),
    ))
    .map_with_span(move |_, span: Range<usize>| {
        let slice = &source[span.start..span.end];
        Ident {
            name: slice.to_string(),
            span: range_to_span(span),
        }
    })
}

pub(super) fn build_module_path_head<'src, P, Q, R>(
    module_path_self: P,
    module_path_super: Q,
    module_path_head_ident: R,
) -> impl ChumskyParser<TokenKind, (RelativeHead, Span), Error = Simple<TokenKind>> + Copy + 'src
where
    P: ChumskyParser<TokenKind, (RelativeHead, Span), Error = Simple<TokenKind>> + Copy + 'src,
    Q: ChumskyParser<TokenKind, (RelativeHead, Span), Error = Simple<TokenKind>> + Copy + 'src,
    R: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    choice((
        module_path_self,
        module_path_super,
        module_path_head_ident.map(|ident| (RelativeHead::PlainIdent(ident.clone()), ident.span)),
    ))
}

pub(super) fn build_module_path_relative<'src, P, Q>(
    module_path_head: P,
    module_path_segment: Q,
) -> impl ChumskyParser<TokenKind, (ModulePath, Span), Error = Simple<TokenKind>> + Copy + 'src
where
    P: ChumskyParser<TokenKind, (RelativeHead, Span), Error = Simple<TokenKind>> + Copy + 'src,
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    module_path_head
        .then(
            just(TokenKind::Dot)
                .ignore_then(module_path_segment)
                .repeated(),
        )
        .map_with_span(|((head, _), segments), span: Range<usize>| {
            (ModulePath::Relative { head, segments }, range_to_span(span))
        })
}

#[cfg(test)]
#[path = "module_paths_tests.rs"]
mod tests;
