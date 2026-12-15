//! Parses continue, break, return, and loop expressions, preserving their optional values and required bodies.

use super::token_driver::continued;
use super::{range_to_span, Expr, ExprKind, TokenKind};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

pub(super) fn build_continue_expr<'src>(
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    just(TokenKind::KeywordContinue).map_with_span(|_, span: Range<usize>| Expr {
        span: range_to_span(span),
        kind: ExprKind::Continue,
    })
}

pub(super) fn build_break_expr<'src, E>(
    expr: &E,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordBreak)
        .ignore_then(
            continued(any(), line_starts)
                .rewind()
                .ignore_then(expr.clone())
                .or_not(),
        )
        .map_with_span(|value, span: Range<usize>| Expr {
            span: range_to_span(span),
            kind: ExprKind::Break {
                value: value.map(Box::new),
            },
        })
}

pub(super) fn build_return_expr<'src, E>(
    expr: &E,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordReturn)
        .ignore_then(
            continued(any(), line_starts)
                .rewind()
                .ignore_then(expr.clone())
                .or_not(),
        )
        .map_with_span(|value, span: Range<usize>| Expr {
            span: range_to_span(span),
            kind: ExprKind::Return {
                value: value.map(Box::new),
            },
        })
}

pub(super) fn build_loop_expr<'src, E>(
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordLoop)
        .ignore_then(expr.clone())
        .map_with_span(|body, span: Range<usize>| Expr {
            span: range_to_span(span),
            kind: ExprKind::Loop {
                body: Box::new(body),
            },
        })
}

#[cfg(test)]
#[path = "expr_jumps_tests.rs"]
mod tests;
