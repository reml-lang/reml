//! Parses perform arguments into owned zero-, single-, or multi-argument payloads. Only the argument grammar depends on recursive parsing.

use super::{
    delimited_with_cut, range_to_span, span_union, CutParserExt, Expr, Ident, Literal, LiteralKind,
    Span, TokenKind,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

fn build_effect_arguments<'src, E>(
    expr: &E,
) -> impl ChumskyParser<TokenKind, (Vec<Expr>, Span), Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(
        TokenKind::LParen,
        expr.clone()
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RParen,
    )
    .map_with_span(|args, span: Range<usize>| (args, range_to_span(span)))
}

pub(super) fn build_perform<'src, I, E>(
    effect_ident: I,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let effect_args = build_effect_arguments(expr);
    just(TokenKind::KeywordPerform)
        .map_with_span(move |_, span: Range<usize>| range_to_span(span))
        .then(effect_ident)
        .then(effect_args.clone())
        .map(|((perform_span, effect), (args, args_span))| {
            let argument = build_effect_argument_expr(args, args_span);
            let effect_span = effect.span;
            let span = span_union(perform_span, span_union(effect_span, args_span));
            Expr::perform(effect, argument, span)
        })
}

/// Packages the effect arguments into a single expression.
fn build_effect_argument_expr(mut args: Vec<Expr>, span: Span) -> Expr {
    match args.len() {
        0 => Expr::literal(
            Literal {
                value: LiteralKind::Unit,
            },
            span,
        ),
        1 => args.pop().unwrap(),
        _ => Expr::literal(
            Literal {
                value: LiteralKind::Tuple { elements: args },
            },
            span,
        ),
    }
}

#[cfg(test)]
#[path = "expr_perform_tests.rs"]
mod tests;
