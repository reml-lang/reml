//! Parses effect declarations and operations into owned nodes, preserving keyword rules, cuts, and rejection of empty bodies.

use super::{
    delimited_with_cut, range_to_span, Attribute, CutParserExt, EffectDecl, Ident, OperationDecl,
    TokenKind, TypeAnnot,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

type OperationParts = ((Vec<Attribute>, Ident), Option<TypeAnnot>);
type EffectDetail = Option<(Ident, Vec<OperationDecl>)>;

pub(super) fn build_operation_name<'src, I, K>(
    ident: I,
    thread_keyword_ident: K,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    K: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
{
    ident.or(thread_keyword_ident)
}

fn make_operation(((attrs, name), signature): OperationParts, span: Range<usize>) -> OperationDecl {
    OperationDecl {
        attrs,
        name,
        signature,
        span: range_to_span(span),
    }
}

pub(super) fn build_operation<'src, A, K, N, T>(
    attr_list: &A,
    operation_keyword: K,
    effect_operation_name: N,
    type_parser: &T,
) -> impl ChumskyParser<TokenKind, OperationDecl, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    K: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Clone + 'src,
    N: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then_ignore(operation_keyword)
        .then(effect_operation_name)
        .then(
            just(TokenKind::Colon)
                .ignore_then(type_parser.clone().cut())
                .or_not(),
        )
        .map_with_span(make_operation)
}

pub(super) fn build_effect_body<'src, O>(
    effect_operation: O,
) -> impl ChumskyParser<TokenKind, Vec<OperationDecl>, Error = Simple<TokenKind>> + Clone + 'src
where
    O: ChumskyParser<TokenKind, OperationDecl, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(
        TokenKind::LBrace,
        effect_operation.repeated().at_least(1),
        TokenKind::RBrace,
    )
}

fn make_effect_declaration(
    (name, detail): (Ident, EffectDetail),
    span: Range<usize>,
) -> EffectDecl {
    let (tag, operations) = match detail {
        Some((tag, operations)) => (Some(tag), operations),
        None => (None, Vec::new()),
    };
    EffectDecl {
        attrs: Vec::new(),
        span: range_to_span(span.clone()),
        name,
        tag,
        operations,
    }
}

pub(super) fn build_effect_declaration<'src, I, B>(
    ident: I,
    effect_body: &B,
) -> impl ChumskyParser<TokenKind, EffectDecl, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    B: ChumskyParser<TokenKind, Vec<OperationDecl>, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordEffect)
        .ignore_then(ident)
        .then(
            just(TokenKind::Colon)
                .ignore_then(ident.try_map(super::declaration_leaves::reject_mut_effect))
                .then(effect_body.clone())
                .or_not(),
        )
        .map_with_span(make_effect_declaration)
}

pub(super) fn build_attributed_effect<'src, A, D>(
    attr_list: &A,
    effect_decl_raw: D,
) -> impl ChumskyParser<TokenKind, EffectDecl, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    D: ChumskyParser<TokenKind, EffectDecl, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(effect_decl_raw)
        .map(attach_effect_attributes)
}

fn attach_effect_attributes((attrs, mut effect): (Vec<Attribute>, EffectDecl)) -> EffectDecl {
    effect.attrs = attrs;
    effect
}

#[cfg(test)]
#[path = "effect_declarations_tests.rs"]
mod tests;
