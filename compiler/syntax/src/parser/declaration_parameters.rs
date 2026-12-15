//! Parses ordinary and extern parameters into owned nodes, with distinct cut and variadic rules.

use super::{
    delimited_with_cut, range_to_span, CutParserExt, Expr, Ident, Param, Pattern, PatternKind,
    TokenKind, TypeAnnot,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::collections::HashSet;

type ParameterParts = ((Pattern, Option<TypeAnnot>), Option<Expr>);

pub(super) fn build_parameter<'src, P, T, E>(
    param_pattern: &P,
    type_parser: &T,
    expr: &E,
) -> impl ChumskyParser<TokenKind, ParameterParts, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    param_pattern
        .clone()
        .then(
            just(TokenKind::Colon)
                .ignore_then(type_parser.clone().cut())
                .or_not(),
        )
        .then(
            just(TokenKind::Assign)
                .ignore_then(expr.clone().cut())
                .or_not(),
        )
}

pub(super) fn build_parameters<'src, P>(
    param: &P,
) -> impl ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, ParameterParts, Error = Simple<TokenKind>> + Clone + 'src,
{
    parameter_list(param.clone().map(make_parameter))
}

pub(super) fn build_named_parameters<'src, P, I, L, T, E>(
    param: &P,
    ident: I,
    lower_ident: L,
    ty: &T,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, ParameterParts, Error = Simple<TokenKind>> + Clone + 'src,
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + 'src,
    L: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let labeled = ident
        .then(lower_ident)
        .then_ignore(just(TokenKind::Colon))
        .then(ty.clone().cut())
        .then(
            just(TokenKind::Assign)
                .ignore_then(expr.clone().cut())
                .or_not(),
        )
        .validate(
            |(((label, name), ty), default), span: std::ops::Range<usize>, emit| {
                for ident in [&label, &name] {
                    if ident.name == "_" {
                        emit(Simple::custom(
                            ident.span.start as usize..ident.span.end as usize,
                            "外部ラベルとその束縛名には `_` を使用できません",
                        ));
                    }
                }
                if name.name == "self" {
                    emit(Simple::custom(
                        label.span.start as usize..label.span.end as usize,
                        "レシーバーには外部ラベルを付けられません",
                    ));
                }
                Param {
                    span: range_to_span(span),
                    external_label: Some(label),
                    pattern: Pattern {
                        span: name.span,
                        kind: PatternKind::Var(name),
                    },
                    type_annotation: Some(ty),
                    default,
                }
            },
        );
    parameter_list(choice((labeled, param.clone().map(make_parameter)))).validate(
        |params, _, emit| {
            let mut names = HashSet::new();
            for name in params.iter().filter_map(Param::call_name) {
                if !names.insert(&name.name) {
                    emit(Simple::custom(
                        name.span.start as usize..name.span.end as usize,
                        format!("仮引数の呼び出し名 {} が重複しています", name.name),
                    ));
                }
            }
            params
        },
    )
}

fn parameter_list<'src, P>(
    param: P,
) -> impl ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Param, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(
        TokenKind::LParen,
        param
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RParen,
    )
}

pub(super) fn build_params_with_varargs<'src, P>(
    params: &P,
) -> impl ChumskyParser<TokenKind, (Vec<Param>, bool), Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src,
{
    params.clone().map(|params| (params, false))
}

fn build_extern_parameter<'src, P>(
    param: &P,
) -> impl ChumskyParser<TokenKind, Param, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, ParameterParts, Error = Simple<TokenKind>> + Clone + 'src,
{
    param.clone().map(make_parameter)
}

fn build_params_no_trailing<'src, P>(
    extern_param: &P,
) -> impl ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Param, Error = Simple<TokenKind>> + Clone + 'src,
{
    extern_param.clone().separated_by(just(TokenKind::Comma))
}

fn build_params_with_variadic<'src, P>(
    params_no_trailing: &P,
) -> impl ChumskyParser<TokenKind, (Vec<Param>, bool), Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src,
{
    params_no_trailing
        .clone()
        .then(
            just(TokenKind::Comma)
                .ignore_then(just(TokenKind::Ellipsis))
                .to(true)
                .or_not(),
        )
        .map(|(params, varargs)| (params, varargs.unwrap_or(false)))
}

fn build_params_with_trailing<'src, P>(
    extern_param: &P,
) -> impl ChumskyParser<TokenKind, (Vec<Param>, bool), Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Param, Error = Simple<TokenKind>> + Clone + 'src,
{
    extern_param
        .clone()
        .separated_by(just(TokenKind::Comma))
        .allow_trailing()
        .map(|params| (params, false))
}

fn make_parameter(((pattern, ty), default): ParameterParts) -> Param {
    Param {
        span: pattern.span,
        external_label: None,
        pattern,
        type_annotation: ty,
        default,
    }
}

pub(super) fn build_extern_parameters<'src, P>(
    param: &P,
) -> impl ChumskyParser<TokenKind, (Vec<Param>, bool), Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, ParameterParts, Error = Simple<TokenKind>> + Clone + 'src,
{
    let extern_param = build_extern_parameter(param);
    let params_no_trailing = build_params_no_trailing(&extern_param);
    let params_with_variadic = build_params_with_variadic(&params_no_trailing);
    let params_with_trailing = build_params_with_trailing(&extern_param);
    let variadic_only = just(TokenKind::Ellipsis).to((Vec::new(), true));
    delimited_with_cut(
        TokenKind::LParen,
        choice((variadic_only, params_with_variadic, params_with_trailing)),
        TokenKind::RParen,
    )
}

#[cfg(test)]
#[path = "declaration_parameters_tests.rs"]
mod tests;
