//! Parses top-level defer forms and expressions into owned nodes, preserving cuts and repeated trailing semicolons.

use super::module_items::ModuleItem;
use super::{range_to_span, CutParserExt, Expr, ExprKind, TokenKind};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

fn make_top_level_defer(body: Expr, span: Range<usize>) -> Expr {
    Expr {
        span: range_to_span(span),
        kind: ExprKind::Defer {
            body: Box::new(body),
        },
    }
}

pub(super) fn build_top_level_defer<'src, E>(
    expr: &E,
) -> impl ChumskyParser<TokenKind, ModuleItem, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordDefer)
        .ignore_then(expr.clone().cut())
        .then_ignore(just(TokenKind::Semicolon).repeated())
        .map_with_span(make_top_level_defer)
        .map(ModuleItem::Expr)
}

pub(super) fn build_top_level_expression<'src, E>(
    expr: &E,
) -> impl ChumskyParser<TokenKind, ModuleItem, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    expr.clone()
        .then_ignore(just(TokenKind::Semicolon).repeated())
        .map(ModuleItem::Expr)
}

#[cfg(test)]
#[path = "module_expressions_tests.rs"]
mod tests;
