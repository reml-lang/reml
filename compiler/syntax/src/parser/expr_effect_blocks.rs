//! Parses effect blocks and their tags. The tag grammar accepts its own set of keywords.

use super::{
    delimited_with_cut, merge_dotted_ident, range_to_span, Expr, ExprKind, Ident, TokenKind,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

fn build_effect_tag_segment<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src {
    choice((just(TokenKind::Identifier), just(TokenKind::KeywordUnsafe))).map_with_span(
        move |_, span: Range<usize>| Ident {
            name: source[span.start..span.end].to_string(),
            span: range_to_span(span),
        },
    )
}

fn build_effect_tag<'src, I>(
    effect_tag_segment: I,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    effect_tag_segment
        .then(
            just(TokenKind::Dot)
                .ignore_then(effect_tag_segment)
                .repeated(),
        )
        .map(|(first, rest)| merge_dotted_ident(first, rest))
        .try_map(super::declaration_leaves::reject_mut_effect)
}

fn build_effect_tags<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Vec<Ident>, Error = Simple<TokenKind>> + Clone + 'src {
    let effect_tag_segment = build_effect_tag_segment(source);
    let effect_tag = build_effect_tag(effect_tag_segment);
    delimited_with_cut(
        TokenKind::LBrace,
        effect_tag
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RBrace,
    )
}

pub(super) fn build_effect_block<'src, B>(
    source: &'src str,
    block_expr: &B,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let effect_tags = build_effect_tags(source);
    let tagged_effect_block_expr = just(TokenKind::KeywordEffect)
        .ignore_then(effect_tags.ignore_then(block_expr.clone()))
        .map_with_span(|body, span: Range<usize>| make_effect_block(body, span));

    choice((
        tagged_effect_block_expr,
        just(TokenKind::KeywordEffect)
            .ignore_then(block_expr.clone())
            .map_with_span(|body, span: Range<usize>| make_effect_block(body, span)),
    ))
}

fn make_effect_block(body: Expr, span: Range<usize>) -> Expr {
    Expr {
        span: range_to_span(span),
        kind: ExprKind::EffectBlock {
            body: Box::new(body),
        },
    }
}

#[cfg(test)]
#[path = "expr_effect_blocks_tests.rs"]
mod tests;
