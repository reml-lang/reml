//! Parses test display names and declarations into owned nodes, preserving the cut at the body.

use super::{
    parse_string_literal_value, range_to_span, Attribute, CutParserExt, Decl, DeclKind, Expr,
    Ident, TestDecl, TokenKind, Visibility,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

type TestParts = (
    (((Vec<Attribute>, Visibility), Ident), Option<String>),
    Expr,
);

/// `test` に続く宣言名と任意の表示名を読み、ヘッダーを閉じるトークンを返す。
pub(super) fn test_header_suffix(
    mut after_keyword: impl Iterator<Item = TokenKind>,
) -> Option<(usize, TokenKind)> {
    if !matches!(
        after_keyword.next()?,
        TokenKind::Identifier
            | TokenKind::KeywordMut
            | TokenKind::KeywordSelf
            | TokenKind::KeywordTest
            | TokenKind::KeywordExpect
            | TokenKind::KeywordRequire
    ) {
        return None;
    }
    match after_keyword.next()? {
        TokenKind::StringLiteral => Some((2, after_keyword.next()?)),
        suffix => Some((1, suffix)),
    }
}

#[derive(Clone, Copy)]
enum Scope {
    Module,
    Test,
    Block,
}

#[derive(Default)]
pub(super) struct TestScopes {
    scopes: Vec<Scope>,
    opening: Option<(usize, Scope)>,
}

impl TestScopes {
    pub(super) fn module_items(&self) -> bool {
        matches!(self.scopes.last(), None | Some(Scope::Module))
    }

    pub(super) fn in_test(&self) -> bool {
        matches!(self.scopes.last(), Some(Scope::Test))
    }

    pub(super) fn advance(
        &mut self,
        index: usize,
        token: TokenKind,
        following: impl Iterator<Item = TokenKind>,
    ) {
        match token {
            TokenKind::KeywordModule if self.module_items() => {
                if let Some(offset) = module_brace_offset(following) {
                    self.opening = Some((index + 1 + offset, Scope::Module));
                }
            }
            TokenKind::KeywordTest if self.module_items() => {
                if let Some((offset, TokenKind::LBrace)) = test_header_suffix(following) {
                    self.opening = Some((index + 1 + offset, Scope::Test));
                }
            }
            TokenKind::LBrace => {
                let scope = if self.in_test() {
                    Scope::Test
                } else {
                    Scope::Block
                };
                let scope = self
                    .opening
                    .take()
                    .filter(|(opening, _)| *opening == index)
                    .map_or(scope, |(_, scope)| scope);
                self.scopes.push(scope);
            }
            TokenKind::RBrace => {
                self.scopes.pop();
            }
            _ => {}
        }
    }
}

fn module_brace_offset(mut following: impl Iterator<Item = TokenKind>) -> Option<usize> {
    let mut offset = 1;
    loop {
        if !matches!(
            following.next()?,
            TokenKind::Identifier
                | TokenKind::UpperIdentifier
                | TokenKind::KeywordTest
                | TokenKind::KeywordExpect
                | TokenKind::KeywordRequire
        ) {
            return None;
        }
        match following.next()? {
            TokenKind::LBrace => return Some(offset),
            TokenKind::Dot => offset += 2,
            _ => return None,
        }
    }
}

pub(super) fn build_test_display_name(
    source: &str,
) -> impl ChumskyParser<TokenKind, String, Error = Simple<TokenKind>> + Clone + '_ {
    just(TokenKind::StringLiteral)
        .map_with_span(move |_, span: Range<usize>| parse_string_literal_value(source, span))
}

pub(super) fn build_test_declaration<'src, A, V, I, D, B>(
    attr_list: &A,
    visibility: &V,
    lower_ident: I,
    test_display_name: D,
    block_body_parser: &B,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    D: ChumskyParser<TokenKind, String, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(visibility.clone())
        .then_ignore(just(TokenKind::KeywordTest))
        .then(lower_ident)
        .then(test_display_name.or_not())
        .then(block_body_parser.clone().cut())
        .map_with_span(make_test_declaration)
}

fn make_test_declaration(
    ((((attrs, visibility), identifier), display_name), body): TestParts,
    span: Range<usize>,
) -> Decl {
    Decl {
        attrs,
        visibility,
        span: range_to_span(span.clone()),
        kind: DeclKind::Test(TestDecl {
            identifier,
            display_name,
            body,
            span: range_to_span(span),
        }),
    }
}

#[cfg(test)]
#[path = "test_declarations_tests.rs"]
mod tests;
