//! Parses collection and record literals. Each builder borrows only the expression, type, and pattern parsers it uses.

use super::{
    delimited_with_cut, range_to_span, CutParserExt, Expr, ExprKind, Ident, Literal, LiteralKind,
    Param, Pattern, RecordField, TokenKind, TypeAnnot,
    TypeArrayLength,
};
use crate::parser::parse_error::Simple;
use chumsky::{prelude::*, Parser as ChumskyParser};
use std::ops::Range;

// 生成節は角括弧の直下だけに現れる。通常の式を含む場合は従来の配列を残す。
enum Item {
    Value(Expr),
    When(Expr, Box<Item>, super::Span),
    For(Pattern, Expr, Box<Item>, super::Span),
}

enum Tail {
    Length(TypeArrayLength),
    Slots(Vec<Option<Item>>),
}

impl Item {
    fn into_step(self, builder: &Ident) -> Expr {
        match self {
            Self::Value(value) => {
                let span = value.span;
                Expr::call(
                    Expr::identifier(Ident {
                        name: LIST_EMIT.into(),
                        span,
                    }),
                    vec![Expr::identifier(builder.clone()), value],
                    span,
                )
            }
            Self::When(condition, item, span) => {
                Expr::if_else_optional(condition, item.into_step(builder), None, span)
            }
            Self::For(pattern, source, item, span) => Expr {
                span,
                kind: ExprKind::For {
                    pattern,
                    start: Box::new(source),
                    end: Box::new(item.into_step(builder)),
                },
            },
        }
    }
}

use super::ast::{LIST_BUILDER, LIST_EMIT, LIST_FINISH};

fn generated_list(items: Vec<Item>, span: super::Span) -> Expr {
    use super::ast::{Decl, DeclKind, PatternKind, Stmt, StmtKind, Visibility};
    use super::Span;

    // 各リストに独立したブロックスコープを作る。$ は利用者の識別子に現れない。
    let opening = Span::new(span.start, span.start + 1);
    let closing = Span::new(span.end - 1, span.end);
    let builder = Ident {
        name: LIST_BUILDER.into(),
        span: opening,
    };
    let mut statements = Vec::with_capacity(items.len() + 2);
    statements.push(Stmt {
        kind: StmtKind::Decl {
            decl: Box::new(Decl {
                attrs: vec![],
                visibility: Visibility::Private,
                kind: DeclKind::Let {
                    comptime: false,
                    pattern: Pattern {
                        kind: PatternKind::Var(builder.clone()),
                        span: opening,
                    },
                    type_annotation: None,
                    value: Expr::literal(
                        Literal {
                            value: LiteralKind::Buffer { elements: vec![] },
                        },
                        opening,
                    ),
                },
                span: opening,
            }),
        },
        span: opening,
        terminated_with_semicolon: false,
    });
    let statement = |expr: Expr| Stmt {
        span: expr.span,
        kind: StmtKind::Expr {
            expr: Box::new(expr),
        },
        terminated_with_semicolon: false,
    };
    statements.extend(
        items
            .into_iter()
            .map(|item| statement(item.into_step(&builder))),
    );
    statements.push(statement(Expr::call(
        Expr::identifier(Ident {
            name: LIST_FINISH.into(),
            span: closing,
        }),
        vec![Expr::identifier(builder)],
        closing,
    )));
    Expr::block(statements, span)
}

