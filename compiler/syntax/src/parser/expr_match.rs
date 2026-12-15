//! Parses match tails and arms, preserving alias and guard precedence and the flag for an if guard.

use super::{
    delimiter_recovery::closing_delimiter, range_to_span, Expr, ExprKind, Ident, MatchArm, Pattern,
    PatternKind, SyntaxRecoveryMode, TokenKind,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

type MatchTail = (Option<Expr>, bool, Option<Ident>);

pub(super) fn build_match_arm_start<'src, I, P>(
    lower_ident: I,
    pattern: &P,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
{
    pattern
        .clone()
        .try_map(move |pattern, span| {
            // 式の | を調べるときは、後続アームの行頭の | を選択パターンに含めない。
            if let PatternKind::Or { variants } = &pattern.kind {
                for pair in variants.windows(2) {
                    let after_previous =
                        line_starts.partition_point(|&start| start < pair[0].span.end as usize);
                    if line_starts
                        .get(after_previous)
                        .is_some_and(|&start| start < pair[1].span.start as usize)
                    {
                        return Err(Simple::custom(span, "行頭のバーでアームを区切ります"));
                    }
                }
            }
            Ok(())
        })
        .then_ignore(just(TokenKind::KeywordAs).ignore_then(lower_ident).or_not())
        .then_ignore(choice((
            just(TokenKind::Arrow),
            just(TokenKind::KeywordWhen),
        )))
}

pub(super) fn build_match_tail<'src, I, E>(
    lower_ident: I,
    expr: &E,
) -> impl ChumskyParser<TokenKind, MatchTail, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let match_guard = just(TokenKind::KeywordWhen)
        .ignore_then(expr.clone())
        .map(|guard_expr| (guard_expr, false));

    let match_alias = just(TokenKind::KeywordAs).ignore_then(lower_ident);

    match_alias
        .or_not()
        .then(match_guard.or_not())
        .map(|(alias, guard)| match guard {
            Some((guard_expr, used_if)) => (Some(guard_expr), used_if, alias),
            None => (None, false, alias),
        })
}

fn build_match_arm<'src, P, T, E>(
    pattern_for_expr: &P,
    match_tail: T,
    expr: &E,
    require_bar: bool,
) -> impl ChumskyParser<TokenKind, MatchArm, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, MatchTail, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let bar = just(TokenKind::Bar);
    let leading_bar = if require_bar {
        bar.ignored().boxed()
    } else {
        bar.or_not().ignored().boxed()
    };
    leading_bar
        .ignore_then(pattern_for_expr.clone())
        .then(match_tail)
        .then_ignore(just(TokenKind::Arrow))
        .then(expr.clone())
        .map_with_span(
            |((pattern, (guard, used_if, alias)), body), span: Range<usize>| {
                make_match_arm(pattern, guard, used_if, alias, body, span)
            },
        )
}

fn make_match_arm(
    pattern: Pattern,
    guard: Option<Expr>,
    used_if: bool,
    alias: Option<Ident>,
    body: Expr,
    span: Range<usize>,
) -> MatchArm {
    let guard_used_if = guard.as_ref().is_some() && used_if;
    MatchArm {
        pattern,
        guard,
        guard_used_if,
        alias,
        body,
        span: range_to_span(span),
    }
}

pub(super) fn build_match<'src, I, P, E>(
    lower_ident: I,
    pattern_for_expr: &P,
    expr: &E,
    syntax_recovery: SyntaxRecoveryMode,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let match_tail = build_match_tail(lower_ident, expr);
    let with_arms = just(TokenKind::KeywordWith).ignore_then(
        build_match_arm(pattern_for_expr, match_tail.clone(), expr, false)
            .repeated()
            .at_least(1),
    );
    // Allow recovery to insert a closing brace while still parsing the outer delimiter or the next function.
    let close_brace = closing_delimiter(
        TokenKind::RBrace,
        &[
            TokenKind::RParen,
            TokenKind::RBracket,
            TokenKind::KeywordFn,
            TokenKind::KeywordPub,
            TokenKind::EndOfFile,
        ],
        syntax_recovery,
    );
    let braced_arms = build_match_arm(pattern_for_expr, match_tail, expr, true)
        .repeated()
        .at_least(1)
        .delimited_by(just(TokenKind::LBrace), close_brace);
    just(TokenKind::KeywordMatch)
        .ignore_then(expr.clone())
        .then(choice((with_arms, braced_arms)).boxed())
        .map_with_span(|(target, arms), span: Range<usize>| Expr {
            span: range_to_span(span),
            kind: ExprKind::Match {
                target: Box::new(target),
                arms,
            },
        })
}

#[cfg(test)]
#[path = "expr_match_tests.rs"]
mod tests;
