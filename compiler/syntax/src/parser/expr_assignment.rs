//! 再代入の対象と記号を解析し、式の位置での再代入を診断する。

use super::ast::{DeclKind, PatternKind, UnaryOp, Visibility};
use super::token_driver::{continuation_token, continued};
use super::{
    range_to_span, span_union, CutParserExt, Decl, Expr, ExprKind, Ident, Pattern, Span, Stmt,
    StmtKind, SyntaxRecoveryMode, TokenKind,
};
use crate::parser::parse_error::Simple;
use chumsky::{prelude::*, Parser as ChumskyParser};
use std::ops::Range;

const ASSIGNMENT_EXPRESSION_ERROR: &str =
    "再代入は文として書いてください。等しいか比較する場合は `==` を使ってください";

fn build_assign_field<'src, I>(
    ident_for_expr: I,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    choice((
        ident_for_expr,
        just(TokenKind::KeywordNew).map_with_span(|_, span: Range<usize>| Ident {
            name: "new".to_string(),
            span: range_to_span(span),
        }),
        just(TokenKind::KeywordThen).map_with_span(|_, span: Range<usize>| Ident {
            name: "then".to_string(),
            span: range_to_span(span),
        }),
    ))
}

pub(super) fn build_assign_target<'src, I, B, S>(
    ident_for_expr: I,
    ident_expr: B,
    separator: S,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Copy + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Copy + 'src,
    S: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Copy + 'src,
{
    let assign_field = build_assign_field(ident_for_expr);
    ident_expr
        .then(separator.ignore_then(assign_field).repeated())
        .map(|(base, fields)| {
            fields.into_iter().fold(base, |acc, field| {
                let span = span_union(acc.span(), field.span);
                Expr::field_access(acc, field, span)
            })
        })
}

/// 同じ区切りの内側で、後方に代入記号がある開始位置を集める。
/// 代入の候補がない位置では、入れ子の引数や添字を左辺として再解析しない。
pub(super) fn assignment_prefixes(
    tokens: &[(TokenKind, Range<usize>)],
    line_starts: &[usize],
) -> Vec<usize> {
    let mut scopes = vec![(None, false)];
    let mut prefixes = Vec::new();
    for (token, span) in tokens.iter().rev() {
        let opener = match token {
            TokenKind::RParen => Some(TokenKind::LParen),
            TokenKind::RBracket => Some(TokenKind::LBracket),
            TokenKind::RBrace => Some(TokenKind::LBrace),
            _ => None,
        };
        if let Some(opener) = opener {
            scopes.push((Some(opener), false));
            continue;
        }
        if scopes
            .last()
            .is_some_and(|(opener, _)| *opener == Some(*token))
        {
            scopes.pop();
        }
        let (_, has_assignment) = scopes.last_mut().expect("root delimiter scope");
        match token {
            TokenKind::Assign | TokenKind::ColonAssign | TokenKind::CompoundAssign(_) => {
                *has_assignment = true;
            }
            TokenKind::Comma | TokenKind::Semicolon | TokenKind::Arrow | TokenKind::KeywordDo => {
                *has_assignment = false;
            }
            _ if *has_assignment => prefixes.push(span.start),
            _ => {}
        }
        if line_starts.binary_search(&span.start).is_ok() {
            *has_assignment = false;
        }
    }
    prefixes.reverse();
    prefixes
}

fn build_postfix_assign_target<'src, B, P>(
    binding_or_field: B,
    postfix: P,
    prefixes: &'src [usize],
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let before_assignment = choice((
        just(TokenKind::Assign).ignored(),
        just(TokenKind::ColonAssign).ignored(),
        compound_operator().ignored(),
    ));
    let can_assign = any().try_map(move |token, span: Range<usize>| {
        if prefixes.binary_search(&span.start).is_ok() {
            Ok(())
        } else {
            Err(Simple::expected_input_found(span, [], Some(token)))
        }
    });
    // 左辺の短い候補だけで選択せず、直後の代入記号までを候補ごとに確認する。
    let extended = choice((
        binding_or_field
            .clone()
            .then_ignore(before_assignment.rewind()),
        postfix.then_ignore(before_assignment.rewind()),
    ));
    can_assign
        .rewind()
        .ignore_then(extended)
        .or(binding_or_field)
}