pub(super) fn build_array_literal<'src, E, P, L>(
    expr: &E,
    pattern: &P,
    length: &L,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    L: ChumskyParser<TokenKind, TypeArrayLength, Error = Simple<TokenKind>> + Clone + 'src,
{
    let value = expr.clone();
    let binding = pattern.clone();
    let item = recursive(move |item| {
        let conditional = just(TokenKind::KeywordWhen)
            .ignore_then(value.clone())
            .then_ignore(just(TokenKind::KeywordThen))
            .then(item.clone())
            .map_with_span(|(test, body), span| {
                Item::When(test, Box::new(body), range_to_span(span))
            });
        // -> がなければ通常の for 式へ戻る。反復元のかっこや match は式解析器に任せる。
        let generated = just(TokenKind::KeywordFor)
            .ignore_then(binding.clone())
            .then_ignore(just(TokenKind::KeywordIn))
            .then(value.clone())
            .then_ignore(just(TokenKind::Arrow))
            .then(item)
            .map_with_span(|((pat, source), body), span| {
                Item::For(pat, source, Box::new(body), range_to_span(span))
            });
        choice((conditional, generated, value.clone().map(Item::Value)))
    });
    // 裸の * は閉じ括弧の直前だけに現れる。*ptr は要素式として読む。
    let end_marker = just(TokenKind::Star)
        .then_ignore(just(TokenKind::RBracket).rewind())
        .map(|_| None);
    // 最初の要素を一度だけ読み、`;` が続けば繰り返し、それ以外は列として読む。
    let slot = end_marker.or(item.map(Some)).cut();
    let rest = choice((
        just(TokenKind::Semicolon)
            .ignore_then(length.clone().cut())
            .map(Tail::Length),
        just(TokenKind::Comma)
            .ignore_then(
                slot.clone()
                    .separated_by(just(TokenKind::Comma))
                    .allow_trailing(),
            )
            .or_not()
            .map(|slots| Tail::Slots(slots.unwrap_or_default())),
    ));
    delimited_with_cut(
        TokenKind::LBracket,
        slot.then(rest).or_not(),
        TokenKind::RBracket,
    )
    .try_map(|contents, span: Range<usize>| {
        let slots = match contents {
            Some((Some(Item::Value(value)), Tail::Length(length))) => {
                let value = LiteralKind::Repeat {
                    value: Box::new(value),
                    length,
                };
                return Ok(Expr::literal(Literal { value }, range_to_span(span)));
            }
            Some((_, Tail::Length(_))) => {
                return Err(Simple::custom(
                    span,
                    "`[値; 長さ]` の値には式を一つ書いてください。生成節と `*` は使えません",
                ));
            }
            Some((first, Tail::Slots(rest))) => {
                std::iter::once(first).chain(rest).collect::<Vec<_>>()
            }
            None => Vec::new(),
        };
        let extends = slots.last().is_some_and(Option::is_none);
        let items: Vec<_> = slots.into_iter().flatten().collect();
        if items.iter().any(|item| !matches!(item, Item::Value(_))) {
            if extends {
                return Err(Simple::custom(
                    span,
                    "生成節を含む列は List です。Buffer の末尾の * は指定できません",
                ));
            }
            return Ok(generated_list(items, range_to_span(span)));
        }
        let elements = items
            .into_iter()
            .map(|item| match item {
                Item::Value(expr) => expr,
                _ => unreachable!(),
            })
            .collect();
        let value = if extends {
            LiteralKind::Buffer { elements }
        } else {
            LiteralKind::Array { elements }
        };
        Ok(Expr::literal(Literal { value }, range_to_span(span)))
    })
}

pub(super) fn build_set_literal<'src, E>(
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::LBrace)
        .ignore_then(
            expr.clone()
                .separated_by(just(TokenKind::Comma))
                .allow_trailing()
                .at_least(1),
        )
        .then_ignore(just(TokenKind::RBrace))
        .map_with_span(|elements, span: Range<usize>| {
            Expr::literal(
                Literal {
                    value: LiteralKind::Set { elements },
                },
                range_to_span(span),
            )
        })
}

fn build_record_field<'src, P, T, E, I>(
    pattern_for_lambda_param: &P,
    type_parser_for_expr: &T,
    expr: &E,
    ident: I,
) -> impl ChumskyParser<TokenKind, RecordField, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    let record_lambda_param =
        build_record_lambda_parameter(pattern_for_lambda_param, type_parser_for_expr, expr);

    let record_lambda_params = build_record_lambda_parameters(&record_lambda_param);

    let record_field_lambda = build_record_field_lambda(&record_lambda_params, expr);

    let record_field_value = choice((record_field_lambda, expr.clone()));

    build_record_literal_field(ident, record_field_value)
}

pub(super) fn build_record_fields<'src, P, T, E, I>(
    pattern_for_lambda_param: &P,
    type_parser_for_expr: &T,
    expr: &E,
    ident: I,
) -> impl ChumskyParser<TokenKind, Vec<RecordField>, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    let record_literal_field =
        build_record_field(pattern_for_lambda_param, type_parser_for_expr, expr, ident);

    just(TokenKind::LBrace)
        .ignore_then(
            record_literal_field
                .cut()
                .separated_by(just(TokenKind::Comma))
                .allow_trailing(),
        )
        .then_ignore(just(TokenKind::RBrace))
}

