//! Parses trait headers, bodies, and items into owned nodes and lowers supertraits using only the necessary grammar.

use super::ast::TraitItemKind;
use super::{
    range_to_span, Attribute, CutParserExt, Decl, DeclKind, Expr, FunctionSignature, Ident,
    TokenKind, TraitDecl, TraitItem, TraitRef, TypeAnnot, Visibility, WherePredicate,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

type ConstParts = (((bool, Ident), TypeAnnot), Option<Expr>);
type TypeParts = ((Ident, Vec<TraitRef>), Option<TypeAnnot>);
type TraitParts = (
    Visibility,
    (
        (((Ident, Vec<Ident>), Vec<TraitRef>), Vec<WherePredicate>),
        Vec<TraitItem>,
    ),
);

pub(super) fn build_trait_item_body<'src, E, B>(
    expr: &E,
    block_body_parser: &B,
) -> impl ChumskyParser<TokenKind, Option<Expr>, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    choice((
        choice((
            just(TokenKind::Assign).ignore_then(expr.clone()),
            block_body_parser.clone(),
        ))
        .map(Some),
        just(TokenKind::Semicolon).to(None),
    ))
    .or_not()
    .map(|result| result.unwrap_or(None))
}

pub(super) fn build_trait_function_item<'src, A, S, B>(
    attr_list: &A,
    fn_signature: &S,
    trait_item_body: &B,
) -> impl ChumskyParser<TokenKind, TraitItem, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    S: ChumskyParser<TokenKind, FunctionSignature, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Option<Expr>, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(fn_signature.clone())
        .then(trait_item_body.clone())
        .map_with_span(make_trait_function)
}

pub(super) fn build_trait_const_raw<'src, I, T, E>(
    ident: I,
    type_parser: &T,
    expr: &E,
) -> impl ChumskyParser<TokenKind, ConstParts, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    choice((
        just(TokenKind::KeywordConst).to(false),
        just(TokenKind::KeywordComptime)
            .then_ignore(just(TokenKind::KeywordLet))
            .to(true),
    ))
    .then(ident)
    .then_ignore(just(TokenKind::Colon))
    .then(type_parser.clone().cut())
    .then(
        just(TokenKind::Assign)
            .ignore_then(expr.clone().cut())
            .or_not(),
    )
    .then_ignore(just(TokenKind::Semicolon).or_not())
}

pub(super) fn build_trait_const<'src, A, C>(
    attr_list: &A,
    trait_associated_const_raw: C,
) -> impl ChumskyParser<TokenKind, TraitItem, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    C: ChumskyParser<TokenKind, ConstParts, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(trait_associated_const_raw)
        .map_with_span(make_trait_const)
}

pub(super) fn build_trait_associated_bounds<'src, R>(
    trait_reference: &R,
) -> impl ChumskyParser<TokenKind, Vec<TraitRef>, Error = Simple<TokenKind>> + Clone + 'src
where
    R: ChumskyParser<TokenKind, TraitRef, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::Colon)
        .ignore_then(
            trait_reference
                .clone()
                .separated_by(just(TokenKind::Comma))
                .at_least(1),
        )
        .or_not()
        .map(|bounds| bounds.unwrap_or_default())
}

pub(super) fn build_trait_associated_default<'src, T>(
    type_parser: &T,
) -> impl ChumskyParser<TokenKind, Option<TypeAnnot>, Error = Simple<TokenKind>> + Clone + 'src
where
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::Assign)
        .ignore_then(type_parser.clone().cut())
        .or_not()
}

pub(super) fn build_trait_type_raw<'src, I, B, D>(
    ident: I,
    trait_assoc_bounds: B,
    trait_assoc_default: D,
) -> impl ChumskyParser<TokenKind, TypeParts, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    B: ChumskyParser<TokenKind, Vec<TraitRef>, Error = Simple<TokenKind>> + Clone + 'src,
    D: ChumskyParser<TokenKind, Option<TypeAnnot>, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordType)
        .ignore_then(ident)
        .then(trait_assoc_bounds)
        .then(trait_assoc_default)
        .then_ignore(just(TokenKind::Semicolon).or_not())
}

pub(super) fn build_trait_type<'src, A, T>(
    attr_list: &A,
    trait_associated_type_raw: T,
) -> impl ChumskyParser<TokenKind, TraitItem, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeParts, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(trait_associated_type_raw)
        .map_with_span(make_trait_type)
}