pub(super) fn build_assignment_place<'src, I, S, E>(
    source: &'src str,
    ident: I,
    separator: S,
    expr: &E,
    line_starts: &'src [usize],
    prefixes: &'src [usize],
    syntax_recovery: SyntaxRecoveryMode,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    S: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Copy + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let ident_expr = ident.map(Expr::identifier);
    let binding_or_field = build_assign_target(ident, ident_expr, separator);
    let paren_expr = super::expr_primitives::build_parenthesized_expression(expr, syntax_recovery);
    let receiver = ident_expr.or(paren_expr);
    let postfix = super::expr_postfix::build_postfix(source, ident, expr, &receiver, line_starts);
    let deref = just(TokenKind::Star)
        .ignore_then(ident_expr)
        .map_with_span(|expr, span| Expr {
            span: range_to_span(span),
            kind: ExprKind::Unary {
                operator: UnaryOp::Deref,
                expr: Box::new(expr),
            },
        });
    build_postfix_assign_target(binding_or_field, deref.or(postfix), prefixes).boxed()
}

pub(super) fn build_reassignment_operator(
    line_starts: &[usize],
) -> impl ChumskyParser<TokenKind, Option<&'static str>, Error = Simple<TokenKind>> + Copy + '_ {
    choice((
        continuation_token(TokenKind::Assign, line_starts).to(None),
        continuation_token(TokenKind::ColonAssign, line_starts).validate(|_, span, emit| {
            emit(Simple::custom(
                span,
                "再代入には `:=` の代わりに `=` を使ってください",
            ));
            None
        }),
        continued(compound_operator(), line_starts).map(Some),
    ))
}

fn compound_operator(
) -> impl ChumskyParser<TokenKind, &'static str, Error = Simple<TokenKind>> + Copy {
    select! { TokenKind::CompoundAssign(spelling) => spelling.trim_end_matches('=') }
}

/// 添字や一時的な受け手を先に束縛し、旧値の取得と書き戻しで共有する。
pub(super) fn lower_compound_assignment(
    mut target: Expr,
    operator: &str,
    rhs: Expr,
    span: Span,
) -> Expr {
    let mut captures = Vec::new();
    let mut original = target.clone();
    capture_place(&mut original, &mut target, &mut captures);
    let original = bind_temporary(original, false, &mut captures);

    if matches!(operator, "&&" | "||") {
        let condition = if operator == "&&" {
            original
        } else {
            Expr {
                span: original.span,
                kind: ExprKind::Unary {
                    operator: UnaryOp::Not,
                    expr: Box::new(original),
                },
            }
        };
        let update = Expr::block(vec![assignment(target, rhs, span)], span);
        captures.push(Stmt {
            kind: StmtKind::Expr {
                expr: Box::new(Expr::if_else_optional(condition, update, None, span)),
            },
            span,
            terminated_with_semicolon: true,
        });
    } else {
        let value = Expr::binary(operator, original, rhs, span);
        captures.push(assignment(target, value, span));
    }
    Expr::block(captures, span)
}

fn assignment(target: Expr, value: Expr, span: Span) -> Stmt {
    Stmt {
        kind: StmtKind::Assign {
            target: Box::new(target),
            value: Box::new(value),
        },
        span,
        terminated_with_semicolon: false,
    }
}