/// `.{ field: value }` の波括弧部分。項目は一つ以上、省略形と末尾コンマを許す。
pub(super) fn build_record_update_fields<'src, P, T, E, I>(
    pattern_for_lambda_param: &P,
    type_parser_for_expr: &T,
    expr: &E,
    ident: I,
) -> impl ChumskyParser<TokenKind, Vec<RecordField>, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    let field = build_record_field(pattern_for_lambda_param, type_parser_for_expr, expr, ident);

    just(TokenKind::LBrace)
        .ignore_then(
            field
                .separated_by(just(TokenKind::Comma))
                .at_least(1)
                .allow_trailing()
                .cut(),
        )
        .then_ignore(just(TokenKind::RBrace).cut())
}

pub(super) fn build_record_literal<'src, F>(
    record_literal_fields: &F,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    F: ChumskyParser<TokenKind, Vec<RecordField>, Error = Simple<TokenKind>> + Clone + 'src,
{
    record_literal_fields
        .clone()
        .map_with_span(|fields, span: Range<usize>| {
            Expr::literal(
                Literal {
                    value: LiteralKind::Record {
                        type_name: None,
                        fields,
                    },
                },
                range_to_span(span),
            )
        })
}

pub(super) fn build_typed_record_literal<'src, I, F>(
    type_name: I,
    record_literal_fields: &F,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + 'src,
    F: ChumskyParser<TokenKind, Vec<RecordField>, Error = Simple<TokenKind>> + Clone + 'src,
{
    type_name
        .then_ignore(
            super::token_driver::continuation_token(TokenKind::LBrace, line_starts).rewind(),
        )
        .then(record_literal_fields.clone())
        .map_with_span(|(type_name, fields), span: Range<usize>| {
            Expr::literal(
                Literal {
                    value: LiteralKind::Record {
                        type_name: Some(type_name),
                        fields,
                    },
                },
                range_to_span(span),
            )
        })
}

fn build_record_lambda_parameter<'src, P, T, E>(
    pattern_for_lambda_param: &P,
    type_parser_for_expr: &T,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Param, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    pattern_for_lambda_param
        .clone()
        .then(
            just(TokenKind::Colon)
                .ignore_then(type_parser_for_expr.clone())
                .or_not(),
        )
        .then(just(TokenKind::Assign).ignore_then(expr.clone()).or_not())
        .map(|((pattern, ty), default)| Param {
            external_label: None,
            span: pattern.span,
            pattern,
            type_annotation: ty,
            default,
        })
}

fn build_record_lambda_parameters<'src, P>(
    record_lambda_param: &P,
) -> impl ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Param, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::LParen)
        .ignore_then(
            record_lambda_param
                .clone()
                .separated_by(just(TokenKind::Comma))
                .allow_trailing(),
        )
        .then_ignore(just(TokenKind::RParen))
}

fn build_record_field_lambda<'src, P, E>(
    record_lambda_params: &P,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    record_lambda_params
        .clone()
        .then_ignore(just(TokenKind::Arrow))
        .then(expr.clone())
        .map_with_span(|(params, body), span: Range<usize>| Expr {
            span: range_to_span(span),
            kind: ExprKind::Lambda {
                params,
                ret_type: None,
                body: Box::new(body),
            },
        })
}

fn build_record_literal_field<'src, I, V>(
    ident: I,
    record_field_value: V,
) -> impl ChumskyParser<TokenKind, RecordField, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    V: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    ident
        .then(
            just(TokenKind::Colon)
                .ignore_then(record_field_value.cut())
                .or_not(),
        )
        .map(|(key, value)| make_record_field(key, value))
}

pub(super) fn make_record_field(key: Ident, value: Option<Expr>) -> RecordField {
    let value = value.unwrap_or_else(|| Expr::identifier(key.clone()));
    RecordField { key, value }
}

#[cfg(test)]
#[path = "expr_collections_tests.rs"]
mod tests;
