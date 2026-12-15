//! Parses value declaration attributes, visibility, and const forms into owned nodes. The existing let and var parsers handle their bodies.

use super::{
    range_to_span, Attribute, CutParserExt, Decl, DeclKind, Expr, Ident, Pattern, PatternKind,
    TokenKind, TypeAnnot, Visibility,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

pub(super) fn build_visible_declaration<'src, A, V, D>(
    attr_list: &A,
    visibility: &V,
    raw_decl: &D,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    D: ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(visibility.clone().then(raw_decl.clone()))
        .map(attach_visible_metadata)
}

pub(super) fn build_attributed_declaration<'src, A, D>(
    attr_list: &A,
    raw_decl: &D,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    D: ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(raw_decl.clone())
        .map(attach_attributes)
}

pub(super) fn build_const_declaration<'src, Q, T, E>(
    qualified_ident: Q,
    type_parser: &T,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    build_const_body(
        qualified_ident,
        type_parser,
        expr,
        just(TokenKind::KeywordConst).to(false),
    )
}

pub(super) fn build_comptime_impl_item<'src, I, T, E>(
    ident: I,
    type_parser: &T,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let head = just(TokenKind::KeywordComptime)
        .then_ignore(just(TokenKind::KeywordLet))
        .to(true);
    build_const_body(ident, type_parser, expr, head)
}

fn build_const_body<'src, I, T, E, H>(
    ident: I,
    type_parser: &T,
    expr: &E,
    head: H,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    H: ChumskyParser<TokenKind, bool, Error = Simple<TokenKind>> + Clone + 'src,
{
    head.then(ident)
        .then_ignore(just(TokenKind::Colon))
        .then(type_parser.clone().cut())
        .then_ignore(just(TokenKind::Assign))
        .then(expr.clone())
        .then_ignore(just(TokenKind::Semicolon).or_not())
        .map_with_span(make_const_declaration)
}

pub(super) fn build_comptime_declaration<'src, I, T, E>(
    ident: I,
    type_parser: &T,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordComptime)
        .then_ignore(just(TokenKind::KeywordLet))
        .ignore_then(ident)
        .then(
            just(TokenKind::Colon)
                .ignore_then(type_parser.clone().cut())
                .or_not(),
        )
        .then_ignore(just(TokenKind::Assign))
        .then(expr.clone())
        .then_ignore(just(TokenKind::Semicolon).or_not())
        .map_with_span(
            |((name, type_annotation), value), span: Range<usize>| Decl {
                attrs: Vec::new(),
                visibility: Visibility::Private,
                span: range_to_span(span),
                kind: DeclKind::Let {
                    comptime: true,
                    pattern: Pattern {
                        span: name.span,
                        kind: PatternKind::Var(name),
                    },
                    value,
                    type_annotation,
                },
            },
        )
}

fn attach_visible_metadata(
    (attrs, (visibility, mut decl)): (Vec<Attribute>, (Visibility, Decl)),
) -> Decl {
    if !attrs.is_empty() {
        decl.attrs = attrs;
    }
    decl.visibility = visibility;
    decl
}

fn attach_attributes((attrs, mut decl): (Vec<Attribute>, Decl)) -> Decl {
    if !attrs.is_empty() {
        decl.attrs = attrs;
    }
    decl
}

fn make_const_declaration(
    (((comptime, name), type_annotation), value): (((bool, Ident), TypeAnnot), Expr),
    span: Range<usize>,
) -> Decl {
    Decl {
        attrs: Vec::new(),
        visibility: Visibility::Private,
        span: range_to_span(span),
        kind: DeclKind::Const {
            comptime,
            name,
            value,
            type_annotation,
        },
    }
}

#[cfg(test)]
#[path = "value_declarations_tests.rs"]
mod tests;
