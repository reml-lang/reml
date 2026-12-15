//! 単独属性と囲み内の項目を、同じ付与先の属性列として記述順に読む。

use super::{
    delimited_with_cut, range_to_span, Attribute, CutParserExt, Expr, Ident, Span, TokenKind,
};
use crate::attribute_registry::{lookup_attribute, AttributeArgumentSchema};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

pub(super) fn build_attribute_list<'src, P, Q>(
    expr: P,
    ident: Q,
    recovery: super::SyntaxRecoveryMode,
) -> impl ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + 'src,
{
    let item = attribute_item(expr, ident);
    let single = single_attribute(item.clone()).map(|attr| vec![attr]);
    let close = super::delimiter_recovery::closing_delimiter(
        TokenKind::RBracket,
        &[
            TokenKind::KeywordPub,
            TokenKind::KeywordFn,
            TokenKind::KeywordTest,
            TokenKind::KeywordType,
            TokenKind::KeywordExtern,
            TokenKind::KeywordEffect,
            TokenKind::KeywordImpl,
            TokenKind::KeywordTrait,
            TokenKind::KeywordLet,
            TokenKind::KeywordUnsafe,
            TokenKind::LBrace,
            TokenKind::EndOfFile,
        ],
        recovery,
    );
    let group = just(TokenKind::At)
        .then(just(TokenKind::LBracket))
        .ignore_then(
            item.separated_by(just(TokenKind::Comma))
                .at_least(1)
                .allow_trailing(),
        )
        .then_ignore(close);
    group
        .or(single)
        .repeated()
        .map(|groups| groups.into_iter().flatten().collect())
        .boxed()
}

// 単独形の診断・構文木を比較する既存の部品試験用。
#[cfg(test)]
pub(super) fn build_attribute_parser<'src, P, Q>(
    expr: P,
    ident: Q,
) -> impl ChumskyParser<TokenKind, Attribute, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + 'src,
{
    single_attribute(attribute_item(expr, ident))
}

fn single_attribute<P>(
    item: P,
) -> impl ChumskyParser<TokenKind, Attribute, Error = Simple<TokenKind>> + Clone
where
    P: ChumskyParser<TokenKind, Attribute, Error = Simple<TokenKind>> + Clone,
{
    just(TokenKind::At)
        .ignore_then(item)
        .map_with_span(|mut attr, span: Range<usize>| {
            attr.span.start = span.start as u32;
            attr
        })
}

fn attribute_item<'src, P, Q>(
    expr: P,
    ident: Q,
) -> impl ChumskyParser<TokenKind, Attribute, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + 'src,
{
    let separator = just(TokenKind::Colon).or(legacy_separator(TokenKind::Assign));
    let named_arg = build_named_argument(&expr, &ident, separator).boxed();
    let args = build_arguments(named_arg.clone().or(expr.clone())).boxed();
    let equality_key = recursive(|key| choice((ident.clone(), parenthesized(key))));
    let equality = build_named_argument(&expr, &equality_key, legacy_separator(TokenKind::EqEq));
    let equality = recursive(|argument| choice((equality.clone(), parenthesized(argument))));
    // Keep the separator diagnostic even when the expression parser could read `==`.
    let field = choice((named_arg, equality)).boxed();
    let named_args = build_arguments(choice((field.clone(), expr.clone()))).boxed();
    ident
        .clone()
        .then_with(move |name| {
            let arguments = if name.name == "cfg" {
                let predicate = build_cfg_predicate(ident.clone(), field.clone(), expr.clone());
                build_arguments(predicate).boxed()
            } else if lookup_attribute(&name.name)
                .is_some_and(|spec| matches!(spec.arguments, AttributeArgumentSchema::Named(_)))
            {
                named_args.clone()
            } else {
                args.clone()
            };
            arguments.map(move |args| make_attribute(name.clone(), args))
        })
        .boxed()
}

fn build_cfg_predicate<'src, I, N, E>(
    ident: I,
    named_arg: N,
    expr: E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + 'src,
    N: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    recursive(move |predicate| {
        let arguments = predicate
            .clone()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing();
        let group = ident
            .clone()
            .then(delimited_with_cut(
                TokenKind::LParen,
                arguments,
                TokenKind::RParen,
            ))
            .map_with_span(|(name, arguments), span| {
                Expr::call(Expr::identifier(name), arguments, range_to_span(span))
            });
        // Let the cfg validator diagnose malformed expressions such as bare values.
        choice((
            named_arg.clone(),
            group,
            parenthesized(predicate),
            expr.clone(),
        ))
    })
}

fn parenthesized<P, T>(
    parser: P,
) -> impl ChumskyParser<TokenKind, T, Error = Simple<TokenKind>> + Clone
where
    P: ChumskyParser<TokenKind, T, Error = Simple<TokenKind>> + Clone,
{
    delimited_with_cut(TokenKind::LParen, parser, TokenKind::RParen)
}

fn legacy_separator(
    kind: TokenKind,
) -> impl ChumskyParser<TokenKind, TokenKind, Error = Simple<TokenKind>> + Clone {
    filter(move |token| *token == kind).validate(|token, span, emit| {
        emit(Simple::custom(
            span,
            "属性の引数名や `@cfg` のキーの直後には `:` を使ってください",
        ));
        token
    })
}

fn build_named_argument<P, Q, S>(
    expr: &P,
    ident: &Q,
    separator: S,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone,
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone,
    S: ChumskyParser<TokenKind, TokenKind, Error = Simple<TokenKind>> + Clone,
{
    ident
        .clone()
        .then_ignore(separator)
        .then(expr.clone().cut())
        .map_with_span(|(name, value), span: Range<usize>| {
            Expr::assign(Expr::identifier(name), value, range_to_span(span))
        })
}

fn build_arguments<P>(
    argument: P,
) -> impl ChumskyParser<TokenKind, Option<(Vec<Expr>, Option<Span>)>, Error = Simple<TokenKind>> + Clone
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone,
{
    delimited_with_cut(
        TokenKind::LParen,
        argument
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RParen,
    )
    .map_with_span(|values, span: Range<usize>| (values, Some(range_to_span(span))))
    .or_not()
}

fn make_attribute(name: Ident, args: Option<(Vec<Expr>, Option<Span>)>) -> Attribute {
    let (args, args_span) = args.unwrap_or_else(|| (Vec::new(), None));
    let span_start = name.span.start;
    let span_end = args_span
        .as_ref()
        .map(|span| span.end)
        .unwrap_or(name.span.end);
    Attribute {
        name,
        args,
        span: Span::new(span_start, span_end),
    }
}

#[cfg(test)]
#[path = "attribute_grammar_tests.rs"]
mod tests;
