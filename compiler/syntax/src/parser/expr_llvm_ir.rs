//! Parses LLVM IR expressions into owned nodes. Type and expression parsers are borrowed at the existing clone sites.

use super::{
    delimited_with_cut, range_to_span, CutParserExt, Expr, ExprKind, Ident, LlvmIrExpr, TokenKind,
    TypeAnnot,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

fn build_llvm_ir_ident<'src, I>(
    lower_ident: I,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    lower_ident.try_map(|ident, span| {
        if ident.name == "llvm_ir" {
            Ok(ident)
        } else {
            Err(Simple::expected_input_found(span, Vec::new(), None))
        }
    })
}

fn build_llvm_ir_inputs<'src, I, E>(
    lower_ident: I,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Vec<Expr>, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    lower_ident
        .try_map(|ident, span| {
            if ident.name == "inputs" {
                Ok(())
            } else {
                Err(Simple::expected_input_found(span, Vec::new(), None))
            }
        })
        .ignore_then(delimited_with_cut(
            TokenKind::LParen,
            expr.clone()
                .separated_by(just(TokenKind::Comma))
                .allow_trailing()
                .or_not()
                .map(|inputs| inputs.unwrap_or_default()),
            TokenKind::RParen,
        ))
}

pub(super) fn build_llvm_ir<'src, I, S, T, E>(
    lower_ident: I,
    string_literal_value: S,
    type_parser_for_expr: &T,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    S: ChumskyParser<TokenKind, String, Error = Simple<TokenKind>> + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let llvm_ir_ident = build_llvm_ir_ident(lower_ident);

    let llvm_ir_inputs = build_llvm_ir_inputs(lower_ident, expr);

    llvm_ir_ident
        .then_ignore(just(TokenKind::Not))
        .then(delimited_with_cut(
            TokenKind::LParen,
            type_parser_for_expr.clone().cut(),
            TokenKind::RParen,
        ))
        .then(
            just(TokenKind::LBrace)
                .ignore_then(string_literal_value)
                .then(just(TokenKind::Comma).ignore_then(llvm_ir_inputs).or_not())
                .then_ignore(just(TokenKind::RBrace).cut()),
        )
        .map_with_span(
            |((_, result_type), (template, inputs)), span: Range<usize>| {
                make_llvm_ir_expr(result_type, template, inputs, span)
            },
        )
}

fn make_llvm_ir_expr(
    result_type: TypeAnnot,
    template: String,
    inputs: Option<Vec<Expr>>,
    span: Range<usize>,
) -> Expr {
    Expr {
        span: range_to_span(span),
        kind: ExprKind::LlvmIr(LlvmIrExpr {
            result_type,
            template,
            inputs: inputs.unwrap_or_default(),
        }),
    }
}

#[cfg(test)]
#[path = "expr_llvm_ir_tests.rs"]
mod tests;
