//! Parses handler arguments, entries, literals, and handle expressions. Each builder takes only the subparsers it needs.

use super::identifiers::build_thread_operation_keyword_ident as thread_operation_keyword_ident;
use super::{
    delimited_with_cut, range_to_span, Attribute, CutParserExt, Expr, ExprKind, HandleExpr,
    HandlerDecl, HandlerEntry, Ident, Param, Pattern, TokenKind, TypeAnnot,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

fn build_handler_parameter<'src, P, T, E>(
    pattern_for_expr: &P,
    type_parser_for_expr: &T,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Param, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    pattern_for_expr
        .clone()
        .then(
            just(TokenKind::Colon)
                .ignore_then(type_parser_for_expr.clone().cut())
                .or_not(),
        )
        .then(
            just(TokenKind::Assign)
                .ignore_then(expr.clone().cut())
                .or_not(),
        )
        .map(|((pattern, ty), default)| Param {
            external_label: None,
            span: pattern.span,
            pattern,
            type_annotation: ty,
            default,
        })
}

fn build_handler_parameters<'src, P>(
    handler_param: P,
) -> impl ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Param, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(
        TokenKind::LParen,
        handler_param
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing()
            .or_not()
            .map(|params| params.unwrap_or_default()),
        TokenKind::RParen,
    )
}

fn build_handler_operation_name<'src, I>(
    ident_for_expr: I,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    ident_for_expr.or(thread_operation_keyword_ident())
}

fn build_handler_operation<'src, A, K, N, P, B>(
    attr_list: &A,
    operation_keyword: K,
    handler_operation_name: N,
    handler_param_list: &P,
    block_expr: &B,
) -> impl ChumskyParser<TokenKind, HandlerEntry, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    K: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Copy + 'src,
    N: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + 'src,
    P: ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then_ignore(operation_keyword)
        .then(handler_operation_name)
        .then(handler_param_list.clone())
        .then(block_expr.clone())
        .map_with_span(|(((attrs, name), params), body), span: Range<usize>| {
            HandlerEntry::Operation {
                attrs,
                name,
                params,
                body,
                span: range_to_span(span),
            }
        })
}

fn build_handler_return<'src, I, B>(
    ident_for_expr: I,
    block_expr: &B,
) -> impl ChumskyParser<TokenKind, HandlerEntry, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordReturn)
        .ignore_then(ident_for_expr)
        .then(block_expr.clone())
        .map_with_span(
            |(value_ident, body), span: Range<usize>| HandlerEntry::Return {
                value_ident,
                body,
                span: range_to_span(span),
            },
        )
}

fn build_handler_literal<'src, I, O, R>(
    ident_for_expr: I,
    handler_operation_entry: O,
    handler_return_entry: R,
) -> impl ChumskyParser<TokenKind, HandlerDecl, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    O: ChumskyParser<TokenKind, HandlerEntry, Error = Simple<TokenKind>> + Clone + 'src,
    R: ChumskyParser<TokenKind, HandlerEntry, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordHandler)
        .ignore_then(ident_for_expr)
        .then(
            just(TokenKind::LBrace)
                .ignore_then(
                    choice((handler_operation_entry, handler_return_entry))
                        .repeated()
                        .at_least(1),
                )
                .then_ignore(just(TokenKind::RBrace)),
        )
        .map_with_span(|(name, entries), span: Range<usize>| HandlerDecl {
            name,
            entries,
            span: range_to_span(span),
        })
}

fn make_handle_expr(
    target: Expr,
    with_present: Option<bool>,
    handler: HandlerDecl,
    span: Range<usize>,
) -> Expr {
    Expr {
        span: range_to_span(span),
        kind: ExprKind::Handle {
            handle: HandleExpr {
                target: Box::new(target),
                handler,
                with_keyword: with_present.unwrap_or(false),
            },
        },
    }
}

pub(super) fn build_handle_expr<'src, I, K, P, T, E, A, B>(
    ident_for_expr: I,
    operation_keyword: K,
    pattern_for_expr: &P,
    type_parser_for_expr: &T,
    expr: &E,
    attr_list: &A,
    block_expr: &B,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    K: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Copy + 'src,
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let handler_param = build_handler_parameter(pattern_for_expr, type_parser_for_expr, expr);

    let handler_param_list = build_handler_parameters(handler_param);

    let handler_operation_name = build_handler_operation_name(ident_for_expr);
    let handler_operation_entry = build_handler_operation(
        attr_list,
        operation_keyword,
        handler_operation_name,
        &handler_param_list,
        block_expr,
    );

    let handler_return_entry = build_handler_return(ident_for_expr, block_expr);

    let handler_literal = build_handler_literal(
        ident_for_expr,
        handler_operation_entry,
        handler_return_entry,
    );

    just(TokenKind::KeywordHandle)
        .ignore_then(expr.clone())
        .then(just(TokenKind::KeywordWith).to(true).or_not())
        .then(handler_literal.clone())
        .map_with_span(|((target, with_present), handler), span: Range<usize>| {
            make_handle_expr(target, with_present, handler, span)
        })
}

#[cfg(test)]
#[path = "expr_handlers_tests.rs"]
mod tests;
