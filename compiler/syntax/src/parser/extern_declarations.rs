//! Parses extern ABI literals, items, blocks, and declarations. Signatures use no cut, while blocks cut and require at least one item.

use super::{
    delimited_with_cut, parse_string_literal_value, range_to_span, Attribute, CutParserExt, Decl,
    DeclKind, ExternItem, FunctionSignature, TokenKind, Visibility,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

type ExternItemParts = ((Vec<Attribute>, Visibility), FunctionSignature);

pub(super) fn build_abi_literal(
    source: &str,
) -> impl ChumskyParser<TokenKind, String, Error = Simple<TokenKind>> + Clone + '_ {
    just(TokenKind::StringLiteral)
        .map_with_span(move |_, span: Range<usize>| parse_string_literal_value(source, span))
}

pub(super) fn build_extern_item<'src, A, V, S>(
    attr_list: &A,
    visibility: &V,
    extern_fn_signature: &S,
) -> impl ChumskyParser<TokenKind, ExternItem, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    S: ChumskyParser<TokenKind, FunctionSignature, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(visibility.clone())
        .then(extern_fn_signature.clone())
        .then_ignore(just(TokenKind::Semicolon))
        .map_with_span(make_extern_item)
}

pub(super) fn build_extern_block<'src, F>(
    extern_fn_decl: &F,
) -> impl ChumskyParser<TokenKind, Vec<ExternItem>, Error = Simple<TokenKind>> + Clone + 'src
where
    F: ChumskyParser<TokenKind, ExternItem, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(
        TokenKind::LBrace,
        extern_fn_decl.clone().cut().repeated().at_least(1),
        TokenKind::RBrace,
    )
}

pub(super) fn build_extern_declaration<'src, V, A, B, F>(
    visibility: &V,
    abi_literal: A,
    extern_block: &B,
    extern_fn_decl: &F,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    A: ChumskyParser<TokenKind, String, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Vec<ExternItem>, Error = Simple<TokenKind>> + Clone + 'src,
    F: ChumskyParser<TokenKind, ExternItem, Error = Simple<TokenKind>> + Clone + 'src,
{
    visibility
        .clone()
        .then(
            just(TokenKind::KeywordExtern)
                .ignore_then(abi_literal)
                .then(choice((
                    extern_block.clone(),
                    extern_fn_decl.clone().map(|item| vec![item]),
                ))),
        )
        .map_with_span(make_extern_declaration)
}

fn make_extern_item(
    ((attrs, visibility), signature): ExternItemParts,
    span: Range<usize>,
) -> ExternItem {
    ExternItem {
        attrs,
        visibility,
        signature,
        span: range_to_span(span),
    }
}

fn make_extern_declaration(
    (visibility, (abi, functions)): (Visibility, (String, Vec<ExternItem>)),
    span: Range<usize>,
) -> Decl {
    Decl {
        attrs: Vec::new(),
        visibility,
        span: range_to_span(span.clone()),
        kind: DeclKind::Extern {
            abi,
            functions,
            span: range_to_span(span),
        },
    }
}

#[cfg(test)]
#[path = "extern_declarations_tests.rs"]
mod tests;
