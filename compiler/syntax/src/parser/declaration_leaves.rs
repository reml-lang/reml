//! Parses declaration visibility, receivers, effect annotations, and flags independently of parser state.

use super::{
    delimited_with_cut, range_to_span, CutParserExt, EffectAnnotation, Ident, Pattern, PatternKind,
    TokenKind, TypeAnnot, TypeKind, Visibility,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

pub(super) fn build_visibility(
) -> impl ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone {
    just(TokenKind::KeywordPub)
        .to(Visibility::Public)
        .or_not()
        .map(|vis| vis.unwrap_or(Visibility::Private))
}

#[cfg(test)]
pub(super) fn build_receiver_pattern(
) -> impl ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Copy {
    build_borrowed_receiver().map(|(pattern, _)| pattern)
}

pub(super) fn build_borrowed_receiver(
) -> impl ChumskyParser<TokenKind, (Pattern, bool), Error = Simple<TokenKind>> + Copy {
    just(TokenKind::Ampersand)
        .ignore_then(just(TokenKind::KeywordMut).or_not())
        .then_ignore(just(TokenKind::KeywordSelf))
        .map_with_span(|modifier, span: Range<usize>| {
            let span = range_to_span(span);
            let pattern = Pattern {
                span,
                kind: PatternKind::Var(Ident {
                    name: "self".into(),
                    span,
                }),
            };
            (pattern, modifier.is_some())
        })
}

pub(super) fn receiver_annotation(pattern: &Pattern, mutable: bool) -> TypeAnnot {
    let span = pattern.span;
    TypeAnnot {
        span,
        annotation_kind: None,
        kind: TypeKind::Ref {
            target: Box::new(TypeAnnot {
                span,
                annotation_kind: None,
                kind: TypeKind::Ident {
                    name: Ident {
                        name: "Self".into(),
                        span,
                    },
                },
            }),
            mutable,
        },
    }
}

pub(super) fn build_effect_annotation<'src, P>(
    ident: P,
) -> impl ChumskyParser<TokenKind, EffectAnnotation, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    let head = ident.or(
        just(TokenKind::KeywordUnsafe).map_with_span(|_, span: Range<usize>| Ident {
            name: "unsafe".into(),
            span: range_to_span(span),
        }),
    );
    let suffix = ident
        .map(|part| part.name)
        .or(just(TokenKind::KeywordAsync).to("async".to_string()));
    let tag = head
        .then(just(TokenKind::Dot).ignore_then(suffix).repeated())
        .map_with_span(|(mut head, suffixes), span: Range<usize>| {
            for suffix in suffixes {
                head.name.push('.');
                head.name.push_str(&suffix);
            }
            head.span = range_to_span(span);
            head
        });
    just(TokenKind::Not)
        .ignore_then(delimited_with_cut(
            TokenKind::LBrace,
            tag.cut()
                .separated_by(just(TokenKind::Comma))
                .allow_trailing()
                .or_not()
                .map(|tags| tags.unwrap_or_default()),
            TokenKind::RBrace,
        ))
        .map_with_span(|tags, span: Range<usize>| EffectAnnotation {
            tags,
            span: range_to_span(span),
        })
}

pub(super) fn build_async_flag(
) -> impl ChumskyParser<TokenKind, bool, Error = Simple<TokenKind>> + Copy {
    just(TokenKind::KeywordAsync)
        .to(true)
        .or_not()
        .map(|flag| flag.unwrap_or(false))
}

pub(super) fn build_unsafe_flag(
) -> impl ChumskyParser<TokenKind, bool, Error = Simple<TokenKind>> + Copy {
    just(TokenKind::KeywordUnsafe)
        .to(true)
        .or_not()
        .map(|flag| flag.unwrap_or(false))
}

#[cfg(test)]
#[path = "declaration_leaves_tests.rs"]
mod tests;
