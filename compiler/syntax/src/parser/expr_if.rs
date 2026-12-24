//! Parses if headers, then-style and block-style branches, and recursive else branches, producing owned nodes with spans.

use super::{
    range_to_span, Expr, ExprKind, Literal, LiteralKind, MatchArm, Pattern, PatternKind, Span,
    TokenKind,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

fn build_if_head<'src, E>(
    expr: &E,
) -> impl ChumskyParser<TokenKind, (Span, Expr), Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordIf)
        .map_with_span(move |_, span: Range<usize>| range_to_span(span))
        .then(expr.clone())
}

fn build_then_style_else<'src, E>(
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordElse).ignore_then(expr.clone())
}

fn build_block_style_else<'src, B, I>(
    block_expr: &B,
    if_expr: &I,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    I: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordElse).ignore_then(choice((block_expr.clone(), if_expr.clone())))
}

fn build_if_then<'src, H, E, S>(
    if_head: &H,
    expr: &E,
    then_style_else: S,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    H: ChumskyParser<TokenKind, (Span, Expr), Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    S: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    if_head
        .clone()
        .then_ignore(just(TokenKind::KeywordThen))
        .then(expr.clone())
        .then(then_style_else.or_not())
        .map(|(((if_span, condition), then_branch), else_branch)| {
            make_if_expr(if_span, condition, then_branch, else_branch)
        })
}

fn build_if_block<'src, H, B, S>(
    if_head: H,
    block_expr: &B,
    block_style_else: S,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    H: ChumskyParser<TokenKind, (Span, Expr), Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    S: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    if_head
        .then(block_expr.clone())
        .then(block_style_else.or_not())
        .map(|(((if_span, condition), then_branch), else_branch)| {
            make_if_expr(if_span, condition, then_branch, else_branch)
        })
}

fn make_if_expr(
    if_span: Span,
    condition: Expr,
    then_branch: Expr,
    else_branch: Option<Expr>,
) -> Expr {
    let end = else_branch
        .as_ref()
        .map_or_else(|| then_branch.span().end, |expr| expr.span().end);
    let full_span = Span::new(if_span.start, end);
    Expr::if_else_optional(condition, then_branch, else_branch, full_span)
}

fn build_if_let<'src, P, H, B, S>(
    pattern: &P,
    target: &H,
    block: &B,
    else_branch: S,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    H: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    S: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordIf)
        .ignore_then(just(TokenKind::KeywordLet))
        .ignore_then(pattern.clone())
        .then_ignore(just(TokenKind::Assign))
        .then(target.clone())
        .then(block.clone())
        .then(else_branch.or_not())
        .map_with_span(|(((pattern, target), body), fallback), span: Range<usize>| {
            make_if_let_expr(pattern, target, body, fallback, range_to_span(span))
        })
}

fn make_if_let_expr(
    pattern: Pattern,
    target: Expr,
    body: Expr,
    fallback: Option<Expr>,
    span: Span,
) -> Expr {
    let end = Span::new(body.span.end, body.span.end);
    let fallback = fallback.unwrap_or_else(|| {
        Expr::literal(
            Literal {
                value: LiteralKind::Unit,
            },
            end,
        )
    });
    let first_span = Span::new(pattern.span.start, body.span.end);
    let fallback_span = fallback.span;
    Expr {
        span,
        kind: ExprKind::Match {
            target: Box::new(target),
            arms: vec![
                unguarded_arm(pattern, body, first_span),
                unguarded_arm(
                    Pattern {
                        span: fallback_span,
                        kind: PatternKind::Wildcard,
                    },
                    fallback,
                    fallback_span,
                ),
            ],
        },
    }
}

fn unguarded_arm(pattern: Pattern, body: Expr, span: Span) -> MatchArm {
    MatchArm {
        pattern,
        body,
        span,
        guard: None,
        guard_used_if: false,
        alias: None,
        requires_exit: false,
    }
}

/// `if let パターン = 式 then 式 [else 式]`。波括弧形式と同じ照合に展開する。
fn build_if_let_then<'src, P, E, S>(
    pattern: &P,
    expr: &E,
    else_branch: S,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    S: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordIf)
        .ignore_then(just(TokenKind::KeywordLet))
        .ignore_then(pattern.clone())
        .then_ignore(just(TokenKind::Assign))
        .then(expr.clone())
        .then_ignore(just(TokenKind::KeywordThen))
        .then(expr.clone())
        .then(else_branch.or_not())
        .map_with_span(|(((pattern, target), body), fallback), span: Range<usize>| {
            make_if_let_expr(pattern, target, body, fallback, range_to_span(span))
        })
}

pub(super) fn build_if_expr<'src, E, B, H, P>(
    expr: &E,
    block_expr: &B,
    fallback_condition: &H,
    pattern: &P,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    H: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
{
    recursive(|if_expr| {
        let if_head = build_if_head(expr);

        let then_style_else = build_then_style_else(expr);
        let then_style_else_for_let = build_then_style_else(expr);
        let block_style_else = build_block_style_else(block_expr, &if_expr);

        let if_then_expr = build_if_then(&if_head, expr, then_style_else);

        let if_block_expr =
            build_if_block(if_head, block_expr, block_style_else.clone()).or(build_if_block(
                build_if_head(fallback_condition),
                block_expr,
                block_style_else.clone(),
            ));
        let if_let = build_if_let(pattern, expr, block_expr, block_style_else.clone()).or(
            build_if_let(pattern, fallback_condition, block_expr, block_style_else),
        );

        let if_let_then = build_if_let_then(pattern, expr, then_style_else_for_let);

        choice((
            if_let_then.boxed(),
            if_let.boxed(),
            if_then_expr.boxed(),
            if_block_expr.boxed(),
        ))
    })
}

#[cfg(test)]
#[path = "expr_if_tests.rs"]
mod tests;
