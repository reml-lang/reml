//! Builds and folds operator precedence levels with their own associativity, repetition limits, and cut rules.

use super::expr_unary::make_prefix;
use super::token_driver::continuation_token;
use super::{range_to_span, span_union, CutParserExt, Expr, ExprKind, Span, TokenKind, UnaryOp};
use crate::parser::parse_error::Simple;
use chumsky::{prelude::*, Parser as ChumskyParser};

/// べき乗の左辺に置かれたときに、先頭の負号をべき全体へ適用する。
pub(super) struct PowerOperand {
    pub(super) value: Expr,
    pub(super) leading_minus: Vec<Span>,
}

impl PowerOperand {
    pub(super) fn into_expression(self) -> Expr {
        self.leading_minus
            .into_iter()
            .rev()
            .fold(self.value, |value, sign| {
                make_prefix(UnaryOp::Neg, sign, value)
            })
    }

    fn raise_to(mut self, exponent: Expr) -> Expr {
        let span = span_union(self.value.span(), exponent.span());
        self.value = Expr::binary("**", self.value, exponent, span);
        self.into_expression()
    }
}

fn build_power<'src, P>(
    operand: &P,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, PowerOperand, Error = Simple<TokenKind>> + Clone + 'src,
{
    operand
        .clone()
        .then(
            continuation_token(TokenKind::Power, line_starts)
                .ignore_then(operand.clone().cut())
                .repeated(),
        )
        .map(|(first, rest)| fold_power(first, rest))
}

fn build_multiplicative<'src, P>(
    power: &P,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    power
        .clone()
        .then(
            choice((
                continuation_token(TokenKind::Star, line_starts).to("*"),
                continuation_token(TokenKind::Slash, line_starts).to("/"),
                continuation_token(TokenKind::Percent, line_starts).to("%"),
            ))
            .then(power.clone().cut())
            .repeated(),
        )
        .map(|(first, rest)| {
            rest.into_iter().fold(first, |lhs, (op, rhs)| {
                let span = span_union(lhs.span(), rhs.span());
                Expr::binary(op, lhs, rhs, span)
            })
        })
}

fn build_additive<'src, P>(
    multiplicative: &P,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    multiplicative
        .clone()
        .then(
            choice((
                continuation_token(TokenKind::Plus, line_starts).to("+"),
                continuation_token(TokenKind::Minus, line_starts).to("-"),
            ))
            .then(multiplicative.clone().cut())
            .repeated(),
        )
        .map(|(first, rest)| {
            rest.into_iter().fold(first, |lhs, (op, rhs)| {
                let span = span_union(lhs.span(), rhs.span());
                Expr::binary(op, lhs, rhs, span)
            })
        })
}

fn build_range_expr<'src, P>(
    additive: &P,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    additive
        .clone()
        .then(
            continuation_token(TokenKind::DotDot, line_starts)
                .ignore_then(just(TokenKind::Assign).or_not())
                .map(|inclusive| if inclusive.is_some() { "..=" } else { ".." })
                .then(additive.clone().cut())
                .repeated(),
        )
        .map(|(first, rest)| {
            rest.into_iter().fold(first, |lhs, (op, rhs)| {
                let span = span_union(lhs.span(), rhs.span());
                Expr::binary(op, lhs, rhs, span)
            })
        })
}

fn build_comparison<'src, P>(
    range_expr: &P,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    range_expr
        .clone()
        .then(
            choice((
                continuation_token(TokenKind::Gt, line_starts).to(">"),
                continuation_token(TokenKind::Ge, line_starts).to(">="),
                continuation_token(TokenKind::Lt, line_starts).to("<"),
                continuation_token(TokenKind::Le, line_starts).to("<="),
            ))
            .then(range_expr.clone().cut())
            .or_not(),
        )
        .map(|(first, rest)| match rest {
            Some((op, rhs)) => {
                let span = span_union(first.span(), rhs.span());
                Expr::binary(op, first, rhs, span)
            }
            None => first,
        })
}

