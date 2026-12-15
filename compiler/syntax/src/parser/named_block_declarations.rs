//! Parses named macro and actor spec blocks, preserving which parameters are required and where the grammar proceeds without a cut.

use super::{
    range_to_span, ActorSpecDecl, Decl, DeclKind, Expr, Ident, MacroDecl, Param, TokenKind,
    Visibility,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

type BlockDeclarationParts = (Visibility, ((Ident, Vec<Param>), Expr));

pub(super) fn build_macro_declaration<'src, V, I, P, B>(
    visibility: &V,
    ident: I,
    params: &P,
    block_body_parser: &B,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    P: ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    visibility
        .clone()
        .then(
            just(TokenKind::KeywordMacro)
                .ignore_then(ident)
                .then(params.clone())
                .then(block_body_parser.clone()),
        )
        .map_with_span(make_macro_declaration)
}

fn make_macro_declaration(
    (visibility, ((name, params), body)): BlockDeclarationParts,
    span: Range<usize>,
) -> Decl {
    Decl {
        attrs: Vec::new(),
        visibility,
        span: range_to_span(span.clone()),
        kind: DeclKind::Macro(MacroDecl {
            name,
            params,
            body,
            span: range_to_span(span),
        }),
    }
}

pub(super) fn build_actor_spec_declaration<'src, V, I, P, B>(
    visibility: &V,
    ident: I,
    params: &P,
    block_body_parser: &B,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    P: ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    visibility
        .clone()
        .then(
            just(TokenKind::KeywordActor)
                .ignore_then(just(TokenKind::KeywordSpec))
                .ignore_then(ident)
                .then(
                    params
                        .clone()
                        .or_not()
                        .map(|params| params.unwrap_or_default()),
                )
                .then(block_body_parser.clone()),
        )
        .map_with_span(make_actor_spec_declaration)
}

fn make_actor_spec_declaration(
    (visibility, ((name, params), body)): BlockDeclarationParts,
    span: Range<usize>,
) -> Decl {
    Decl {
        attrs: Vec::new(),
        visibility,
        span: range_to_span(span.clone()),
        kind: DeclKind::ActorSpec(ActorSpecDecl {
            name,
            params,
            body,
            span: range_to_span(span),
        }),
    }
}

#[cfg(test)]
#[path = "named_block_declarations_tests.rs"]
mod tests;
