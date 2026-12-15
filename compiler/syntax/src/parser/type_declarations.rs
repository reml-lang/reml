//! Parses record, sum, alias, and newtype declarations into owned nodes, preserving alternative order and their distinct syntax.

use super::{
    delimited_with_cut, range_to_span, Attribute, CutParserExt, Decl, DeclKind, Expr, Ident, Span,
    TokenKind, TypeAnnot, TypeDecl, TypeDeclBody, TypeDeclVariant, TypeDeclVariantPayload,
    TypeRecordField, TypeTupleElement, Visibility,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

type TypeDeclarationName = (Ident, Vec<Ident>);
type TypeDeclarationBody = (TypeDeclBody, Span);

enum RecordDeclItem {
    Field(Box<TypeRecordField>),
    Rest,
}

pub(super) fn build_type_declaration_name<'src, I, G>(
    ident: I,
    parse_generics: &G,
) -> impl ChumskyParser<TokenKind, TypeDeclarationName, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    G: ChumskyParser<TokenKind, Vec<Ident>, Error = Simple<TokenKind>> + Clone + 'src,
{
    ident
        .then(parse_generics.clone())
        .map(|(name, generics)| (name, generics))
}

pub(super) fn build_record_declaration_field<'src, I, T, E>(
    ident: I,
    type_parser: &T,
    expr: &E,
) -> impl ChumskyParser<TokenKind, TypeRecordField, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    ident
        .then_ignore(just(TokenKind::Colon))
        .then(type_parser.clone().cut())
        .then(
            just(TokenKind::Assign)
                .ignore_then(expr.clone().cut())
                .or_not(),
        )
        .map(|((label, ty), default_expr)| TypeRecordField {
            label,
            ty,
            default_expr,
        })
}

fn build_record_declaration_rest(
) -> impl ChumskyParser<TokenKind, RecordDeclItem, Error = Simple<TokenKind>> + Clone {
    just(TokenKind::DotDot).map(|_| RecordDeclItem::Rest)
}

fn build_record_declaration_body<'src, F, R>(
    record_decl_field: &F,
    record_decl_rest: R,
) -> impl ChumskyParser<TokenKind, TypeDeclVariantPayload, Error = Simple<TokenKind>> + Clone + 'src
where
    F: ChumskyParser<TokenKind, TypeRecordField, Error = Simple<TokenKind>> + Clone + 'src,
    R: ChumskyParser<TokenKind, RecordDeclItem, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(
        TokenKind::LBrace,
        choice((
            record_decl_field
                .clone()
                .map(|field| RecordDeclItem::Field(Box::new(field))),
            record_decl_rest,
        ))
        .cut()
        .separated_by(just(TokenKind::Comma))
        .allow_trailing(),
        TokenKind::RBrace,
    )
    .map(make_record_payload)
}

fn build_sum_labeled_element<'src, I, T>(
    ident: I,
    type_parser: &T,
) -> impl ChumskyParser<TokenKind, TypeTupleElement, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    ident
        .then_ignore(just(TokenKind::Colon))
        .then(type_parser.clone().cut())
        .map(|(label, ty)| TypeTupleElement {
            label: Some(label),
            ty,
        })
}

fn build_sum_element<'src, L, T>(
    sum_tuple_element_labeled: L,
    type_parser: &T,
) -> impl ChumskyParser<TokenKind, TypeTupleElement, Error = Simple<TokenKind>> + Clone + 'src
where
    L: ChumskyParser<TokenKind, TypeTupleElement, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    choice((
        sum_tuple_element_labeled,
        type_parser
            .clone()
            .map(|ty| TypeTupleElement { label: None, ty }),
    ))
}

fn build_sum_tuple_payload<'src, P>(
    sum_tuple_element: P,
) -> impl ChumskyParser<TokenKind, TypeDeclVariantPayload, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, TypeTupleElement, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(
        TokenKind::LParen,
        sum_tuple_element
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RParen,
    )
    .map(|elements| TypeDeclVariantPayload::Tuple { elements })
}