fn build_equality<'src, P>(
    comparison: &P,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    comparison
        .clone()
        .then(
            choice((
                continuation_token(TokenKind::EqEq, line_starts).to("=="),
                continuation_token(TokenKind::NotEqual, line_starts).to("!="),
            ))
            .then(comparison.clone().cut())
            .or_not(),
        )
        .map(|(first, rest)| match rest {
            Some((op, rhs)) => {
                let span = span_union(first.span(), rhs.span());
                Expr::binary(op, first, rhs, span)
            }
            None => first,
        })
}

fn build_logical_and<'src, P>(
    equality: &P,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    equality
        .clone()
        .then(
            continuation_token(TokenKind::LogicalAnd, line_starts)
                .to("&&")
                .then(equality.clone().cut())
                .repeated(),
        )
        .map(|(first, rest)| {
            rest.into_iter().fold(first, |lhs, (op, rhs)| {
                let span = span_union(lhs.span(), rhs.span());
                Expr::binary(op, lhs, rhs, span)
            })
        })
}

fn build_logical_or<'src, P>(
    logical_and: &P,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    logical_and
        .clone()
        .then(
            continuation_token(TokenKind::LogicalOr, line_starts)
                .to("||")
                .then(logical_and.clone().cut())
                .repeated(),
        )
        .map(|(first, rest)| {
            rest.into_iter().fold(first, |lhs, (op, rhs)| {
                let span = span_union(lhs.span(), rhs.span());
                Expr::binary(op, lhs, rhs, span)
            })
        })
}

fn build_backward_pipe_expr<'src, P>(
    logical_or: &P,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    logical_or
        .clone()
        .then(
            just(TokenKind::PipeBackward)
                .map_with_span(|_, span: std::ops::Range<usize>| range_to_span(span))
                .then(logical_or.clone().cut())
                .repeated(),
        )
        .validate(|(first, rest), _, emit| {
            if rest.is_empty() {
                return first;
            }
            let mut operands = Vec::with_capacity(rest.len());
            let mut last = first;
            for (operator, right) in rest {
                let target = match &last.kind {
                    ExprKind::Propagate { expr, .. } => expr.as_ref(),
                    _ => &last,
                };
                if !matches!(&target.kind, ExprKind::Call { .. }) {
                    let message = if matches!(&target.kind, ExprKind::EffectBlock { .. }) {
                        "逆向きパイプの呼び出しを制限するには `effect {…} (f() <| x)` と書いてください"
                    } else if matches!(&target.kind, ExprKind::Unsafe { .. }) {
                        "逆向きパイプの呼び出しを囲むには `unsafe (f() <| x)` と書いてください"
                    } else {
                        "逆向きパイプの左側には括弧付きの呼び出しが必要です"
                    };
                    emit(Simple::custom(
                        operator.start as usize..operator.end as usize,
                        message,
                    ));
                }
                operands.push((last, operator));
                last = right;
            }
            operands
                .into_iter()
                .rev()
                .fold(last, |right, (left, operator)| {
                    let span = span_union(left.span(), right.span());
                    Expr::backward_pipe(left, right, operator, span)
                })
        })
}

fn build_pipe_expr<'src, P>(
    logical_or: &P,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    logical_or
        .clone()
        .then(
            just(TokenKind::PipeForward)
                .ignore_then(any().rewind())
                .then(logical_or.clone().cut())
                .repeated(),
        )
        .map(|(first, rest)| {
            rest.into_iter().fold(first, |lhs, (first_token, mut rhs)| {
                // `|> (try handler)` は成功値の関数を取り出す。括弧の外の `try` だけが段に掛かる。
                if first_token == TokenKind::KeywordTry {
                    if let ExprKind::Propagate {
                        expr,
                        mode: super::ast::Propagation::Explicit,
                    } = &mut rhs.kind
                    {
                        if matches!(
                            expr.kind,
                            ExprKind::Identifier(_)
                                | ExprKind::FieldAccess { .. }
                                | ExprKind::ModulePath(_)
                        ) {
                            **expr = Expr::call((**expr).clone(), Vec::new(), expr.span());
                        }
                    }
                }
                let span = span_union(lhs.span(), rhs.span());
                Expr::pipe(lhs, rhs, span)
            })
        })
}

