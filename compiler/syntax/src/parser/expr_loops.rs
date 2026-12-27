//! while式とfor式を構文解析する。

use super::{range_to_span, statements, Expr, ExprKind, Pattern, TokenKind};
use crate::parser::parse_error::Simple;
use chumsky::{prelude::*, Parser as ChumskyParser};
use std::ops::Range;

pub(super) fn build_delimited_body<'src, E, B, A>(
    expr: &E,
    block: &B,
    assign_target: &A,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    A: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let assignment =
        statements::build_assignment_statement(assign_target, expr, line_starts).map(|statement| {
            let span = statement.span;
            Expr::block(vec![statement], span)
        });
    just(TokenKind::KeywordDo)
        .ignore_then(assignment.or(expr.clone()))
        .or(block.clone())
        .boxed()
}

fn retired_loop_clause<'src, E>(
    source: &'src str,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Range<usize>, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::Identifier)
        .try_map(move |_, span: Range<usize>| {
            if matches!(&source[span.clone()], "invariant" | "decreases") {
                Ok(span)
            } else {
                Err(Simple::custom(span, "旧ループ証明節ではありません"))
            }
        })
        .then_ignore(
            just(TokenKind::LParen)
                .ignore_then(expr.clone())
                .then_ignore(just(TokenKind::RParen)),
        )
}

pub(super) fn build_while_expr<'src, E, H, B>(
    source: &'src str,
    expr: &E,
    condition: &H,
    body: &B,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    H: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    // 節と本体が揃った場合だけ診断し、同名の通常の関数を呼ぶループ本体を保つ。
    let recovered_body = retired_loop_clause(source, expr)
        .repeated()
        .at_least(1)
        .then(body.clone())
        .validate(|(clauses, body), _, emit| {
            for span in clauses {
                emit(Simple::custom(
                    span,
                    "ループの証明節は廃止されました。実行時に必要な検査は本体に記述してください",
                ));
            }
            body
        });
    just(TokenKind::KeywordWhile)
        .ignore_then(condition.clone())
        .then(recovered_body.or(body.clone()))
        .map_with_span(|(condition, body), span: Range<usize>| Expr {
            span: range_to_span(span),
            kind: ExprKind::While {
                pattern: None,
                condition: Box::new(condition),
                body: Box::new(body),
            },
        })
}

pub(super) fn build_while_let_expr<'src, P, H, B>(
    pattern: &P,
    condition: &H,
    body: &B,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    H: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordWhile)
        .then_ignore(just(TokenKind::KeywordLet))
        .ignore_then(pattern.clone())
        .then_ignore(just(TokenKind::Assign))
        .then(condition.clone())
        .then(body.clone())
        .map_with_span(|((pattern, condition), body), span: Range<usize>| Expr {
            span: range_to_span(span),
            kind: ExprKind::While {
                pattern: Some(pattern),
                condition: Box::new(condition),
                body: Box::new(body),
            },
        })
}

pub(super) fn build_for_expr<'src, P, E, B>(
    pattern_for_expr: &P,
    iterator: &E,
    body: &B,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordFor)
        .ignore_then(pattern_for_expr.clone())
        .then_ignore(just(TokenKind::KeywordIn))
        .then(iterator.clone())
        .then(body.clone())
        .map_with_span(|((pattern, iterator), body), span: Range<usize>| Expr {
            span: range_to_span(span),
            kind: ExprKind::For {
                pattern,
                start: Box::new(iterator),
                end: Box::new(body),
            },
        })
}

#[cfg(test)]
#[path = "expr_loops_tests.rs"]
mod tests;
