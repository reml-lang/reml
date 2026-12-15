//! Parses and folds postfix suffixes in order, preserving the special resume call form.

use super::token_driver::continuation_token;
use super::{
    range_to_span, span_union, CutParserExt, Expr, ExprKind, Ident, Literal, LiteralKind, Param,
    Pattern, PatternKind, RecordField, Span, Stmt, StmtKind, TokenKind,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

#[derive(Clone)]
enum Postfix {
    Call(Vec<Expr>, Span),
    Field { name: Ident, static_access: bool },
    RecordUpdate(Vec<RecordField>, Span),
    TupleIndex(u32, Span),
    Index(Expr, Span),
}

fn invalid_call_placeholder(
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Copy {
    just(TokenKind::Underscore).validate(|_, span: Range<usize>, emit| {
        emit(Simple::custom(
            span.clone(),
            "呼び出しの引数に `_` は使えません。パイプで渡す位置は `value |> (|x| f(arg, x))` のようにラムダで指定してください",
        ));
        Expr::literal(Literal { value: LiteralKind::Unit }, range_to_span(span))
    })
}

fn build_named_call_argument<'src, I, E>(
    ident_for_expr: I,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let separator = choice((
        just(TokenKind::Colon),
        just(TokenKind::Assign).validate(|token, span, emit| {
            emit(Simple::custom(
                span,
                "名前付き引数には `=` の代わりに `:` を使ってください",
            ));
            token
        }),
    ));
    ident_for_expr
        .then_ignore(separator)
        .then(choice((invalid_call_placeholder(), expr.clone())).cut())
        .map_with_span(|(name, value), span: Range<usize>| {
            Expr::assign(Expr::identifier(name), value, range_to_span(span))
        })
}

fn build_call_arguments<'src, N, E>(
    named_call_arg: N,
    expr: &E,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, (Vec<Expr>, Span), Error = Simple<TokenKind>> + Clone + 'src
where
    N: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    continuation_token(TokenKind::LParen, line_starts)
        .ignore_then(
            choice((named_call_arg, invalid_call_placeholder(), expr.clone()))
                .cut()
                .separated_by(just(TokenKind::Comma))
                .allow_trailing()
                .cut(),
        )
        .then_ignore(just(TokenKind::RParen).cut())
        .map_with_span(|args, span: Range<usize>| (args, range_to_span(span)))
}

