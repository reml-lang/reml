//! キャスト先の基本型名や型適用を解析し、連続するキャストを畳み込む。

use super::expr_precedence::PowerOperand;
use super::token_driver::continuation_token;
use super::{
    merge_qualified_ident, range_to_span, span_union, CutParserExt, Expr, ExprKind, Ident,
    TokenKind, TypeAnnot, TypeKind,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

fn build_upper_target_name<'src, U, S, Q>(
    upper_ident: U,
    separator: S,
    qualified_tail_ident: Q,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + 'src
where
    U: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    S: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Copy + 'src,
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    upper_ident
        .then(separator.ignore_then(qualified_tail_ident).repeated())
        .map(|(first, rest)| merge_qualified_ident(first, rest))
}

pub(super) fn build_cast_target<'src, U, S, Q>(
    source: &'src str,
    upper_ident: U,
    separator: S,
    qualified_tail_ident: Q,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src
where
    U: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    S: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Copy + 'src,
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    recursive(|cast_ty| {
        let upper_target_name =
            build_upper_target_name(upper_ident, separator, qualified_tail_ident);
        let primitive = just(TokenKind::Identifier).try_map(move |_, span: Range<usize>| {
            let spelling = &source[span.clone()];
            if crate::primitive_names::builtin_label(spelling).is_some() {
                Ok(Ident {
                    name: spelling.into(),
                    span: range_to_span(span),
                })
            } else {
                Err(Simple::expected_input_found(
                    span,
                    [Some(TokenKind::UpperIdentifier)],
                    Some(TokenKind::Identifier),
                ))
            }
        });

        upper_target_name
            .or(primitive)
            .then(
                cast_ty
                    .clone()
                    .separated_by(just(TokenKind::Comma))
                    .allow_trailing()
                    .delimited_by(just(TokenKind::Lt), just(TokenKind::Gt))
                    .or_not(),
            )
            .map_with_span(|(name, args), span: Range<usize>| make_cast_target(name, args, span))
    })
}

fn make_cast_target(name: Ident, args: Option<Vec<TypeAnnot>>, span: Range<usize>) -> TypeAnnot {
    if let Some(args) = args {
        TypeAnnot {
            span: range_to_span(span),
            kind: TypeKind::App { callee: name, args },
            annotation_kind: None,
        }
    } else {
        TypeAnnot {
            span: name.span,
            kind: TypeKind::Ident { name },
            annotation_kind: None,
        }
    }
}

pub(super) fn build_power_operand<'src, U, T>(
    unary: &U,
    cast_target: T,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, PowerOperand, Error = Simple<TokenKind>> + Clone + 'src
where
    U: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::Minus)
        .map_with_span(|_, span: Range<usize>| range_to_span(span))
        .repeated()
        .then(unary.clone())
        .then(
            continuation_token(TokenKind::KeywordAs, line_starts)
                .ignore_then(cast_target.cut())
                .repeated(),
        )
        .map(|((leading_minus, value), casts)| {
            let operand = PowerOperand {
                value,
                leading_minus,
            };
            if casts.is_empty() {
                return operand;
            }
            // 型変換は単項式を受け取るため、ここで負号を確定する。
            let value = casts
                .into_iter()
                .fold(operand.into_expression(), |expr, target| Expr {
                    span: span_union(expr.span(), target.span),
                    kind: ExprKind::AsCast {
                        expr: Box::new(expr),
                        target,
                    },
                });
            PowerOperand {
                value,
                leading_minus: Vec::new(),
            }
        })
}

#[cfg(test)]
#[path = "expr_cast_tests.rs"]
mod tests;
