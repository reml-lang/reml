//! Builds function and method bodies from the assignment target, statement list, and body parsers.

use super::{build_stmt_parser, Expr, Ident, Param, Pattern, Stmt, TokenKind, TypeAnnot};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};

pub(super) fn build_statement_block<'src, S>(
    stmt: S,
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    S: ChumskyParser<TokenKind, Stmt, Error = Simple<TokenKind>> + Clone + 'src,
{
    super::expr_blocks::build_raw_block(&stmt, source)
        .map(|(statements, span)| Expr::block(statements, span))
        .boxed()
}

pub(super) fn build_function_body<'src, E, B>(
    expr: &E,
    block_body_parser: &B,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    choice((
        just(TokenKind::Assign).ignore_then(expr.clone()),
        block_body_parser.clone(),
    ))
}

pub(super) fn build_block_body<'src, S, E, P, L, A, T>(
    source: &'src str,
    line_starts: &'src [usize],
    assign_target: S,
    expr: &E,
    pattern_for_block: &P,
    lower_ident: L,
    params: &A,
    type_parser: &T,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    S: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    L: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + 'src,
    A: ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    let stmt = build_stmt_parser(
        expr.clone(),
        pattern_for_block.clone(),
        lower_ident,
        params.clone(),
        type_parser.clone(),
        assign_target,
        line_starts,
    )
    .boxed();
    build_statement_block(stmt, source)
}

#[cfg(test)]
#[path = "function_bodies_tests.rs"]
mod tests;