pub(super) fn build_trait_item<'src, P, T, C, F>(
    trait_prop: P,
    trait_associated_type: T,
    trait_associated_const: C,
    trait_function_item: F,
) -> impl ChumskyParser<TokenKind, TraitItem, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, TraitItem, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TraitItem, Error = Simple<TokenKind>> + Clone + 'src,
    C: ChumskyParser<TokenKind, TraitItem, Error = Simple<TokenKind>> + Clone + 'src,
    F: ChumskyParser<TokenKind, TraitItem, Error = Simple<TokenKind>> + Clone + 'src,
{
    choice((
        trait_prop,
        trait_associated_type,
        trait_associated_const,
        trait_function_item,
    ))
}

pub(super) fn build_trait_supertraits<'src, R>(
    trait_reference: &R,
) -> impl ChumskyParser<TokenKind, Vec<TraitRef>, Error = Simple<TokenKind>> + Clone + 'src
where
    R: ChumskyParser<TokenKind, TraitRef, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::Colon)
        .ignore_then(
            trait_reference
                .clone()
                .separated_by(just(TokenKind::Comma))
                .at_least(1),
        )
        .or_not()
        .map(|parents| parents.unwrap_or_default())
}

pub(super) fn build_trait_declaration<'src, V, I, G, S, W, T>(
    visibility: &V,
    ident: I,
    parse_generics: &G,
    trait_supertraits: S,
    where_clause: &W,
    trait_item: T,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    G: ChumskyParser<TokenKind, Vec<Ident>, Error = Simple<TokenKind>> + Clone + 'src,
    S: ChumskyParser<TokenKind, Vec<TraitRef>, Error = Simple<TokenKind>> + Clone + 'src,
    W: ChumskyParser<TokenKind, Vec<WherePredicate>, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TraitItem, Error = Simple<TokenKind>> + Clone + 'src,
{
    visibility
        .clone()
        .then(
            just(TokenKind::KeywordTrait)
                .ignore_then(ident)
                .then(parse_generics.clone())
                .then(trait_supertraits)
                .then(where_clause.clone())
                .then(
                    just(TokenKind::LBrace)
                        .ignore_then(trait_item.repeated())
                        .then_ignore(just(TokenKind::RBrace)),
                ),
        )
        .map_with_span(make_trait_declaration)
}

fn make_trait_function(
    ((attrs, signature), body): ((Vec<Attribute>, FunctionSignature), Option<Expr>),
    span: Range<usize>,
) -> TraitItem {
    TraitItem {
        attrs,
        kind: TraitItemKind::Function {
            signature: Box::new(signature),
            default_body: body.map(Box::new),
        },
        span: range_to_span(span),
    }
}

fn make_trait_const(
    (attrs, (((comptime, name), type_annotation), default)): (Vec<Attribute>, ConstParts),
    span: Range<usize>,
) -> TraitItem {
    TraitItem {
        attrs,
        kind: TraitItemKind::AssociatedConst {
            comptime,
            name,
            type_annotation,
            default: default.map(Box::new),
        },
        span: range_to_span(span),
    }
}

fn make_trait_type(
    (attrs, ((name, bounds), default)): (Vec<Attribute>, TypeParts),
    span: Range<usize>,
) -> TraitItem {
    TraitItem {
        attrs,
        kind: TraitItemKind::AssociatedType {
            name,
            bounds,
            default,
        },
        span: range_to_span(span),
    }
}

fn make_trait_declaration(
    (visibility, ((((name, generics), supertraits), mut where_clause), items)): TraitParts,
    span: Range<usize>,
) -> Decl {
    let lowered_supertraits = lower_supertraits(supertraits, &mut where_clause);
    let trait_decl = TraitDecl {
        name,
        generics,
        where_clause: lowered_supertraits,
        items,
        span: range_to_span(span.clone()),
    };
    Decl {
        attrs: Vec::new(),
        visibility,
        span: range_to_span(span),
        kind: DeclKind::Trait(trait_decl),
    }
}

fn lower_supertraits(
    supertraits: Vec<TraitRef>,
    where_clause: &mut Vec<WherePredicate>,
) -> Vec<WherePredicate> {
    let mut lowered_supertraits = supertraits
        .into_iter()
        .map(|trait_ref| WherePredicate::Trait { trait_ref })
        .collect::<Vec<_>>();
    lowered_supertraits.append(where_clause);
    lowered_supertraits
}

#[cfg(test)]
#[path = "trait_declarations_tests.rs"]
mod tests;
