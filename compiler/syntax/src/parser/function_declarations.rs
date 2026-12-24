//! Builds function and method AST nodes and records the successful parse state, using only the relevant grammar and metadata.

use super::{
    range_to_span, record_streaming_success, Attribute, Decl, DeclKind, Expr, Function,
    FunctionSignature, ImplDecl, ImplItem, Span, StreamingState, TokenKind, TypeAnnot, Visibility,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

pub(super) fn build_function_core<'src, V, S, B>(
    visibility: &V,
    fn_signature: &S,
    fn_body: &B,
    streaming_state_success_fn: StreamingState,
) -> impl ChumskyParser<TokenKind, Function, Error = Simple<TokenKind>> + Clone + 'src
where
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    S: ChumskyParser<TokenKind, FunctionSignature, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    visibility
        .clone()
        .then(fn_signature.clone())
        .then(fn_body.clone())
        .map(move |((visibility, signature), body)| {
            let function_span = Span::new(signature.span.start, body.span().end);
            record_streaming_success(&streaming_state_success_fn, function_span);
            make_function(visibility, signature, body, function_span)
        })
}

pub(super) fn build_attributed_function<'src, A, F>(
    attr_list: &A,
    fn_core: &F,
) -> impl ChumskyParser<TokenKind, Function, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    F: ChumskyParser<TokenKind, Function, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(fn_core.clone())
        .map(attach_function_attributes)
}

pub(super) fn build_function_declaration<'src, V, S>(
    visibility: &V,
    fn_signature: &S,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    S: ChumskyParser<TokenKind, FunctionSignature, Error = Simple<TokenKind>> + Clone + 'src,
{
    let body_start = one_of([TokenKind::Assign, TokenKind::LBrace]);
    let declaration_end = choice((
        just(TokenKind::Semicolon).ignored(),
        body_start.not().rewind().ignored(),
        end(),
    ));
    visibility
        .clone()
        .then(fn_signature.clone())
        .then_ignore(declaration_end)
        .map_with_span(make_function_declaration)
}

pub(super) fn build_method_core<'src, V, S, B>(
    visibility: &V,
    method_signature: &S,
    fn_body: B,
    streaming_state_success_method: StreamingState,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    S: ChumskyParser<TokenKind, (TypeAnnot, FunctionSignature), Error = Simple<TokenKind>>
        + Clone
        + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    visibility
        .clone()
        .then(method_signature.clone())
        .then(fn_body)
        .map_with_span(
            move |((visibility, (receiver, signature)), body), span: Range<usize>| {
                let function_span = Span::new(signature.span.start, body.span().end);
                record_streaming_success(&streaming_state_success_method, function_span);
                let function = make_function(visibility, signature, body, function_span);
                Decl {
                    attrs: Vec::new(),
                    visibility: Visibility::Private,
                    span: range_to_span(span.clone()),
                    kind: DeclKind::Impl(ImplDecl {
                        generics: Vec::new(),
                        trait_ref: None,
                        target: receiver,
                        where_clause: Vec::new(),
                        items: vec![ImplItem::Function(function)],
                        span: range_to_span(span),
                    }),
                }
            },
        )
}

pub(super) fn build_attributed_method<'src, A, M>(
    attr_list: &A,
    method_core: &M,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    M: ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(method_core.clone())
        .map(attach_method_attributes)
}

pub(super) fn make_function(
    visibility: Visibility,
    signature: FunctionSignature,
    body: Expr,
    function_span: Span,
) -> Function {
    Function {
        name: signature.name.clone(),
        qualified_name: signature.qualified_name.clone(),
        visibility,
        generics: signature.generics.clone(),
        params: signature.params.clone(),
        body,
        ret_type: signature.ret_type.clone(),
        where_clause: signature.where_clause.clone(),
        effect: signature.effect.clone(),
        is_async: signature.is_async,
        is_unsafe: signature.is_unsafe,
        is_prop: signature.is_prop,
        span: function_span,
        attrs: Vec::new(),
    }
}

fn attach_function_attributes((attrs, mut function): (Vec<Attribute>, Function)) -> Function {
    if !attrs.is_empty() {
        function.attrs = attrs;
    }
    function
}

fn attach_method_attributes((attrs, mut decl): (Vec<Attribute>, Decl)) -> Decl {
    if !attrs.is_empty() {
        if let DeclKind::Impl(impl_decl) = &mut decl.kind {
            if let Some(ImplItem::Function(function)) = impl_decl.items.first_mut() {
                function.attrs = attrs;
            }
        }
    }
    decl
}

fn make_function_declaration(
    (visibility, signature): (Visibility, FunctionSignature),
    span: Range<usize>,
) -> Decl {
    Decl {
        attrs: Vec::new(),
        visibility,
        span: range_to_span(span),
        kind: DeclKind::Fn { signature },
    }
}

#[cfg(test)]
#[path = "function_declarations_tests.rs"]
mod tests;
