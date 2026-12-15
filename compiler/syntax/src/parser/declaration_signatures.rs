//! Parses function, method, and extern signature prefixes and their shared tail into owned AST nodes.

use super::{
    range_to_span, EffectAnnotation, FunctionSignature, Ident, Param, QualifiedName, Span,
    TokenKind, TypeAnnot, TypeKind, WherePredicate,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

type FunctionPrefix = (((bool, bool), Span), QualifiedName);
type MethodPrefix = ((((bool, bool), Span), TypeAnnot), Ident);
type SignatureParts<H> = (
    (
        (
            (
                ((H, (Vec<Ident>, Vec<WherePredicate>)), (Vec<Param>, bool)),
                Option<TypeAnnot>,
            ),
            Option<EffectAnnotation>,
        ),
        Vec<WherePredicate>,
    ),
    Option<EffectAnnotation>,
);

pub(super) fn build_function_prefix<'src, A, U, Q>(
    async_flag: A,
    unsafe_flag: U,
    qualified_name: Q,
) -> impl ChumskyParser<TokenKind, FunctionPrefix, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, bool, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    U: ChumskyParser<TokenKind, bool, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    Q: ChumskyParser<TokenKind, QualifiedName, Error = Simple<TokenKind>> + Clone + Copy + 'src,
{
    async_flag
        .then(unsafe_flag)
        .then(
            just(TokenKind::KeywordFn)
                .map_with_span(move |_, span: Range<usize>| range_to_span(span)),
        )
        .then(qualified_name)
}

pub(super) fn build_receiver_type<'src, D, T>(
    dotted_ident: D,
    type_parser: &T,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src
where
    D: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    dotted_ident
        .then(
            type_parser
                .clone()
                .separated_by(just(TokenKind::Comma))
                .allow_trailing()
                .delimited_by(just(TokenKind::Lt), just(TokenKind::Gt))
                .or_not(),
        )
        .map_with_span(|(callee, args), span: Range<usize>| TypeAnnot {
            span: range_to_span(span),
            kind: if let Some(args) = args {
                TypeKind::App { callee, args }
            } else {
                TypeKind::Ident { name: callee }
            },
            annotation_kind: None,
        })
}

pub(super) fn build_method_prefix<'src, A, U, R, S, I>(
    async_flag: A,
    unsafe_flag: U,
    receiver_type: R,
    separator: S,
    ident: I,
) -> impl ChumskyParser<TokenKind, MethodPrefix, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, bool, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    U: ChumskyParser<TokenKind, bool, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    R: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    S: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Clone + Copy + 'src,
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
{
    async_flag
        .then(unsafe_flag)
        .then(
            just(TokenKind::KeywordFn)
                .map_with_span(move |_, span: Range<usize>| range_to_span(span)),
        )
        .then(receiver_type)
        .then_ignore(separator)
        .then(ident)
}

fn build_signature_tail<'src, P, G, R, T, E, W, H>(
    prefix: P,
    parse_function_generics: &G,
    params_with_varargs: &R,
    type_parser: &T,
    effect_annotation: &E,
    where_clause: &W,
) -> impl ChumskyParser<TokenKind, SignatureParts<H>, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, H, Error = Simple<TokenKind>> + Clone + 'src,
    G: ChumskyParser<TokenKind, (Vec<Ident>, Vec<WherePredicate>), Error = Simple<TokenKind>>
        + Clone
        + 'src,
    R: ChumskyParser<TokenKind, (Vec<Param>, bool), Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, EffectAnnotation, Error = Simple<TokenKind>> + Clone + 'src,
    W: ChumskyParser<TokenKind, Vec<WherePredicate>, Error = Simple<TokenKind>> + Clone + 'src,
    H: Sized + 'src,
{
    prefix
        .then(parse_function_generics.clone())
        .then(params_with_varargs.clone())
        .then(
            just(TokenKind::Arrow)
                .ignore_then(type_parser.clone())
                .or_not(),
        )
        .then(effect_annotation.clone().or_not())
        .then(where_clause.clone())
        .then(effect_annotation.clone().or_not())
}