fn build_field_identifier<'src, I>(
    ident_for_expr: I,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    choice((
        ident_for_expr,
        just(TokenKind::KeywordStruct).map_with_span(|_, span: Range<usize>| Ident {
            name: "struct".to_string(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordActor).map_with_span(|_, span: Range<usize>| Ident {
            name: "actor".to_string(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordUse).map_with_span(|_, span: Range<usize>| Ident {
            name: "use".to_string(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordNew).map_with_span(|_, span: Range<usize>| Ident {
            name: "new".to_string(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordThen).map_with_span(|_, span: Range<usize>| Ident {
            name: "then".to_string(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordMatch).map_with_span(|_, span: Range<usize>| Ident {
            name: "match".to_string(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordSpawn).map_with_span(|_, span: Range<usize>| Ident {
            name: "spawn".to_string(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordJoin).map_with_span(|_, span: Range<usize>| Ident {
            name: "join".to_string(),
            span: range_to_span(span),
        }),
    ))
}

fn build_tuple_index<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Postfix, Error = Simple<TokenKind>> + Clone + 'src {
    just(TokenKind::Dot)
        .ignore_then(
            just(TokenKind::IntLiteral).try_map(|_, span: Range<usize>| {
                let raw = &source[span.start..span.end];
                let normalized = raw.replace('_', "");
                let index = normalized.parse::<u32>().map_err(|_| {
                    Simple::custom(span.clone(), "tuple indexはu32の10進数である必要があります")
                })?;
                Ok((index, range_to_span(span)))
            }),
        )
        .map(|(index, span)| Postfix::TupleIndex(index, span))
}

fn build_index_access<'src, E>(
    expr: &E,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, Postfix, Error = Simple<TokenKind>> + Clone + 'src
where
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    continuation_token(TokenKind::LBracket, line_starts)
        .ignore_then(expr.clone().cut())
        .then_ignore(just(TokenKind::RBracket).cut())
        .map_with_span(|index, span: Range<usize>| Postfix::Index(index, range_to_span(span)))
}

fn build_postfix_suffix<'src, C, X, T, F>(
    call_args: C,
    index_access: X,
    tuple_index: T,
    field_ident: F,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, Postfix, Error = Simple<TokenKind>> + Clone + 'src
where
    C: ChumskyParser<TokenKind, (Vec<Expr>, Span), Error = Simple<TokenKind>> + Clone + 'src,
    X: ChumskyParser<TokenKind, Postfix, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, Postfix, Error = Simple<TokenKind>> + Clone + 'src,
    F: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + 'src,
{
    let separator = choice((
        just(TokenKind::Dot).to(false),
        continuation_token(TokenKind::ColonColon, line_starts).to(true),
    ));
    choice((
        call_args.map(|(args, span)| Postfix::Call(args, span)),
        index_access,
        tuple_index,
        separator
            .then(field_ident)
            .map(|(static_access, name)| Postfix::Field {
                name,
                static_access,
            }),
    ))
}

fn build_record_update<'src, I, E>(
    ident: I,
    expr: &E,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, Postfix, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    // match のレコードパターンへ戻れるよう、コロン直後も確定しない。
    let field = ident
        .then(just(TokenKind::Colon).ignore_then(expr.clone()).or_not())
        .map(|(key, value)| super::expr_collections::make_record_field(key, value));
    let match_arm_tail =
        super::expr_match::build_match_tail(ident, expr).then_ignore(just(TokenKind::Arrow));
    continuation_token(TokenKind::KeywordWith, line_starts)
        .ignore_then(just(TokenKind::LBrace))
        .ignore_then(
            field
                .separated_by(just(TokenKind::Comma))
                .at_least(1)
                .allow_trailing(),
        )
        .then_ignore(just(TokenKind::RBrace))
        // `match value with {field: pattern} ... -> body` の波括弧は照合パターン。
        .then_ignore(match_arm_tail.not().rewind().ignored().or(end()))
        .map_with_span(|fields, span| Postfix::RecordUpdate(fields, range_to_span(span)))
}

fn build_call_core<'src, A, P>(
    atom: &A,
    postfix: P,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    P: ChumskyParser<TokenKind, Postfix, Error = Simple<TokenKind>> + Clone + 'src,
{
    atom.clone()
        .then(postfix.repeated())
        .map(|(base, postfixes)| postfixes.into_iter().fold(base, fold_postfix))
        .boxed()
}

fn fold_postfix(acc: Expr, postfix: Postfix) -> Expr {
    match postfix {
        Postfix::Call(args, span) => fold_call(acc, args, span),
        Postfix::Field {
            name,
            static_access,
        } => {
            let combined = span_union(acc.span(), name.span);
            Expr::field_access_with_separator(acc, name, combined, static_access)
        }
        Postfix::TupleIndex(index, span) => fold_tuple_index(acc, index, span),
        Postfix::Index(index, span) => fold_index(acc, index, span),
        Postfix::RecordUpdate(fields, span) => Expr {
            span: span_union(acc.span(), span),
            kind: ExprKind::RecordUpdate {
                target: Box::new(acc),
                fields,
            },
        },
    }
}

fn fold_call(acc: Expr, mut args: Vec<Expr>, span: Span) -> Expr {
    let call_span = args.iter().fold(span_union(acc.span(), span), |s, arg| {
        span_union(s, arg.span())
    });
    if let ExprKind::Identifier(ident) = &acc.kind {
        if ident.name == "resume" {
            let value = match args.len() {
                0 => Expr::literal(
                    Literal {
                        value: LiteralKind::Unit,
                    },
                    call_span,
                ),
                1 => args.pop().unwrap(),
                _ => return Expr::call(acc, args, call_span),
            };
            return Expr::resume(value, call_span);
        }
    }
    Expr::call(acc, args, call_span)
}

fn fold_tuple_index(acc: Expr, index: u32, span: Span) -> Expr {
    let combined = span_union(acc.span(), span);
    Expr {
        span: combined,
        kind: ExprKind::TupleAccess {
            target: Box::new(acc),
            index,
        },
    }
}

fn fold_index(acc: Expr, index: Expr, span: Span) -> Expr {
    let combined = span_union(acc.span(), span);
    Expr {
        span: combined,
        kind: ExprKind::Index {
            target: Box::new(acc),
            index: Box::new(index),
        },
    }
}

pub(super) fn build_grouped_with<'src, I, C, B>(
    binding_name: I,
    call: &C,
    block: &B,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    C: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let binding = call
        .clone()
        .try_map(|call, span| match call.kind {
            ExprKind::Call { callee, args } => Ok((*callee, args, call.span)),
            _ => Err(Simple::custom(
                span,
                "`with` の `as` の前には括弧付きの呼び出しが必要です",
            )),
        })
        .then_ignore(just(TokenKind::KeywordAs).cut())
        .then(binding_name.cut());

    just(TokenKind::KeywordWith)
        .ignore_then(
            binding
                .separated_by(just(TokenKind::Comma))
                .allow_trailing()
                .at_least(1)
                .cut(),
        )
        .then(block.clone().cut())
        .map_with_span(|(bindings, body), span: Range<usize>| {
            let mut bindings = bindings.into_iter().rev().peekable();
            let mut block = body;
            while let Some(((callee, mut args, call_span), name)) = bindings.next() {
                let name_span = name.span;
                let param = Param {
                    pattern: Pattern {
                        kind: PatternKind::Var(name),
                        span: name_span,
                    },
                    external_label: None,
                    type_annotation: None,
                    default: None,
                    span: name_span,
                };
                args.push(Expr {
                    span: span_union(name_span, block.span),
                    kind: ExprKind::Lambda {
                        params: vec![param],
                        ret_type: None,
                        body: Box::new(block),
                    },
                });
                let call = fold_call(callee, args, call_span);
                if bindings.peek().is_none() {
                    return Expr {
                        span: range_to_span(span),
                        kind: call.kind,
                    };
                }
                let span = call.span;
                block = Expr::block(
                    vec![Stmt {
                        kind: StmtKind::Expr {
                            expr: Box::new(call),
                        },
                        span,
                        terminated_with_semicolon: false,
                    }],
                    span,
                );
            }
            unreachable!("`with` には少なくとも一つの呼び出しがある")
        })
        .boxed()
}

pub(super) fn build_postfix<'src, I, E, A>(
    source: &'src str,
    ident_for_expr: I,
    expr: &E,
    atom: &A,
    block_lambda: Option<chumsky::BoxedParser<'src, TokenKind, Expr, Simple<TokenKind>>>,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    A: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let named_call_arg = build_named_call_argument(ident_for_expr, expr);

    let call_args = build_call_arguments(named_call_arg, expr, line_starts);
    let call_args = match block_lambda {
        Some(block_lambda) => call_args
            .then(
                continuation_token(TokenKind::KeywordWith, line_starts)
                    .ignore_then(block_lambda)
                    .or_not(),
            )
            .map(|((mut args, span), trailing)| {
                args.extend(trailing);
                (args, span)
            })
            .boxed(),
        None => call_args.boxed(),
    };

    let field_ident = build_field_identifier(ident_for_expr);

    let tuple_index = build_tuple_index(source);

    let index_access = build_index_access(expr, line_starts);

    let postfix = build_postfix_suffix(
        call_args,
        index_access,
        tuple_index,
        field_ident,
        line_starts,
    );

    let record_update = build_record_update(ident_for_expr, expr, line_starts);
    let call_core = build_call_core(atom, postfix.or(record_update));

    call_core
        .then(
            continuation_token(TokenKind::Question, line_starts)
                .validate(|_, span, emit| {
                    emit(Simple::custom(
                        span.clone(),
                        "失敗を伝播するには `式?` を `try 式` に書き換えてください",
                    ));
                    range_to_span(span)
                })
                .repeated(),
        )
        .map(|(base, rejected_suffixes)| {
            // 型検査が続く場合も、旧構文に由来する型エラーを重ねない。
            rejected_suffixes
                .into_iter()
                .fold(base, |operand, span| Expr {
                    span: span_union(operand.span(), span),
                    kind: ExprKind::Propagate {
                        mode: crate::parser::ast::Propagation::Explicit,
                        expr: Box::new(operand),
                    },
                })
        })
}

#[cfg(test)]
#[path = "expr_postfix_tests.rs"]
mod tests;