fn build_sum_payload<'src, R, P>(
    record_decl_body: &R,
    sum_variant_tuple_payload: P,
) -> impl ChumskyParser<TokenKind, TypeDeclVariantPayload, Error = Simple<TokenKind>> + Clone + 'src
where
    R: ChumskyParser<TokenKind, TypeDeclVariantPayload, Error = Simple<TokenKind>> + Clone + 'src,
    P: ChumskyParser<TokenKind, TypeDeclVariantPayload, Error = Simple<TokenKind>> + Clone + 'src,
{
    choice((record_decl_body.clone(), sum_variant_tuple_payload))
}

fn build_sum_variant_without_bar<'src, I, P>(
    ident: I,
    sum_variant_payload: P,
) -> impl ChumskyParser<TokenKind, TypeDeclVariant, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    P: ChumskyParser<TokenKind, TypeDeclVariantPayload, Error = Simple<TokenKind>> + Clone + 'src,
{
    ident
        .then(sum_variant_payload.or_not())
        .map_with_span(|(name, payload), span: Range<usize>| TypeDeclVariant {
            name,
            payload,
            span: range_to_span(span),
        })
}

fn build_sum_variant<'src, P>(
    sum_variant_no_bar: &P,
) -> impl ChumskyParser<TokenKind, TypeDeclVariant, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, TypeDeclVariant, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::Bar).ignore_then(sum_variant_no_bar.clone())
}

fn build_sum_body<'src, V, N>(
    sum_variant: &V,
    sum_variant_no_bar: &N,
) -> impl ChumskyParser<TokenKind, Vec<TypeDeclVariant>, Error = Simple<TokenKind>> + Clone + 'src
where
    V: ChumskyParser<TokenKind, TypeDeclVariant, Error = Simple<TokenKind>> + Clone + 'src,
    N: ChumskyParser<TokenKind, TypeDeclVariant, Error = Simple<TokenKind>> + Clone + 'src,
{
    choice((
        sum_variant.clone().repeated().at_least(1),
        sum_variant_no_bar
            .clone()
            .then(sum_variant.clone().repeated().at_least(1).map(|tail| tail))
            .map(make_sum_variants),
    ))
}

fn build_alias_body<'src, T>(
    type_parser: &T,
) -> impl ChumskyParser<TokenKind, TypeDeclarationBody, Error = Simple<TokenKind>> + Clone + 'src
where
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::Assign)
        .map_with_span(|_, span: Range<usize>| span)
        .then(type_parser.clone().cut())
        .map_with_span(|(assign_span, ty), span: Range<usize>| {
            (
                TypeDeclBody::Alias { ty },
                range_to_span(assign_span.start..span.end),
            )
        })
}

fn build_default_body<'src, T, S>(
    type_parser: &T,
    sum_body: &S,
) -> impl ChumskyParser<TokenKind, TypeDeclarationBody, Error = Simple<TokenKind>> + Clone + 'src
where
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    S: ChumskyParser<TokenKind, Vec<TypeDeclVariant>, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::Assign)
        .map_with_span(|_, span: Range<usize>| span)
        .then(choice((
            just(TokenKind::KeywordNew)
                .ignore_then(type_parser.clone().cut())
                .map(|ty| TypeDeclBody::Newtype { ty }),
            sum_body
                .clone()
                .map(|variants| TypeDeclBody::Sum { variants }),
            type_parser.clone().map(|ty| TypeDeclBody::Alias { ty }),
        )))
        .map_with_span(|(assign_span, body), span: Range<usize>| {
            (body, range_to_span(assign_span.start..span.end))
        })
}

fn build_alias_declaration<'src, V, N, B>(
    visibility: &V,
    type_decl_name: &N,
    type_decl_body_alias: B,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    N: ChumskyParser<TokenKind, TypeDeclarationName, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, TypeDeclarationBody, Error = Simple<TokenKind>> + Clone + 'src,
{
    visibility
        .clone()
        .then(
            just(TokenKind::KeywordType)
                .ignore_then(just(TokenKind::KeywordAlias))
                .ignore_then(type_decl_name.clone())
                .then(type_decl_body_alias),
        )
        .map_with_span(make_alias_declaration)
}

fn build_plain_declaration<'src, V, N, B>(
    visibility: &V,
    type_decl_name: &N,
    type_decl_body_default: B,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    N: ChumskyParser<TokenKind, TypeDeclarationName, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, TypeDeclarationBody, Error = Simple<TokenKind>> + Clone + 'src,
{
    visibility
        .clone()
        .then(
            just(TokenKind::KeywordType)
                .ignore_then(type_decl_name.clone())
                .then(type_decl_body_default.or_not()),
        )
        .map_with_span(make_plain_declaration)
}

