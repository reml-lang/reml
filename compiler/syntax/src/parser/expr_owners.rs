//! 型やトレイトの実装を明示した項目選択を解析する。

use super::{range_to_span, CutParserExt, Expr, ExprKind, Ident, TokenKind, TypeAnnot};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

pub(super) fn build_type_owner_selection<'src, T, I>(
    type_parser_for_expr: &T,
    ident_for_expr: I,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    just(TokenKind::KeywordType)
        .ignore_then(just(TokenKind::LParen))
        .ignore_then(type_parser_for_expr.clone().cut())
        .then_ignore(just(TokenKind::RParen).cut())
        .then_ignore(choice((just(TokenKind::Dot), just(TokenKind::ColonColon))).cut())
        .then(ident_for_expr.cut())
        .map_with_span(|(owner, item), span: Range<usize>| Expr {
            kind: ExprKind::TypeSelection {
                owner: Box::new(owner),
                item,
            },
            span: range_to_span(span),
        })
}

fn build_via_keyword<'src, I>(
    lower_ident: I,
) -> impl ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Copy + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    lower_ident.try_map(|ident, span| {
        if ident.name == "via" {
            Ok(())
        } else {
            Err(Simple::expected_input_found(span, Vec::new(), None))
        }
    })
}

pub(super) fn build_witness_owner_selection<'src, I, T, N>(
    lower_ident: I,
    type_parser_for_expr: &T,
    ident_for_expr: N,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    N: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    let via_keyword = build_via_keyword(lower_ident);
    via_keyword
        .ignore_then(just(TokenKind::LParen))
        .ignore_then(type_parser_for_expr.clone().cut())
        .then_ignore(just(TokenKind::KeywordFor).cut())
        .then(type_parser_for_expr.clone().cut())
        .then_ignore(just(TokenKind::RParen).cut())
        .then_ignore(just(TokenKind::ColonColon).cut())
        .then(ident_for_expr.cut())
        .map_with_span(|((trait_ref, self_type), item), span: Range<usize>| {
            make_witness_owner_selection(trait_ref, self_type, item, span)
        })
}

fn make_witness_owner_selection(
    trait_ref: TypeAnnot,
    self_type: TypeAnnot,
    item: Ident,
    span: Range<usize>,
) -> Expr {
    Expr {
        kind: ExprKind::WitnessSelection {
            trait_ref: Box::new(trait_ref),
            self_type: Box::new(self_type),
            item,
        },
        span: range_to_span(span),
    }
}

#[cfg(test)]
#[path = "expr_owners_tests.rs"]
mod tests;
