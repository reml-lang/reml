//! Parses impl items and headers into owned AST nodes, trying empty bodies before falling back to the general type parser.

use super::{
    range_to_span, span_to_range, Attribute, Decl, DeclKind, Function, Ident, ImplDecl, ImplItem,
    TokenKind, TraitRef, TypeAnnot, TypeKind, Visibility, WherePredicate,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

type ImplHeadParts = (
    (Vec<Ident>, (TypeAnnot, Option<TypeAnnot>)),
    Vec<WherePredicate>,
);

// Marker trait implementations and implementations using only default items require empty impl bodies.
// If the enclosing type or declaration parser backtracks over an empty match from `repeated()`,
// it can treat the next top-level item as a continuation of the impl header. Recognize the empty body first.
// The general type parser can read `Target {}` as a union variant with a record payload.
// For an empty impl body, parse a nominal type or type application before the body
// so the target type leaves `{}` for the body. Use the general type parser for nested generic arguments.
// Trying nominal types and applications first leaves a following empty body intact.
// For other targets, such as tuples and references, fall back to the general type parser.

pub(super) fn build_impl_item<'src, F, C, T, L, V>(
    function: &F,
    const_decl: &C,
    type_decl: &T,
    let_decl: &L,
    var_decl: &V,
) -> impl ChumskyParser<TokenKind, ImplItem, Error = Simple<TokenKind>> + Clone + 'src
where
    F: ChumskyParser<TokenKind, Function, Error = Simple<TokenKind>> + Clone + 'src,
    C: ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
    L: ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
    V: ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
{
    choice((
        function
            .clone()
            .then_ignore(just(TokenKind::Semicolon).or_not())
            .map(ImplItem::Function),
        const_decl.clone().map(ImplItem::Decl),
        type_decl.clone().map(ImplItem::Decl),
        let_decl.clone().map(ImplItem::Decl),
        var_decl.clone().map(ImplItem::Decl),
    ))
}

pub(super) fn build_impl_body<'src, I>(
    impl_item: I,
) -> impl ChumskyParser<TokenKind, Vec<ImplItem>, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, ImplItem, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::LBrace)
        .ignore_then(impl_item.repeated().at_least(1).or_not())
        .then_ignore(just(TokenKind::RBrace))
        .map(|items| items.unwrap_or_default())
}

pub(super) fn build_impl_nominal_arguments<'src, T>(
    type_parser: &T,
) -> impl ChumskyParser<TokenKind, Vec<TypeAnnot>, Error = Simple<TokenKind>> + Clone + 'src
where
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    type_parser
        .clone()
        .separated_by(just(TokenKind::Comma))
        .allow_trailing()
        .delimited_by(just(TokenKind::Lt), just(TokenKind::Gt))
}

pub(super) fn build_impl_nominal_type<'src, I, A>(
    qualified_ident: I,
    impl_nominal_args: A,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    A: ChumskyParser<TokenKind, Vec<TypeAnnot>, Error = Simple<TokenKind>> + Clone + 'src,
{
    qualified_ident
        .then(impl_nominal_args.or_not())
        .map_with_span(make_impl_nominal_type)
}

pub(super) fn build_impl_empty_head_type<'src, N, T>(
    impl_nominal_type: &N,
    type_parser: &T,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src
where
    N: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    choice((impl_nominal_type.clone(), type_parser.clone()))
}

pub(super) fn build_empty_impl<'src, G, H, W>(
    parse_generics: &G,
    impl_empty_head_type: &H,
    where_clause: &W,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    G: ChumskyParser<TokenKind, Vec<Ident>, Error = Simple<TokenKind>> + Clone + 'src,
    H: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    W: ChumskyParser<TokenKind, Vec<WherePredicate>, Error = Simple<TokenKind>> + Clone + 'src,
{
    build_impl_head(parse_generics, impl_empty_head_type, where_clause)
        .then_ignore(just(TokenKind::LBrace))
        .then_ignore(just(TokenKind::RBrace))
        .try_map(make_empty_impl)
}

