//! Connects unary recursion and builds owned AST nodes for prefix expressions.

use super::{range_to_span, span_union, Expr, ExprKind, Span, TokenKind, UnaryOp};
use chumsky::{error::Simple, prelude::*, recursive::Recursive, Parser as ChumskyParser};
use std::ops::Range;

fn build_prefix_operator(
) -> impl ChumskyParser<TokenKind, (UnaryOp, Span), Error = Simple<TokenKind>> + Clone {
    choice((
        just(TokenKind::Not).to(UnaryOp::Not),
        just(TokenKind::Tilde).to(UnaryOp::BitNot),
        just(TokenKind::Minus).to(UnaryOp::Neg),
        just(TokenKind::Star).to(UnaryOp::Deref),
    ))
    .map_with_span(|op, span: Range<usize>| (op, range_to_span(span)))
}

fn build_async<'src, M, U>(
    move_keyword: M,
    unary: &U,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    M: ChumskyParser<TokenKind, TokenKind, Error = Simple<TokenKind>> + Clone + 'src,
    U: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordAsync)
        .map_with_span(|_, span: Range<usize>| range_to_span(span))
        .then(move_keyword.or_not())
        .then(unary.clone())
        .map(|((async_span, is_move), inner)| Expr {
            span: span_union(async_span, inner.span()),
            kind: ExprKind::Async {
                body: Box::new(inner),
                is_move: is_move.is_some(),
            },
        })
}

fn build_await<'src, U>(
    unary: &U,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    U: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordAwait)
        .map_with_span(|_, span: Range<usize>| range_to_span(span))
        .then(unary.clone())
        .map(|(await_span, inner)| Expr {
            span: span_union(await_span, inner.span()),
            kind: ExprKind::Await {
                expr: Box::new(inner),
            },
        })
}

fn build_yield<'src, U>(
    unary: &U,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    U: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordYield)
        .map_with_span(|_, span: Range<usize>| range_to_span(span))
        .then(unary.clone())
        .map(|(yield_span, inner)| Expr {
            span: span_union(yield_span, inner.span()),
            kind: ExprKind::Yield {
                expr: Box::new(inner),
            },
        })
}

fn build_spawn<'src, U>(
    unary: &U,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    U: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordSpawn)
        .map_with_span(|_, span: Range<usize>| range_to_span(span))
        .then(unary.clone())
        .map(|(spawn_span, inner)| Expr {
            span: span_union(spawn_span, inner.span()),
            kind: ExprKind::Spawn {
                expr: Box::new(inner),
            },
        })
}

fn build_join<'src, U>(
    unary: &U,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    U: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordJoin)
        .map_with_span(|_, span: Range<usize>| range_to_span(span))
        .then(unary.clone())
        .map(|(join_span, inner)| Expr {
            span: span_union(join_span, inner.span()),
            kind: ExprKind::Join {
                expr: Box::new(inner),
            },
        })
}

fn build_rec<'src, U>(
    unary: &U,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    U: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordRec)
        .map_with_span(|_, span: Range<usize>| range_to_span(span))
        .then(unary.clone())
        .map(|(rec_span, inner)| Expr {
            span: span_union(rec_span, inner.span()),
            kind: ExprKind::Rec {
                expr: Box::new(inner),
            },
        })
}

fn build_prefix<'src, P, U>(
    prefix_op: &P,
    unary: &U,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, (UnaryOp, Span), Error = Simple<TokenKind>> + Clone + 'src,
    U: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    prefix_op
        .clone()
        .then(unary.clone())
        .map(|((operator, op_span), inner)| make_prefix(operator, op_span, inner))
}

pub(super) fn make_prefix(operator: UnaryOp, op_span: Span, inner: Expr) -> Expr {
    Expr {
        span: span_union(op_span, inner.span()),
        kind: ExprKind::Unary {
            operator,
            expr: Box::new(inner),
        },
    }
}

pub(super) fn build_unary<'src, C>(call: &C) -> Recursive<'src, TokenKind, Expr, Simple<TokenKind>>
where
    C: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    recursive(
        |unary: Recursive<'src, TokenKind, Expr, Simple<TokenKind>>| {
            let prefix_op = build_prefix_operator();

            let move_keyword = just(TokenKind::KeywordMove);

            let async_expr = build_async(move_keyword, &unary);

            let await_expr = build_await(&unary);

            let try_expr = just(TokenKind::KeywordTry)
                .map_with_span(|_, span: Range<usize>| range_to_span(span))
                .then(any().try_map(|token, span| match token {
                    TokenKind::KeywordIf | TokenKind::KeywordMatch => Err(Simple::custom(span,
                        "分岐の結果だけなら `try (if …)`・`try (match …)`、途中の文も伝播するなら `try { … }` と書いてください")),
                    _ => Ok(token),
                }).rewind())
                .then(unary.clone())
                .try_map(|((span, first), inner), range| {
                    use super::ast::Propagation;
                    let mode = if matches!(inner.kind, ExprKind::Block { .. }) {
                        Propagation::Block
                    } else {
                        Propagation::Explicit
                    };
                    if first == TokenKind::LBrace {
                        let mut base = &inner;
                        while let ExprKind::FieldAccess { target, .. }
                            | ExprKind::TupleAccess { target, .. }
                            | ExprKind::Index { target, .. }
                            | ExprKind::Call { callee: target, .. } = &base.kind {
                            base = target;
                        }
                        if matches!(base.kind, ExprKind::Block { .. }) {
                            if !std::ptr::eq(base, &inner) {
                                return Err(Simple::custom(range,
                                    "ブロックの後に操作を続けるには `(try { … }).field`・`(try { … })[i]`・`(try { … })()` と書いてください"));
                            }
                        }
                    }
                    Ok(Expr {
                        span: span_union(span, inner.span()),
                        kind: ExprKind::Propagate { mode, expr: Box::new(inner) },
                    })
                });

            let unsafe_expr = just(TokenKind::KeywordUnsafe)
                .map_with_span(|_, span: Range<usize>| range_to_span(span))
                .then_ignore(just(TokenKind::LBrace).not().rewind())
                .then(unary.clone())
                .map(|(span, body)| Expr {
                    span: span_union(span, body.span()),
                    kind: ExprKind::Unsafe {
                        body: Box::new(body),
                    },
                });

            let yield_expr = build_yield(&unary);

            let spawn_expr = build_spawn(&unary);

            let join_expr = build_join(&unary);

            let unary_expr = build_prefix(&prefix_op, &unary);
            let double_deref = just(TokenKind::Power)
                .map_with_span(|_, span: Range<usize>| span)
                .then(unary.clone())
                .map(|(span, inner)| {
                    let first = range_to_span(span.start..span.start + 1);
                    let second = range_to_span(span.start + 1..span.end);
                    make_prefix(
                        UnaryOp::Deref,
                        first,
                        make_prefix(UnaryOp::Deref, second, inner),
                    )
                });

            let rec_expr = build_rec(&unary);

            choice((
                async_expr,
                await_expr,
                try_expr,
                unsafe_expr,
                yield_expr,
                spawn_expr,
                join_expr,
                rec_expr,
                double_deref,
                unary_expr,
                call.clone(),
            ))
        },
    )
}

#[cfg(test)]
#[path = "expr_unary_tests.rs"]
mod tests;
