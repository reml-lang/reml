//! Parses generic parameters and where clauses and normalizes inline bounds, preserving trait reference validation.

use super::{range_to_span, Ident, TokenKind, TraitRef, TypeAnnot, TypeKind, WherePredicate};
use crate::parser::parse_error::Simple;
use chumsky::{prelude::*, Parser as ChumskyParser};
use std::ops::Range;

type GenericParameters = Vec<(Ident, Vec<TypeAnnot>)>;

pub(super) fn build_generic_parameter<'src, I, T>(
    ident: I,
    type_parser: &T,
) -> impl ChumskyParser<TokenKind, (Ident, Vec<TypeAnnot>), Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    ident
        .then(
            just(TokenKind::Colon)
                .ignore_then(
                    type_parser
                        .clone()
                        .separated_by(just(TokenKind::Plus))
                        .at_least(1),
                )
                .or_not(),
        )
        .map(|(ident, bounds)| (ident, bounds.unwrap_or_default()))
}

pub(super) fn build_generic_parameters<'src, P>(
    generic_param: P,
) -> impl ChumskyParser<TokenKind, GenericParameters, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, (Ident, Vec<TypeAnnot>), Error = Simple<TokenKind>> + Clone + 'src,
{
    generic_param
        .separated_by(just(TokenKind::Comma))
        .allow_trailing()
        .delimited_by(just(TokenKind::Lt), just(TokenKind::Gt))
}

pub(super) fn build_generics<'src, P>(
    generic_params: &P,
) -> impl ChumskyParser<TokenKind, Vec<Ident>, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, GenericParameters, Error = Simple<TokenKind>> + Clone + 'src,
{
    generic_params
        .clone()
        .or_not()
        .map(|params| {
            params
                .unwrap_or_default()
                .into_iter()
                .map(|(name, _)| name)
                .collect::<Vec<_>>()
        })
        .boxed()
}

pub(super) fn build_function_generics<'src, P>(
    generic_params: &P,
) -> impl ChumskyParser<TokenKind, (Vec<Ident>, Vec<WherePredicate>), Error = Simple<TokenKind>>
       + Clone
       + 'src
where
    P: ChumskyParser<TokenKind, GenericParameters, Error = Simple<TokenKind>> + Clone + 'src,
{
    generic_params
        .clone()
        .or_not()
        .try_map(normalize_function_generics)
}

pub(super) fn build_trait_reference<'src, T>(
    type_parser: &T,
) -> impl ChumskyParser<TokenKind, TraitRef, Error = Simple<TokenKind>> + Clone + 'src
where
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    type_parser.clone().try_map(|ty, span: Range<usize>| {
        TraitRef::from_type_annotation(&ty).ok_or(Simple::custom(span, "トレイト参照が必要です"))
    })
}

/// 本体の `{` が直後に続く `Name` / `Name<..>` をトレイト参照として読みます。
///
/// 型の構文解析は `Name {}` をレコードを持つ合併型として読むため、
/// `where T: Name {}` では本体の波括弧の手前で区切ります。
pub(super) fn build_trait_reference_before_body<'src, I, T>(
    qualified_ident: I,
    type_parser: &T,
) -> impl ChumskyParser<TokenKind, TraitRef, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    qualified_ident
        .then(
            type_parser
                .clone()
                .separated_by(just(TokenKind::Comma))
                .at_least(1)
                .allow_trailing()
                .delimited_by(just(TokenKind::Lt), just(TokenKind::Gt))
                .or_not(),
        )
        .map_with_span(|(name, args), span: Range<usize>| TraitRef {
            name,
            args: args.unwrap_or_default(),
            span: range_to_span(span),
        })
        .then_ignore(just(TokenKind::LBrace).rewind())
}

pub(super) fn build_type_bound<'src, T, R>(
    type_parser: &T,
    trait_reference: &R,
) -> impl ChumskyParser<TokenKind, WherePredicate, Error = Simple<TokenKind>> + Clone + 'src
where
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    R: ChumskyParser<TokenKind, TraitRef, Error = Simple<TokenKind>> + Clone + 'src,
{
    type_parser
        .clone()
        .then_ignore(just(TokenKind::Colon))
        .then(trait_reference.clone())
        .map_with_span(
            |(target, bound), span: Range<usize>| WherePredicate::TypeBound {
                target,
                bounds: vec![bound],
                span: range_to_span(span),
            },
        )
}

pub(super) fn build_where_clause<'src, P>(
    where_predicate: &P,
) -> impl ChumskyParser<TokenKind, Vec<WherePredicate>, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, WherePredicate, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordWhere)
        .ignore_then(
            where_predicate
                .clone()
                .separated_by(just(TokenKind::Comma))
                .allow_trailing(),
        )
        .or_not()
        .map(|predicates| predicates.unwrap_or_default())
        .boxed()
}

fn normalize_function_generics(
    params: Option<GenericParameters>,
    span: Range<usize>,
) -> Result<(Vec<Ident>, Vec<WherePredicate>), Simple<TokenKind>> {
    let mut names = Vec::new();
    let mut predicates = Vec::new();
    for (name, bounds) in params.unwrap_or_default() {
        if !bounds.is_empty() {
            let references = convert_inline_bounds(bounds, &span)?;
            predicates.push(WherePredicate::TypeBound {
                target: TypeAnnot {
                    kind: TypeKind::Ident { name: name.clone() },
                    annotation_kind: None,
                    span: name.span,
                },
                bounds: references,
                span: name.span,
            });
        }
        names.push(name);
    }
    Ok((names, predicates))
}

fn convert_inline_bounds(
    bounds: Vec<TypeAnnot>,
    span: &Range<usize>,
) -> Result<Vec<TraitRef>, Simple<TokenKind>> {
    let mut references = Vec::new();
    for bound in bounds {
        references.push(
            TraitRef::from_type_annotation(&bound)
                .ok_or_else(|| Simple::custom(span.clone(), "トレイト参照が必要です"))?,
        );
    }

    Ok(references)
}

#[cfg(test)]
#[path = "declaration_generics_tests.rs"]
mod tests;
