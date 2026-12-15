//! Active pattern headers and declarations, preserving the full or partial flag and the grammar without a cut.

use super::{
    range_to_span, ActivePatternDecl, Attribute, Expr, Ident, Param, TokenKind, Visibility,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

type ActivePatternParts = (
    (((Vec<Attribute>, Visibility), (Ident, bool)), Vec<Param>),
    Expr,
);

pub(super) fn build_active_pattern_head<'src, P, I>(
    pattern_keyword: P,
    ident: I,
) -> impl ChumskyParser<TokenKind, (Ident, bool), Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Clone + 'src,
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
{
    pattern_keyword.ignore_then(
        just(TokenKind::LParen)
            .ignore_then(just(TokenKind::Bar))
            .ignore_then(ident)
            .then(
                just(TokenKind::Bar)
                    .ignore_then(just(TokenKind::Underscore))
                    .ignore_then(just(TokenKind::Bar))
                    .to(true)
                    .or(just(TokenKind::Bar).to(false)),
            )
            .then_ignore(just(TokenKind::RParen)),
    )
}

pub(super) fn build_active_pattern_declaration<'src, A, V, H, P, E>(
    attr_list: &A,
    visibility: &V,
    active_pattern_head: H,
    params: &P,
    expr: &E,
) -> impl ChumskyParser<TokenKind, ActivePatternDecl, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    H: ChumskyParser<TokenKind, (Ident, bool), Error = Simple<TokenKind>> + Clone + 'src,
    P: ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(visibility.clone())
        .then(active_pattern_head)
        .then(params.clone())
        .then_ignore(just(TokenKind::Assign))
        .then(expr.clone())
        .map_with_span(make_active_pattern_declaration)
}

fn make_active_pattern_declaration(
    ((((attrs, visibility), (name, is_partial)), params), body): ActivePatternParts,
    span: Range<usize>,
) -> ActivePatternDecl {
    ActivePatternDecl {
        name,
        is_partial,
        params,
        body,
        span: range_to_span(span),
        attrs,
        visibility,
    }
}

#[cfg(test)]
#[path = "active_pattern_declarations_tests.rs"]
mod tests;
