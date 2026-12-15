//! Parses structs and enums into owned nodes, preserving shared record field cuts and clones and the cut-free enum tuple grammar.

use super::{
    delimited_with_cut, range_to_span, Attribute, CutParserExt, Decl, DeclKind, EnumDecl,
    EnumVariant, Expr, Ident, StructDecl, TokenKind, TypeAnnot, TypeRecordField, TypeTupleElement,
    VariantPayload, Visibility,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

type DeclarationName = (Ident, Vec<Ident>);

fn build_struct_body<'src, F>(
    struct_field: F,
) -> impl ChumskyParser<TokenKind, Vec<TypeRecordField>, Error = Simple<TokenKind>> + Clone + 'src
where
    F: ChumskyParser<TokenKind, TypeRecordField, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(
        TokenKind::LBrace,
        struct_field
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing()
            .or_not()
            .map(|fields| fields.unwrap_or_default()),
        TokenKind::RBrace,
    )
}

fn build_struct_declaration_body<'src, B>(
    struct_body: &B,
) -> impl ChumskyParser<TokenKind, (Vec<TypeRecordField>, bool), Error = Simple<TokenKind>> + Clone + 'src
where
    B: ChumskyParser<TokenKind, Vec<TypeRecordField>, Error = Simple<TokenKind>> + Clone + 'src,
{
    choice((
        struct_body.clone().map(|fields| (fields, false)),
        just(TokenKind::Semicolon).to((Vec::new(), true)),
    ))
}

fn build_struct_declaration<'src, V, N, B>(
    visibility: &V,
    type_decl_name: &N,
    struct_decl_body: B,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    N: ChumskyParser<TokenKind, DeclarationName, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, (Vec<TypeRecordField>, bool), Error = Simple<TokenKind>>
        + Clone
        + 'src,
{
    visibility
        .clone()
        .then(
            just(TokenKind::KeywordStruct)
                .ignore_then(type_decl_name.clone())
                .then(struct_decl_body),
        )
        .then_ignore(just(TokenKind::Semicolon).or_not())
        .map_with_span(make_struct_declaration)
}

fn build_enum_labeled_element<'src, I, T>(
    ident: I,
    type_parser: &T,
) -> impl ChumskyParser<TokenKind, TypeTupleElement, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    ident
        .then_ignore(just(TokenKind::Colon))
        .then(type_parser.clone())
        .map(|(label, ty)| TypeTupleElement {
            label: Some(label),
            ty,
        })
}

fn build_enum_element<'src, L, T>(
    enum_tuple_element_labeled: L,
    type_parser: &T,
) -> impl ChumskyParser<TokenKind, TypeTupleElement, Error = Simple<TokenKind>> + Clone + 'src
where
    L: ChumskyParser<TokenKind, TypeTupleElement, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    choice((
        enum_tuple_element_labeled,
        type_parser
            .clone()
            .map(|ty| TypeTupleElement { label: None, ty }),
    ))
}

fn build_enum_record_payload<'src, F>(
    enum_record_field: F,
) -> impl ChumskyParser<TokenKind, VariantPayload, Error = Simple<TokenKind>> + Clone + 'src
where
    F: ChumskyParser<TokenKind, TypeRecordField, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(
        TokenKind::LBrace,
        enum_record_field
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RBrace,
    )
    .map(|fields| VariantPayload::Record { fields })
}

fn build_enum_tuple_payload<'src, E>(
    enum_tuple_element: E,
) -> impl ChumskyParser<TokenKind, VariantPayload, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, TypeTupleElement, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(
        TokenKind::LParen,
        enum_tuple_element
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RParen,
    )
    .map(|elements| VariantPayload::Tuple { elements })
}

fn build_enum_payload<'src, R, T>(
    enum_variant_record_payload: R,
    enum_variant_tuple_payload: T,
) -> impl ChumskyParser<TokenKind, VariantPayload, Error = Simple<TokenKind>> + Clone + 'src
where
    R: ChumskyParser<TokenKind, VariantPayload, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, VariantPayload, Error = Simple<TokenKind>> + Clone + 'src,
{
    choice((enum_variant_record_payload, enum_variant_tuple_payload))
}

fn build_enum_variant<'src, I, P>(
    ident: I,
    enum_variant_payload: &P,
) -> impl ChumskyParser<TokenKind, EnumVariant, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    P: ChumskyParser<TokenKind, VariantPayload, Error = Simple<TokenKind>> + Clone + 'src,
{
    ident
        .then(enum_variant_payload.clone().or_not())
        .map_with_span(|(name, payload), span: Range<usize>| EnumVariant {
            name,
            payload,
            span: range_to_span(span),
        })
}