fn build_combined_declarations<'src, A, P>(
    type_alias_decl_raw: A,
    type_decl_raw: P,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
    P: ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
{
    choice((type_alias_decl_raw, type_decl_raw)).then_ignore(just(TokenKind::Semicolon).or_not())
}

fn make_record_payload(items: Vec<RecordDeclItem>) -> TypeDeclVariantPayload {
    let mut fields = Vec::new();
    let mut has_rest = false;
    for item in items {
        match item {
            RecordDeclItem::Field(field) => fields.push(*field),
            RecordDeclItem::Rest => has_rest = true,
        }
    }
    TypeDeclVariantPayload::Record { fields, has_rest }
}

fn make_sum_variants(
    (head, mut tail): (TypeDeclVariant, Vec<TypeDeclVariant>),
) -> Vec<TypeDeclVariant> {
    let mut variants = Vec::with_capacity(tail.len() + 1);
    variants.push(head);
    variants.append(&mut tail);
    variants
}

fn make_alias_declaration(
    (visibility, ((name, generics), (body, body_span))): (
        Visibility,
        (TypeDeclarationName, TypeDeclarationBody),
    ),
    span: Range<usize>,
) -> Decl {
    Decl {
        attrs: Vec::new(),
        visibility,
        span: range_to_span(span.clone()),
        kind: DeclKind::Type {
            decl: TypeDecl {
                name,
                generics,
                body: Some(body),
                span: range_to_span(span),
                body_span: Some(body_span),
            },
        },
    }
}

fn make_plain_declaration(
    (visibility, ((name, generics), body)): (
        Visibility,
        (TypeDeclarationName, Option<TypeDeclarationBody>),
    ),
    span: Range<usize>,
) -> Decl {
    let (body, body_span) = body
        .map(|(body, body_span)| (Some(body), Some(body_span)))
        .unwrap_or((None, None));
    Decl {
        attrs: Vec::new(),
        visibility,
        span: range_to_span(span.clone()),
        kind: DeclKind::Type {
            decl: TypeDecl {
                name,
                generics,
                body,
                span: range_to_span(span),
                body_span,
            },
        },
    }
}

pub(super) fn build_type_declarations<'src, I, N, T, E, V, A>(
    ident: I,
    type_decl_name: &N,
    type_parser: &T,
    expr: &E,
    visibility: &V,
    attr_list: &A,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    N: ChumskyParser<TokenKind, TypeDeclarationName, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
{
    let record_decl_field = build_record_declaration_field(ident, type_parser, expr);
    let record_decl_rest = build_record_declaration_rest();
    // Bound the concrete combinator types before sharing and composing grammar parts.
    let record_decl_body =
        build_record_declaration_body(&record_decl_field, record_decl_rest).boxed();
    let sum_tuple_element_labeled = build_sum_labeled_element(ident, type_parser);
    let sum_tuple_element = build_sum_element(sum_tuple_element_labeled, type_parser);
    let sum_variant_tuple_payload = build_sum_tuple_payload(sum_tuple_element);
    let sum_variant_payload =
        build_sum_payload(&record_decl_body, sum_variant_tuple_payload).boxed();
    let sum_variant_no_bar = build_sum_variant_without_bar(ident, sum_variant_payload);
    let sum_variant = build_sum_variant(&sum_variant_no_bar);
    let sum_body = build_sum_body(&sum_variant, &sum_variant_no_bar).boxed();
    let type_decl_body_alias = build_alias_body(type_parser);
    let type_decl_body_default = build_default_body(type_parser, &sum_body);
    let type_alias_decl_raw =
        build_alias_declaration(visibility, type_decl_name, type_decl_body_alias);
    let type_decl_raw = build_plain_declaration(visibility, type_decl_name, type_decl_body_default);
    let type_decl_raw = build_combined_declarations(type_alias_decl_raw, type_decl_raw).boxed();
    super::value_declarations::build_attributed_declaration(attr_list, &type_decl_raw)
}

#[cfg(test)]
#[path = "type_declarations_tests.rs"]
mod tests;
