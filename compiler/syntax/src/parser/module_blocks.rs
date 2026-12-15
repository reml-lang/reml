//! Parses recursive module blocks into owned nodes. The root parser still controls recursion and alternative order.

use super::module_items::{collect_module_body, ModuleItem};
use super::{
    delimited_with_cut, range_to_span, Attribute, Decl, DeclKind, ModuleDecl, ModulePath, Span,
    TokenKind, Visibility,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

type ModuleBlockParts = ((Visibility, (ModulePath, Span)), Vec<ModuleItem>);

pub(super) fn build_module_block<'src, V, M, R>(
    visibility: &V,
    module_path: M,
    module_item: &R,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    M: ChumskyParser<TokenKind, (ModulePath, Span), Error = Simple<TokenKind>> + Copy + 'src,
    R: ChumskyParser<TokenKind, ModuleItem, Error = Simple<TokenKind>> + Clone + 'src,
{
    visibility
        .clone()
        .then(just(TokenKind::KeywordModule).ignore_then(module_path))
        .then(delimited_with_cut(
            TokenKind::LBrace,
            module_item.clone().repeated(),
            TokenKind::RBrace,
        ))
        .map_with_span(make_module_block)
}
fn make_module_block(
    ((visibility, (path, _)), items): ModuleBlockParts,
    span: Range<usize>,
) -> Decl {
    Decl {
        attrs: Vec::new(),
        visibility,
        span: range_to_span(span.clone()),
        kind: DeclKind::Module(ModuleDecl {
            path,
            body: collect_module_body(items),
            span: range_to_span(span),
        }),
    }
}
pub(super) fn build_attributed_module_block<'src, A, D>(
    attr_list: &A,
    module_block_decl_raw: D,
) -> impl ChumskyParser<TokenKind, ModuleItem, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    D: ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(module_block_decl_raw)
        .map(attach_module_attributes)
        .map(ModuleItem::Decl)
}
fn attach_module_attributes((attrs, mut decl): (Vec<Attribute>, Decl)) -> Decl {
    if !attrs.is_empty() {
        decl.attrs = attrs;
    }
    decl
}

#[cfg(test)]
#[path = "module_blocks_tests.rs"]
mod tests;