fn fold_power(first: PowerOperand, rest: Vec<PowerOperand>) -> Expr {
    let mut rest = rest.into_iter().rev();
    let Some(last) = rest.next() else {
        return first.into_expression();
    };
    let exponent = rest.fold(last.into_expression(), |exponent, operand| {
        operand.raise_to(exponent)
    });
    first.raise_to(exponent)
}

fn integer_binary<'src, P, O>(
    operand: &P,
    operator: O,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    O: ChumskyParser<TokenKind, &'static str, Error = Simple<TokenKind>> + Clone + 'src,
{
    operand
        .clone()
        .then(operator.then(operand.clone()).repeated())
        .map(|(first, rest)| {
            rest.into_iter().fold(first, |left, (operator, right)| {
                let span = span_union(left.span(), right.span());
                Expr::binary(operator, left, right, span)
            })
        })
}

fn shift_token<'src>(
    token: TokenKind,
    operator: &'static str,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, &'static str, Error = Simple<TokenKind>> + Clone + 'src {
    continuation_token(token, line_starts)
        .then(just(token))
        .try_map(move |_, span: std::ops::Range<usize>| {
            if span.len() == 2 {
                Ok(operator)
            } else {
                Err(Simple::custom(
                    span,
                    "シフト演算子の二文字は続けて書いてください",
                ))
            }
        })
}

pub(super) fn build_precedence<'src, P, M>(
    operand: &P,
    match_arm_start: &M,
    line_starts: &'src [usize],
    bar_boundaries: &'src [usize],
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, PowerOperand, Error = Simple<TokenKind>> + Clone + 'src,
    M: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Clone + 'src,
{
    // Keep one exponentiation parser and share it with the later precedence levels by cloning it.
    let power = build_power(operand, line_starts).boxed();
    let multiplicative = build_multiplicative(&power, line_starts);
    let additive = build_additive(&multiplicative, line_starts).boxed();
    let shifts = integer_binary(
        &additive,
        choice((
            shift_token(TokenKind::Lt, "<<", line_starts),
            shift_token(TokenKind::Gt, ">>", line_starts),
        )),
    )
    .boxed();
    let bit_and = integer_binary(
        &shifts,
        continuation_token(TokenKind::Ampersand, line_starts).to("&"),
    )
    .boxed();
    let bit_xor = integer_binary(
        &bit_and,
        continuation_token(TokenKind::Caret, line_starts).to("^"),
    )
    .boxed();
    let bit_or = bit_xor
        .clone()
        .then(
            continuation_token(TokenKind::Bar, bar_boundaries)
                .ignore_then(match_arm_start.clone().not().rewind().ignored().or(end()))
                .ignore_then(bit_xor)
                .repeated(),
        )
        .map(|(first, rest)| {
            rest.into_iter().fold(first, |left, right| {
                let span = span_union(left.span(), right.span());
                Expr::binary("|", left, right, span)
            })
        })
        .boxed();
    let range_expr = build_range_expr(&bit_or, line_starts);
    let comparison = build_comparison(&range_expr, line_starts);
    let equality = build_equality(&comparison, line_starts).boxed();
    let logical_and = build_logical_and(&equality, line_starts);
    let logical_or = build_logical_or(&logical_and, line_starts).boxed();
    let backward_pipe = build_backward_pipe_expr(&logical_or).boxed();
    let pipe_expr = build_pipe_expr(&backward_pipe);
    pipe_expr
}

#[cfg(test)]
#[path = "expr_precedence_tests.rs"]
mod tests;
