//! Parses function-style and value-binding forms of `let` and builds their AST nodes.

use super::{
    range_to_span, CutParserExt, Decl, DeclKind, Expr, ExprKind, Ident, Param, Pattern,
    PatternKind, Span, TokenKind, TypeAnnot, Visibility,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

pub(super) fn build_let_decl_parser<P, Q, R, S, T>(
    pattern_var: Q,
    lower_ident: S,
    params: T,
    type_parser: R,
    expr: P,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone,
    Q: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone,
    R: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone,
    S: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone,
    T: ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone,
{
    let let_fn_decl = build_let_function_decl(lower_ident, params, &type_parser, &expr);
    let let_decl = build_let_binding_decl(pattern_var, type_parser, expr);
    choice((let_fn_decl, let_decl))
}

fn build_let_function_decl<P, R, S, T>(
    lower_ident: S,
    params: T,
    type_parser: &R,
    expr: &P,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone,
    R: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone,
    S: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone,
    T: ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone,
{
    just(TokenKind::KeywordLet)
        .ignore_then(lower_ident)
        .then(params)
        .then(
            just(TokenKind::Arrow)
                .ignore_then(type_parser.clone().cut())
                .or_not(),
        )
        .then_ignore(just(TokenKind::Assign))
        .then(expr.clone())
        .map_with_span(|(((name, params), ret_type), body), span: Range<usize>| {
            make_let_function_decl(name, params, ret_type, body, span)
        })
}

fn build_let_binding_decl<P, Q, R>(
    pattern_var: Q,
    type_parser: R,
    expr: P,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone,
    Q: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone,
    R: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone,
{
    just(TokenKind::KeywordLet)
        .ignore_then(pattern_var)
        .then(just(TokenKind::Colon).ignore_then(type_parser).or_not())
        .then_ignore(just(TokenKind::Assign))
        .then(expr)
        .map_with_span(|((pattern, ty), value), span: Range<usize>| Decl {
            attrs: Vec::new(),
            visibility: Visibility::Private,
            kind: DeclKind::Let {
                comptime: false,
                pattern,
                value,
                type_annotation: ty,
            },
            span: range_to_span(span),
        })
}

fn make_let_function_decl(
    name: Ident,
    params: Vec<Param>,
    ret_type: Option<TypeAnnot>,
    body: Expr,
    span: Range<usize>,
) -> Decl {
    let lambda_span = Span::new(name.span.start, body.span().end);
    let lambda = Expr {
        span: lambda_span,
        kind: ExprKind::Lambda {
            params,
            ret_type,
            body: Box::new(body),
        },
    };
    let pattern = Pattern {
        span: name.span,
        kind: PatternKind::Var(name),
    };
    Decl {
        attrs: Vec::new(),
        visibility: Visibility::Private,
        kind: DeclKind::Let {
            comptime: false,
            pattern,
            value: lambda,
            type_annotation: None,
        },
        span: range_to_span(span),
    }
}

/// The `var` binding uses a single parser that takes the same three subparsers by value in order.
pub(super) fn build_var_decl_parser<P, Q, R>(
    pattern_var: Q,
    type_parser: R,
    expr: P,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone,
    Q: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone,
    R: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone,
{
    just(TokenKind::KeywordVar)
        .ignore_then(pattern_var)
        .then(just(TokenKind::Colon).ignore_then(type_parser).or_not())
        .then_ignore(just(TokenKind::Assign))
        .then(expr)
        .map_with_span(|((pattern, ty), value), span: Range<usize>| Decl {
            attrs: Vec::new(),
            visibility: Visibility::Private,
            kind: DeclKind::Var {
                pattern,
                value,
                type_annotation: ty,
            },
            span: range_to_span(span),
        })
}

#[cfg(test)]
#[path = "binding_declarations_tests.rs"]
mod tests;