fn build_enum_separator(
) -> impl ChumskyParser<TokenKind, TokenKind, Error = Simple<TokenKind>> + Clone {
    just(TokenKind::Bar).or(just(TokenKind::Comma))
}

fn build_enum_variant_list<'src, V, S>(
    enum_variant: &V,
    enum_variant_sep: S,
) -> impl ChumskyParser<TokenKind, Vec<EnumVariant>, Error = Simple<TokenKind>> + Clone + 'src
where
    V: ChumskyParser<TokenKind, EnumVariant, Error = Simple<TokenKind>> + Clone + 'src,
    S: ChumskyParser<TokenKind, TokenKind, Error = Simple<TokenKind>> + Clone + 'src,
{
    enum_variant
        .clone()
        .separated_by(enum_variant_sep)
        .allow_trailing()
        .at_least(1)
}

fn build_enum_variants<'src, L>(
    enum_variant_list: L,
) -> impl ChumskyParser<TokenKind, Vec<EnumVariant>, Error = Simple<TokenKind>> + Clone + 'src
where
    L: ChumskyParser<TokenKind, Vec<EnumVariant>, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::Bar)
        .ignore_then(enum_variant_list.clone())
        .or(enum_variant_list)
}

fn build_enum_declaration<'src, V, N, E>(
    visibility: &V,
    type_decl_name: &N,
    enum_variants: E,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    N: ChumskyParser<TokenKind, DeclarationName, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Vec<EnumVariant>, Error = Simple<TokenKind>> + Clone + 'src,
{
    visibility
        .clone()
        .then(
            just(TokenKind::KeywordEnum)
                .ignore_then(type_decl_name.clone())
                .then_ignore(just(TokenKind::Assign))
                .then(enum_variants),
        )
        .map_with_span(make_enum_declaration)
}

fn make_struct_declaration(
    (visibility, ((name, generics), (fields, _has_semicolon))): (
        Visibility,
        (DeclarationName, (Vec<TypeRecordField>, bool)),
    ),
    span: Range<usize>,
) -> Decl {
    Decl {
        attrs: Vec::new(),
        visibility,
        span: range_to_span(span.clone()),
        kind: DeclKind::Struct(StructDecl {
            name,
            generics,
            fields,
            span: range_to_span(span),
        }),
    }
}

fn make_enum_declaration(
    (visibility, ((name, generics), variants)): (Visibility, (DeclarationName, Vec<EnumVariant>)),
    span: Range<usize>,
) -> Decl {
    Decl {
        attrs: Vec::new(),
        visibility,
        span: range_to_span(span.clone()),
        kind: DeclKind::Enum(EnumDecl {
            name,
            generics,
            variants,
            span: range_to_span(span),
        }),
    }
}

pub(super) fn build_nominal_declarations<'src, I, N, T, E, V, A>(
    ident: I,
    type_decl_name: &N,
    type_parser: &T,
    expr: &E,
    visibility: &V,
    attr_list: &A,
) -> (
    impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
    impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
)
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    N: ChumskyParser<TokenKind, DeclarationName, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
{
    let struct_field =
        super::type_declarations::build_record_declaration_field(ident, type_parser, expr);
    let struct_body = build_struct_body(struct_field).boxed();
    let struct_decl_body = build_struct_declaration_body(&struct_body);
    let struct_decl_raw = build_struct_declaration(visibility, type_decl_name, struct_decl_body);
    let struct_decl =
        super::value_declarations::build_attributed_declaration(attr_list, &struct_decl_raw);
    let enum_tuple_element_labeled = build_enum_labeled_element(ident, type_parser);
    let enum_tuple_element = build_enum_element(enum_tuple_element_labeled, type_parser);
    let enum_record_field =
        super::type_declarations::build_record_declaration_field(ident, type_parser, expr);
    let enum_variant_record_payload = build_enum_record_payload(enum_record_field);
    let enum_variant_tuple_payload = build_enum_tuple_payload(enum_tuple_element);
    let enum_variant_payload =
        build_enum_payload(enum_variant_record_payload, enum_variant_tuple_payload).boxed();
    let enum_variant = build_enum_variant(ident, &enum_variant_payload);
    let enum_variant_sep = build_enum_separator();
    let enum_variant_list = build_enum_variant_list(&enum_variant, enum_variant_sep).boxed();
    let enum_variants = build_enum_variants(enum_variant_list);
    let enum_decl_raw = build_enum_declaration(visibility, type_decl_name, enum_variants);
    let enum_decl =
        super::value_declarations::build_attributed_declaration(attr_list, &enum_decl_raw);
    (struct_decl, enum_decl)
}

#[cfg(test)]
#[path = "nominal_declarations_tests.rs"]
mod tests;
