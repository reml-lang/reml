//! Parses statement forms in grammar order. The root parser connects recursive declarations and expressions.

use super::expr_assignment::{build_reassignment_operator, lower_compound_assignment};
use super::{
    build_let_decl_parser, build_var_decl_parser, range_to_span, CutParserExt, Decl, Expr, Ident,
    Param, Pattern, Stmt, StmtKind, TokenKind, TypeAnnot,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

fn build_decl_statement<L, V>(
    let_stmt_parser: L,
    var_stmt_parser: V,
) -> impl ChumskyParser<TokenKind, Stmt, Error = Simple<TokenKind>> + Clone
where
    L: ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone,
    V: ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone,
{
    choice((
        let_stmt_parser.map(|decl| {
            let span = decl.span;
            Stmt {
                terminated_with_semicolon: false,
                kind: StmtKind::Decl {
                    decl: Box::new(decl),
                },
                span,
            }
        }),
        var_stmt_parser.map(|decl| {
            let span = decl.span;
            Stmt {
                terminated_with_semicolon: false,
                kind: StmtKind::Decl {
                    decl: Box::new(decl),
                },
                span,
            }
        }),
    ))
}

pub(super) fn build_assignment_statement<'src, S, P>(
    assign_target: &S,
    expr: &P,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, Stmt, Error = Simple<TokenKind>> + Clone + 'src
where
    S: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    assign_target
        .clone()
        .then(build_reassignment_operator(line_starts))
        .then(expr.clone().cut())
        .map_with_span(|((target, operator), value), span: Range<usize>| {
            let span = range_to_span(span);
            let kind = match operator {
                Some(operator) => StmtKind::Expr {
                    expr: Box::new(lower_compound_assignment(target, operator, value, span)),
                },
                None => StmtKind::Assign {
                    target: Box::new(target),
                    value: Box::new(value),
                },
            };
            Stmt {
                terminated_with_semicolon: false,
                kind,
                span,
            }
        })
}

fn build_defer_assignment<'src, S, P>(
    assign_target: &S,
    expr: &P,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    S: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    assign_target
        .clone()
        .then(build_reassignment_operator(line_starts))
        .then(expr.clone().cut())
        .map_with_span(|((target, operator), value), span: Range<usize>| {
            let span = range_to_span(span);
            match operator {
                Some(operator) => lower_compound_assignment(target, operator, value, span),
                None => Expr::assign(target, value, span),
            }
        })
}

fn build_defer_statement<D, P>(
    defer_assignment: D,
    expr: &P,
) -> impl ChumskyParser<TokenKind, Stmt, Error = Simple<TokenKind>> + Clone
where
    D: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone,
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone,
{
    just(TokenKind::KeywordDefer)
        .ignore_then(defer_assignment.or(expr.clone()).cut())
        .map_with_span(|expression, span: Range<usize>| Stmt {
            terminated_with_semicolon: false,
            kind: StmtKind::Defer {
                expr: Box::new(expression),
            },
            span: range_to_span(span),
        })
}

fn build_expect_statement<P>(
    expr: &P,
) -> impl ChumskyParser<TokenKind, Stmt, Error = Simple<TokenKind>> + Clone
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone,
{
    just(TokenKind::KeywordExpect)
        .ignore_then(expr.clone())
        .map_with_span(|condition, span: Range<usize>| Stmt {
            terminated_with_semicolon: false,
            kind: StmtKind::Expect {
                condition: Box::new(condition),
            },
            span: range_to_span(span),
        })
}

fn build_require_statement<P>(
    expr: &P,
) -> impl ChumskyParser<TokenKind, Stmt, Error = Simple<TokenKind>> + Clone
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone,
{
    just(TokenKind::KeywordRequire)
        .ignore_then(expr.clone())
        .map_with_span(|condition, span: Range<usize>| Stmt {
            terminated_with_semicolon: false,
            kind: StmtKind::Require {
                condition: Box::new(condition),
            },
            span: range_to_span(span),
        })
}

fn build_expression_statement<P>(
    expr: P,
) -> impl ChumskyParser<TokenKind, Stmt, Error = Simple<TokenKind>> + Clone
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone,
{
    expr.map_with_span(|expression, span: Range<usize>| Stmt {
        terminated_with_semicolon: false,
        kind: StmtKind::Expr {
            expr: Box::new(expression),
        },
        span: range_to_span(span),
    })
}

pub(super) fn build_stmt_parser<'src, P, Q, R, S, T, U>(
    expr: P,
    pattern_var: Q,
    lower_ident: T,
    params: U,
    type_parser: R,
    assign_target: S,
    line_starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, Stmt, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    Q: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    R: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    S: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + 'src,
    U: ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src,
{
    use super::ast::{DeclKind, ExprKind, Propagation};
    let prefix = just(TokenKind::KeywordTry)
        .to(Propagation::Binding)
        .or(lower_ident.clone().try_map(|name, span| {
            if name.name == "keep" {
                Ok(Propagation::Keep)
            } else {
                Err(Simple::expected_input_found(
                    span,
                    [],
                    Some(TokenKind::Identifier),
                ))
            }
        }))
        .then_ignore(one_of([TokenKind::KeywordLet, TokenKind::KeywordVar]).rewind())
        .map_with_span(|mode, span: Range<usize>| (mode, range_to_span(span)));

    let let_stmt_parser = build_let_decl_parser(
        pattern_var.clone(),
        lower_ident,
        params.clone(),
        type_parser.clone(),
        expr.clone(),
    );

    let var_stmt_parser =
        build_var_decl_parser(pattern_var.clone(), type_parser.clone(), expr.clone());

    let decl_stmt = prefix
        .or_not()
        .then(build_decl_statement(let_stmt_parser, var_stmt_parser))
        .try_map(|(prefix, mut statement), range| {
            if let Some((mode, start)) = prefix {
                let StmtKind::Decl { decl } = &mut statement.kind else {
                    unreachable!()
                };
                let (value, pattern) = match &mut decl.kind {
                    DeclKind::Let { value, pattern, .. } | DeclKind::Var { value, pattern, .. } => {
                        (value, pattern)
                    }
                    _ => unreachable!(),
                };
                if value.span.start == pattern.span.start {
                    return Err(Simple::custom(
                        range,
                        "伝播・保持の指定は局所変数の初期化にだけ使用できます",
                    ));
                }
                statement.span.start = start.start;
                decl.span.start = start.start;
                value.kind = ExprKind::Propagate {
                    mode,
                    expr: Box::new(value.clone()),
                };
                value.span.start = start.start;
            }
            Ok(statement)
        });

    let assign_stmt = build_assignment_statement(&assign_target, &expr, line_starts);

    let defer_assignment = build_defer_assignment(&assign_target, &expr, line_starts);

    let defer_stmt = build_defer_statement(defer_assignment, &expr);

    let expect_stmt = build_expect_statement(&expr);

    let require_stmt = build_require_statement(&expr);

    let expr_for_else = expr.clone();

    let expr_stmt = build_expression_statement(expr);

    let decl_stmt = decl_stmt
        .then(
            just(TokenKind::KeywordElse)
                .ignore_then(expr_for_else.cut())
                .or_not(),
        )
        .try_map(|(statement, else_block), range| match else_block {
            Some(else_block) => super::let_else::lower(statement, else_block)
                .map_err(|message| Simple::custom(range, message)),
            None => Ok(statement),
        });

    choice((
        decl_stmt,
        assign_stmt,
        expect_stmt,
        require_stmt,
        defer_stmt,
        expr_stmt,
    ))
}

#[cfg(test)]
#[path = "statements_tests.rs"]
mod tests;