pub(super) fn build_function_signature<'src, P, G, R, T, E, W>(
    prefix: P,
    parse_function_generics: &G,
    params_with_varargs: &R,
    type_parser: &T,
    effect_annotation: &E,
    where_clause: &W,
) -> impl ChumskyParser<TokenKind, FunctionSignature, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, FunctionPrefix, Error = Simple<TokenKind>> + Clone + 'src,
    G: ChumskyParser<TokenKind, (Vec<Ident>, Vec<WherePredicate>), Error = Simple<TokenKind>>
        + Clone
        + 'src,
    R: ChumskyParser<TokenKind, (Vec<Param>, bool), Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, EffectAnnotation, Error = Simple<TokenKind>> + Clone + 'src,
    W: ChumskyParser<TokenKind, Vec<WherePredicate>, Error = Simple<TokenKind>> + Clone + 'src,
{
    build_signature_tail(
        prefix,
        parse_function_generics,
        params_with_varargs,
        type_parser,
        effect_annotation,
        where_clause,
    )
    .map_with_span(make_function_signature)
    .boxed()
}

pub(super) fn build_method_signature<'src, P, G, R, T, E, W>(
    prefix: P,
    parse_function_generics: &G,
    params_with_varargs: &R,
    type_parser: &T,
    effect_annotation: &E,
    where_clause: &W,
) -> impl ChumskyParser<TokenKind, (TypeAnnot, FunctionSignature), Error = Simple<TokenKind>>
       + Clone
       + 'src
where
    P: ChumskyParser<TokenKind, MethodPrefix, Error = Simple<TokenKind>> + Clone + 'src,
    G: ChumskyParser<TokenKind, (Vec<Ident>, Vec<WherePredicate>), Error = Simple<TokenKind>>
        + Clone
        + 'src,
    R: ChumskyParser<TokenKind, (Vec<Param>, bool), Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, EffectAnnotation, Error = Simple<TokenKind>> + Clone + 'src,
    W: ChumskyParser<TokenKind, Vec<WherePredicate>, Error = Simple<TokenKind>> + Clone + 'src,
{
    build_signature_tail(
        prefix,
        parse_function_generics,
        params_with_varargs,
        type_parser,
        effect_annotation,
        where_clause,
    )
    .map_with_span(make_method_signature)
    .boxed()
}

fn make_function_signature(
    value: SignatureParts<FunctionPrefix>,
    span: Range<usize>,
) -> FunctionSignature {
    let (value, effect_after_where) = value;
    let (value, mut where_clause) = value;
    let (value, effect_before_where) = value;
    let (value, ret_type) = value;
    let (value, params_varargs) = value;
    let (value, (generics, mut inline_bounds)) = value;
    inline_bounds.append(&mut where_clause);
    let where_clause = inline_bounds;
    let (value, qualified_name) = value;
    let ((is_async, is_unsafe), fn_span) = value;
    let (params, varargs) = params_varargs;
    let effect = effect_after_where.or(effect_before_where);
    let signature_span = range_to_span(span);
    let is_qualified = qualified_name.segments.len() > 1;
    let name = qualified_name.to_ident();
    let qualified_name = if is_qualified {
        Some(qualified_name)
    } else {
        None
    };
    FunctionSignature {
        name,
        qualified_name,
        generics,
        params,
        varargs,
        ret_type,
        where_clause,
        effect,
        is_async,
        is_unsafe,
        span: Span::new(fn_span.start.min(signature_span.start), signature_span.end),
    }
}

fn make_method_signature(
    value: SignatureParts<MethodPrefix>,
    span: Range<usize>,
) -> (TypeAnnot, FunctionSignature) {
    let (value, effect_after_where) = value;
    let (value, mut where_clause) = value;
    let (value, effect_before_where) = value;
    let (value, ret_type) = value;
    let (value, params_varargs) = value;
    let (value, (generics, mut inline_bounds)) = value;
    inline_bounds.append(&mut where_clause);
    let where_clause = inline_bounds;
    let (value, name) = value;
    let (value, receiver) = value;
    let ((is_async, is_unsafe), fn_span) = value;
    let (params, varargs) = params_varargs;
    let effect = effect_after_where.or(effect_before_where);
    let signature_span = range_to_span(span);
    let signature = FunctionSignature {
        name,
        qualified_name: None,
        generics,
        params,
        varargs,
        ret_type,
        where_clause,
        effect,
        is_async,
        is_unsafe,
        span: Span::new(fn_span.start.min(signature_span.start), signature_span.end),
    };
    (receiver, signature)
}

#[cfg(test)]
#[path = "declaration_signatures_tests.rs"]
mod tests;
