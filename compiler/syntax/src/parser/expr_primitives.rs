//! Primitive expression parsers with their existing copy boundaries, cuts, decoders, and statement delimiter handling.

use super::{
    delimiter_recovery::closing_delimiter, parse_string_literal_value, range_to_span, CutParserExt,
    Expr, Ident, Literal, LiteralKind, Stmt, SyntaxRecoveryMode, TokenKind,
};
use crate::parser::parse_error::Simple;
use chumsky::{prelude::*, Parser as ChumskyParser};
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
        .then_ignore(closing_parenthesis(syntax_recovery).cut())
}

/// Parses `(expr)` or a tuple of two or more elements.
///
/// The first expression is parsed only once and the following token selects the form.
/// Trying the two forms in turn would parse it twice, doubling the work at every nesting level.
pub(super) fn build_parenthesized_or_tuple<'src, E>(
    expr: &E,
    syntax_recovery: SyntaxRecoveryMode,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let rest = just(TokenKind::Comma)
        .ignore_then(
            expr.clone()
                .separated_by(just(TokenKind::Comma))
                .at_least(1)
                .allow_trailing(),
        )
        .then_ignore(just(TokenKind::RParen));
    just(TokenKind::LParen)
        .ignore_then(expr.clone())
        .then(
            rest.map(Some)
                .or(closing_parenthesis(syntax_recovery).to(None)),
        )
        .map_with_span(|(first, rest), span: Range<usize>| match rest {
            None => first,
            Some(rest) => Expr::literal(
                Literal {
                    value: LiteralKind::Tuple {
                        elements: std::iter::once(first).chain(rest).collect(),
                    },
                },
                range_to_span(span),
            ),
        })
}

fn closing_parenthesis(
    syntax_recovery: SyntaxRecoveryMode,
) -> impl ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Clone {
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
