//! 算出プロパティ `prop 名前: 型 = 式`（またはブロック）を読む。
//! 暗黙の `&self` と `!{}` を持つ関数に展開するため、型検査より後は通常のメソッドと同じになる。

use super::{ast::TraitItemKind, CutParserExt};
use super::{
    declaration_leaves::receiver_annotation, range_to_span, Attribute, EffectAnnotation, Expr,
    Function, FunctionSignature, Ident, Param, Pattern, PatternKind, TokenKind, TraitItem,
    TypeAnnot, Visibility,
};
use crate::parser::parse_error::Simple;
use chumsky::{prelude::*, Parser as ChumskyParser};
use std::ops::Range;

/// `prop` はこの位置だけの文脈語で、ほかの場所では通常の名前として使える。
fn build_prop_signature<'src, I, T>(
    source: &'src str,
    ident: I,
    type_parser: &T,
) -> impl ChumskyParser<TokenKind, FunctionSignature, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::Identifier)
        .try_map(move |_, span: Range<usize>| {
            if source.get(span.clone()) == Some("prop") {
                Ok(())
            } else {
                Err(Simple::expected_input_found(span, Vec::new(), None))
            }
        })
        .ignore_then(ident)
        .then_ignore(just(TokenKind::Colon))
        .then(type_parser.clone().cut())
        .map_with_span(make_prop_signature)
}

fn make_prop_signature(
    (name, ret_type): (Ident, TypeAnnot),
    span: Range<usize>,
) -> FunctionSignature {
    let span = range_to_span(span);
    let receiver = Pattern {
        span: name.span,
        kind: PatternKind::Var(Ident {
            name: "self".into(),
            span: name.span,
        }),
    };
    let receiver_type = receiver_annotation(&receiver, false);
    FunctionSignature {
        effect: Some(EffectAnnotation {
            tags: Vec::new(),
            span: name.span,
        }),
        params: vec![Param {
            pattern: receiver,
            external_label: None,
            type_annotation: Some(receiver_type),
            default: None,
            span: name.span,
        }],
        name,
        qualified_name: None,
        generics: Vec::new(),
        varargs: false,
        ret_type: Some(ret_type),
        where_clause: Vec::new(),
        is_async: false,
        is_unsafe: false,
        is_prop: true,
        span,
    }
}

fn build_prop_body<'src, E, B>(
    expr: &E,
    block_body_parser: &B,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    choice((
        just(TokenKind::Assign).ignore_then(expr.clone()),
        block_body_parser.clone(),
    ))
}

/// `trait` の中の `prop`。本体を省くと実装側への要求になる。
pub(super) fn build_trait_prop<'src, A, I, T, E, B>(
    attr_list: &A,
    source: &'src str,
    ident: I,
    type_parser: &T,
    expr: &E,
    block_body_parser: &B,
) -> impl ChumskyParser<TokenKind, TraitItem, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(build_prop_signature(source, ident, type_parser))
        .then(build_prop_body(expr, block_body_parser).or_not())
        .then_ignore(just(TokenKind::Semicolon).or_not())
        .map_with_span(make_trait_prop)
}

fn make_trait_prop(
    ((attrs, signature), body): ((Vec<Attribute>, FunctionSignature), Option<Expr>),
    span: Range<usize>,
) -> TraitItem {
    TraitItem {
        attrs,
        kind: TraitItemKind::Function {
            signature: Box::new(signature),
            default_body: body.map(Box::new),
        },
        span: range_to_span(span),
    }
}

/// `impl` の中の `prop`。本体は必須。
pub(super) fn build_impl_prop<'src, A, V, I, T, E, B>(
    attr_list: &A,
    visibility: &V,
    source: &'src str,
    ident: I,
    type_parser: &T,
    expr: &E,
    block_body_parser: &B,
) -> impl ChumskyParser<TokenKind, Function, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(visibility.clone())
        .then(build_prop_signature(source, ident, type_parser))
        .then(build_prop_body(expr, block_body_parser))
        .map_with_span(make_impl_prop)
}

fn make_impl_prop(
    (((attrs, visibility), signature), body): (
        ((Vec<Attribute>, Visibility), FunctionSignature),
        Expr,
    ),
    span: Range<usize>,
) -> Function {
    let mut function = super::function_declarations::make_function(
        visibility,
        signature,
        body,
        range_to_span(span),
    );
    function.attrs = attrs;
    function
}