fn capture_place(reading: &mut Expr, writing: &mut Expr, bindings: &mut Vec<Stmt>) {
    match (&mut reading.kind, &mut writing.kind) {
        (
            ExprKind::FieldAccess { target: source, .. },
            ExprKind::FieldAccess {
                target: destination,
                ..
            },
        )
        | (
            ExprKind::Unary {
                operator: UnaryOp::Deref,
                expr: source,
            },
            ExprKind::Unary {
                operator: UnaryOp::Deref,
                expr: destination,
            },
        ) => capture_receiver(source, destination, bindings),
        (
            ExprKind::Index {
                target: source,
                index,
            },
            ExprKind::Index {
                target: destination,
                index: saved_index,
            },
        ) => {
            capture_receiver(source, destination, bindings);
            let literal = match &index.kind {
                ExprKind::Literal(_) => true,
                ExprKind::Unary {
                    operator: UnaryOp::Neg,
                    expr,
                } => {
                    matches!(expr.kind, ExprKind::Literal(_))
                }
                _ => false,
            };
            if !literal && !reassigns_receiver(source, index) {
                // キーには整数以外もあるので、添字の型は推論に任せる。
                let saved = bind_temporary(*index.clone(), false, bindings);
                **index = saved.clone();
                **saved_index = saved;
            } else if !literal {
                // 通常の添字読み取りと同じく、受け手を解決した後で添字を評価する。
                // Buffer の借用中に同じ受け手を変更する添字は、通常どおり拒否される。
                let span = index.span;
                let saved = bind_temporary(Expr::int(0, "0".into(), span), true, bindings);
                let evaluate = assignment(saved.clone(), *index.clone(), span);
                let read_saved = Stmt {
                    kind: StmtKind::Expr {
                        expr: Box::new(saved.clone()),
                    },
                    span,
                    terminated_with_semicolon: false,
                };
                **index = Expr::block(vec![evaluate, read_saved], span);
                **saved_index = saved;
            }
        }
        _ => {}
    }
}

/// `x[{ x = y; 0 }] += 1` のように、添字のブロックが受け手自身を置き換えるか。
fn reassigns_receiver(receiver: &Expr, index: &Expr) -> bool {
    fn root(expr: &Expr) -> Option<&str> {
        match &expr.kind {
            ExprKind::Identifier(ident) => Some(&ident.name),
            ExprKind::FieldAccess { target, .. } | ExprKind::Index { target, .. } => root(target),
            ExprKind::Unary {
                operator: UnaryOp::Deref,
                expr,
            } => root(expr),
            _ => None,
        }
    }
    let ExprKind::Block { statements, .. } = &index.kind else {
        return false;
    };
    let receiver = root(receiver);
    receiver.is_some()
        && statements.iter().any(
            |statement| matches!(&statement.kind, StmtKind::Assign { target, .. } if root(target) == receiver),
        )
}

fn capture_receiver(reading: &mut Expr, writing: &mut Expr, bindings: &mut Vec<Stmt>) {
    match reading.kind {
        ExprKind::Identifier(_)
        | ExprKind::FieldAccess { .. }
        | ExprKind::Index { .. }
        | ExprKind::Unary {
            operator: UnaryOp::Deref,
            ..
        } => {
            capture_place(reading, writing, bindings);
        }
        _ => {
            let saved = bind_temporary(reading.clone(), false, bindings);
            *reading = saved.clone();
            *writing = saved;
        }
    }
}

fn bind_temporary(value: Expr, writable: bool, bindings: &mut Vec<Stmt>) -> Expr {
    let span = value.span;
    let name = Ident {
        name: format!("$assign${}", bindings.len()),
        span,
    };
    let pattern = Pattern {
        span,
        kind: PatternKind::Var(name.clone()),
    };
    let kind = if writable {
        DeclKind::Var {
            pattern,
            type_annotation: None,
            value,
        }
    } else {
        DeclKind::Let {
            comptime: false,
            pattern,
            type_annotation: None,
            value,
        }
    };
    bindings.push(Stmt {
        kind: StmtKind::Decl {
            decl: Box::new(Decl {
                attrs: Vec::new(),
                visibility: Visibility::Private,
                kind,
                span,
            }),
        },
        span,
        terminated_with_semicolon: false,
    });
    Expr::identifier(name)
}

pub(super) fn recover_assignment_in_expression<'src, A, E>(
    assign_target: A,
    expr: &E,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let separator = choice((
        continuation_token(TokenKind::Assign, line_starts).ignored(),
        continuation_token(TokenKind::ColonAssign, line_starts).ignored(),
        continued(compound_operator(), line_starts).ignored(),
    ))
    .validate(|_, span, emit| emit(Simple::custom(span, ASSIGNMENT_EXPRESSION_ERROR)));
    assign_target
        .then_ignore(separator)
        .then(expr.clone().cut())
        .map_with_span(|(target, value), span: Range<usize>| {
            Expr::assign(target, value, range_to_span(span))
        })
}

#[cfg(test)]
#[path = "expr_assignment_tests.rs"]
mod tests;
