//! Primitive expression parsers with their existing copy boundaries, cuts, decoders, and statement delimiter handling.

use super::{
    delimiter_recovery::closing_delimiter, parse_string_literal_value, CutParserExt, Expr, Ident,
    Stmt, SyntaxRecoveryMode, TokenKind,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

pub(super) fn build_identifier_expression<'src, I>(
    ident_for_expr: I,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Copy + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    ident_for_expr.map(Expr::identifier)
}

pub(super) fn build_parenthesized_expression<'src, E>(
    expr: &E,
    syntax_recovery: SyntaxRecoveryMode,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::LParen)
        .ignore_then(expr.clone().cut())
        .then_ignore(
            closing_delimiter(
                TokenKind::RParen,
                &[
                    TokenKind::RBrace,
                    TokenKind::RBracket,
                    TokenKind::KeywordFn,
                    TokenKind::KeywordPub,
                    TokenKind::EndOfFile,
                ],
                syntax_recovery,
            )
            .cut(),
        )
}

pub(super) fn build_string_value<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, String, Error = Simple<TokenKind>> + Copy + 'src {
    just(TokenKind::StringLiteral)
        .map_with_span(move |_, span: Range<usize>| parse_string_literal_value(source, span))
}

pub(super) fn build_statement_with_separators<'src, S>(
    stmt: &S,
) -> impl ChumskyParser<TokenKind, Stmt, Error = Simple<TokenKind>> + Clone + 'src
where
    S: ChumskyParser<TokenKind, Stmt, Error = Simple<TokenKind>> + Clone + 'src,
{
    stmt.clone()
        .then(
            just(TokenKind::Semicolon)
                .repeated()
                .at_least(1)
                .ignored()
                .or_not(),
        )
        .map(|(mut statement, semicolons)| {
            statement.terminated_with_semicolon = semicolons.is_some();
            statement
        })
}

#[cfg(test)]
#[path = "expr_primitives_tests.rs"]
mod tests;
