//! Parses lambda parameters and fn and bar forms into owned nodes. The root parser connects recursion and boxed bodies.

use super::{
    delimited_with_cut, range_to_span, CutParserExt, Expr, ExprKind, Param, Pattern, TokenKind,
    TypeAnnot,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

pub(super) const RETIRED_LAMBDA_ARROW: &str =
    "無名関数の本体を始める `=>` は廃止されました。`= 式` または直接の `{ ... }` を使ってください";

pub(super) fn retired_lambda_arrow(
) -> impl ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Clone {
    just(TokenKind::DoubleArrow).validate(|_, span, emit| {
        emit(Simple::custom(span, RETIRED_LAMBDA_ARROW));
    })
}

pub(super) fn build_lambda_parameter<'src, P, T>(
    pattern_for_lambda_param: &P,
    type_parser_for_expr: &T,
) -> impl ChumskyParser<TokenKind, Param, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    pattern_for_lambda_param
        .clone()
        .then(
            just(TokenKind::Colon)
                .ignore_then(type_parser_for_expr.clone().cut())
                .or_not(),
        )
        .map(|(pattern, ty)| Param {
            external_label: None,
            span: pattern.span,
            pattern,
            type_annotation: ty,
            default: None,
        })
}

pub(super) fn build_lambda_parameters<'src, P>(
    lambda_param: &P,
) -> impl ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Param, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(
        TokenKind::LParen,
        lambda_param
            .clone()
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RParen,
    )
}

pub(super) fn build_fn_lambda<'src, P, T, B>(
    lambda_params: &P,
    type_parser_for_expr: &T,
    lambda_body_expr: &B,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordFn)
        .ignore_then(lambda_params.clone())
        .then(
            just(TokenKind::Arrow)
                .ignore_then(type_parser_for_expr.clone().cut())
                .or_not(),
        )
        .then(lambda_body_expr.clone())
        .map_with_span(|((params, ret_type), body), span: Range<usize>| {
            make_lambda_expr(params, ret_type, body, span)
        })
}

fn build_bar_lambda_parameters<'src, P>(
    lambda_param: P,
) -> impl ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Param, Error = Simple<TokenKind>> + Clone + 'src,
{
    lambda_param
        .separated_by(just(TokenKind::Comma))
        .allow_trailing()
        .or_not()
        .map(|params| params.unwrap_or_default())
}

fn build_empty_bar_lambda<'src, T, B>(
    type_parser_for_expr: &T,
    lambda_body_expr: &B,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::LogicalOr)
        .ignore_then(
            just(TokenKind::Arrow)
                .ignore_then(type_parser_for_expr.clone().cut())
                .or_not(),
        )
        .then(lambda_body_expr.clone())
        .map_with_span(|(ret_type, body), span: Range<usize>| {
            make_lambda_expr(Vec::new(), ret_type, body, span)
        })
}

fn build_named_bar_lambda<'src, P, T, B>(
    bar_lambda_params: P,
    type_parser_for_expr: &T,
    lambda_body_expr: &B,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::Bar)
        .ignore_then(bar_lambda_params)
        .then_ignore(just(TokenKind::Bar))
        .then(
            just(TokenKind::Arrow)
                .ignore_then(type_parser_for_expr.clone().cut())
                .or_not(),
        )
        .then(lambda_body_expr.clone())
        .map_with_span(|((params, ret_type), body), span: Range<usize>| {
            make_lambda_expr(params, ret_type, body, span)
        })
}

fn make_lambda_expr(
    params: Vec<Param>,
    ret_type: Option<TypeAnnot>,
    body: Expr,
    span: Range<usize>,
) -> Expr {
    Expr {
        span: range_to_span(span),
        kind: ExprKind::Lambda {
            params,
            ret_type,
            body: Box::new(body),
        },
    }
}

pub(super) fn build_bar_lambda<'src, P, T, B>(
    lambda_param: P,
    type_parser_for_expr: &T,
    lambda_body_expr: &B,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Param, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let bar_lambda_params = build_bar_lambda_parameters(lambda_param);
    let bar_lambda_empty = build_empty_bar_lambda(type_parser_for_expr, lambda_body_expr);
    let bar_lambda_expr =
        build_named_bar_lambda(bar_lambda_params, type_parser_for_expr, lambda_body_expr);
    choice((bar_lambda_empty, bar_lambda_expr))
}

#[cfg(test)]
#[path = "expr_lambdas_tests.rs"]
mod tests;
