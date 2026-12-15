//! Static grammar for identifier tokens that borrows source text and span information.

use super::{range_to_span, Ident, TokenKind};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

pub(super) fn build_ident<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src {
    let identifier = choice((
        just(TokenKind::Identifier),
        just(TokenKind::UpperIdentifier),
        just(TokenKind::KeywordSelf),
        just(TokenKind::KeywordMut),
        just(TokenKind::KeywordNew),
        just(TokenKind::KeywordTest),
        just(TokenKind::KeywordExpect),
        just(TokenKind::KeywordRequire),
    ))
    .map_with_span(move |_, span: Range<usize>| {
        let slice = &source[span.start..span.end];
        (slice.to_string(), range_to_span(span))
    });
    identifier.map(|(name, span)| Ident { name, span })
}

pub(super) fn build_lower_ident<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src {
    choice((
        just(TokenKind::Identifier),
        just(TokenKind::KeywordMut),
        just(TokenKind::KeywordSelf),
        just(TokenKind::KeywordTest),
        just(TokenKind::KeywordExpect),
        just(TokenKind::KeywordRequire),
    ))
    .map_with_span(move |_, span: Range<usize>| {
        let slice = &source[span.start..span.end];
        Ident {
            name: slice.to_string(),
            span: range_to_span(span),
        }
    })
}

pub(super) fn build_upper_ident<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src {
    just(TokenKind::UpperIdentifier).map_with_span(move |_, span: Range<usize>| {
        let slice = &source[span.start..span.end];
        Ident {
            name: slice.to_string(),
            span: range_to_span(span),
        }
    })
}

pub(super) fn build_context_keyword<'src, P>(
    lower_ident: P,
    keyword: &'static str,
    token: TokenKind,
) -> impl ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Copy + 'src
where
    P: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    choice((
        just(token).to(()),
        lower_ident.try_map(move |ident, span| {
            if ident.name == keyword {
                Ok(())
            } else {
                Err(Simple::expected_input_found(span, Vec::new(), None))
            }
        }),
    ))
}

pub(super) fn build_thread_operation_keyword_ident(
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy {
    choice((
        just(TokenKind::KeywordSpawn).map_with_span(move |_, span: Range<usize>| Ident {
            name: "spawn".into(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordYield).map_with_span(move |_, span: Range<usize>| Ident {
            name: "yield".into(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordJoin).map_with_span(move |_, span: Range<usize>| Ident {
            name: "join".into(),
            span: range_to_span(span),
        }),
    ))
}

pub(super) fn build_effect_segment<'src, P>(
    source: &'src str,
    ident: P,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src
where
    P: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    choice((
        ident,
        build_thread_operation_keyword_ident(),
        just(TokenKind::KeywordAwait).map_with_span(move |_, span: Range<usize>| {
            let slice = &source[span.start..span.end];
            Ident {
                name: slice.to_string(),
                span: range_to_span(span),
            }
        }),
    ))
}

pub(super) fn build_qualified_tail_ident<'src, P>(
    ident: P,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src
where
    P: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    choice((
        ident,
        just(TokenKind::KeywordStruct).map_with_span(move |_, span: Range<usize>| Ident {
            name: "struct".to_owned(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordMatch).map_with_span(move |_, span: Range<usize>| Ident {
            name: "match".to_string(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordJoin).map_with_span(move |_, span: Range<usize>| Ident {
            name: "join".to_string(),
            span: range_to_span(span),
        }),
    ))
}

#[cfg(test)]
#[path = "identifiers_tests.rs"]
mod tests;