pub(super) fn build_impl_declaration<'src, G, T, W, B>(
    parse_generics: &G,
    type_parser: &T,
    where_clause: &W,
    impl_body: B,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    G: ChumskyParser<TokenKind, Vec<Ident>, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    W: ChumskyParser<TokenKind, Vec<WherePredicate>, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Vec<ImplItem>, Error = Simple<TokenKind>> + Clone + 'src,
{
    build_impl_head(parse_generics, type_parser, where_clause)
        .then(impl_body)
        .try_map(make_impl_declaration)
}

pub(super) fn build_attributed_impl<'src, A, E, D>(
    attr_list: &A,
    empty_impl_decl_raw: E,
    impl_decl_raw: &D,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
    D: ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(choice((empty_impl_decl_raw, impl_decl_raw.clone())))
        .map(attach_impl_attributes)
}

fn make_impl_nominal_type(
    (name, args): (Ident, Option<Vec<TypeAnnot>>),
    span: Range<usize>,
) -> TypeAnnot {
    TypeAnnot {
        span: range_to_span(span),
        kind: match args {
            Some(args) => TypeKind::App { callee: name, args },
            None => TypeKind::Ident { name },
        },
        annotation_kind: None,
    }
}

fn make_empty_impl(
    ((generics, (head, target_opt)), where_clause): ImplHeadParts,
    span: Range<usize>,
) -> Result<Decl, Simple<TokenKind>> {
    let (trait_ref, target) = resolve_impl_target(head, target_opt)?;
    Ok(Decl {
        attrs: Vec::new(),
        visibility: Visibility::Private,
        span: range_to_span(span.clone()),
        kind: DeclKind::Impl(ImplDecl {
            generics,
            trait_ref,
            target,
            where_clause,
            items: Vec::new(),
            span: range_to_span(span),
        }),
    })
}

fn make_impl_declaration(
    (((generics, (head, target_opt)), where_clause), items): (ImplHeadParts, Vec<ImplItem>),
    span: Range<usize>,
) -> Result<Decl, Simple<TokenKind>> {
    let (trait_ref, target) = resolve_impl_target(head, target_opt)?;
    let impl_decl = ImplDecl {
        generics,
        trait_ref,
        target,
        where_clause,
        items,
        span: range_to_span(span.clone()),
    };
    Ok(Decl {
        attrs: Vec::new(),
        visibility: Visibility::Private,
        span: range_to_span(span),
        kind: DeclKind::Impl(impl_decl),
    })
}

fn resolve_impl_target(
    head: TypeAnnot,
    target_opt: Option<TypeAnnot>,
) -> Result<(Option<TraitRef>, TypeAnnot), Simple<TokenKind>> {
    let (trait_ref, target) = match target_opt {
        Some(target) => {
            let trait_ref = TraitRef::from_type_annotation(&head).ok_or_else(|| {
                Simple::custom(span_to_range(head.span), "トレイト参照が必要です")
            })?;
            (Some(trait_ref), target)
        }
        None => (None, head),
    };
    Ok((trait_ref, target))
}

fn build_impl_head<'src, G, H, W>(
    parse_generics: &G,
    head_type: &H,
    where_clause: &W,
) -> impl ChumskyParser<TokenKind, ImplHeadParts, Error = Simple<TokenKind>> + Clone + 'src
where
    G: ChumskyParser<TokenKind, Vec<Ident>, Error = Simple<TokenKind>> + Clone + 'src,
    H: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    W: ChumskyParser<TokenKind, Vec<WherePredicate>, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordImpl)
        .ignore_then(parse_generics.clone())
        .then(
            head_type.clone().then(
                just(TokenKind::KeywordFor)
                    .ignore_then(head_type.clone())
                    .or_not(),
            ),
        )
        .then(where_clause.clone())
}

fn attach_impl_attributes((attrs, mut decl): (Vec<Attribute>, Decl)) -> Decl {
    if !attrs.is_empty() {
        decl.attrs = attrs;
    }
    decl
}

#[cfg(test)]
#[path = "impl_declarations_tests.rs"]
mod tests;
