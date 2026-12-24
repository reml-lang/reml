//! Parses block and unsafe expressions and merges owned attributes. The root parser connects the mutually recursive statement grammar.

use super::{expr_primitives::build_statement_with_separators, token_driver::has_line_break};
use super::{range_to_span, Attribute, Expr, ExprKind, Span, Stmt, TokenKind};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

pub(super) fn build_raw_block<'src, S>(
    stmt: &S,
    source: &'src str,
) -> impl ChumskyParser<TokenKind, (Vec<Stmt>, Span), Error = Simple<TokenKind>> + Clone + 'src
where
    S: ChumskyParser<TokenKind, Stmt, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::LBrace)
        .ignore_then(build_statement_with_separators(stmt).repeated())
        .then_ignore(just(TokenKind::RBrace))
        .validate(move |stmts, span: Range<usize>, emit| {
            for pair in stmts.windows(2) {
                let [previous, next] = pair else {
                    unreachable!()
                };
                let next_start = next.span.start as usize;
                if !previous.terminated_with_semicolon
                    && !has_line_break(source, previous.span.end as usize, next_start)
                {
                    emit(Simple::custom(
                        next_start..next_start,
                        "同じ行に並ぶ文は `;` で区切ってください",
                    ));
                }
            }
            (super::let_else::nest(stmts), range_to_span(span))
        })
}

pub(super) fn build_block_expr<'src, A, B>(
    attr_list: &A,
    raw_block: &B,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, (Vec<Stmt>, Span), Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(raw_block.clone())
        .map(|(attrs, (stmts, span))| {
            if attrs.is_empty() {
                Expr::block(stmts, span)
            } else {
                Expr::block_with_attrs(stmts, attrs, span)
            }
        })
        .boxed()
}

pub(super) fn build_unsafe_expr<'src, A, B>(
    attr_list: &A,
    block_expr: &B,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then_ignore(just(TokenKind::KeywordUnsafe))
        .then(block_expr.clone())
        .map_with_span(|(leading_attrs, body), span: Range<usize>| Expr {
            span: range_to_span(span),
            kind: ExprKind::Unsafe {
                body: Box::new(merge_unsafe_attrs(leading_attrs, body)),
            },
        })
}

fn merge_unsafe_attrs(leading_attrs: Vec<Attribute>, body: Expr) -> Expr {
    if leading_attrs.is_empty() {
        body
    } else {
        let body_span = body.span;
        match body.kind {
            ExprKind::Block {
                comptime,
                attrs,
                statements,
                defers,
            } => {
                let mut merged_attrs = leading_attrs;
                merged_attrs.extend(attrs);
                Expr {
                    span: body_span,
                    kind: ExprKind::Block {
                        comptime,
                        attrs: merged_attrs,
                        statements,
                        defers,
                    },
                }
            }
            _ => body,
        }
    }
}

#[cfg(test)]
#[path = "expr_blocks_tests.rs"]
mod tests;
