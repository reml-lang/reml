//! `let パターン [: 型] = 式 else 式` を、残りの文を腕に持つ照合へ展開する。
//! `else` の後ろは、ブロックを含む任意の式を書ける。
//! 型検査より後の段階は通常の `match` として扱う。

use super::{
    DeclKind, Expr, ExprKind, MatchArm, Pattern, PatternKind, Span, Stmt, StmtKind,
};
use crate::parser::ast::{Decl, Ident, Visibility};

/// 型注釈つきの値を一度束ねる局所名。利用者は `$` を含む名前を書けない。
const ANNOTATED_VALUE: &str = "$let_else";

/// 文の単位で照合を作る。成功側の本体は `nest` が後続の文で埋める。
pub(super) fn lower(statement: Stmt, else_block: Expr) -> Result<Stmt, &'static str> {
    let StmtKind::Decl { decl } = statement.kind else {
        return Err("`else` は `let` の束縛にだけ付けられます");
    };
    let DeclKind::Let {
        comptime: false,
        pattern,
        value,
        type_annotation,
    } = decl.kind
    else {
        return Err("`else` は `let` の束縛にだけ付けられます");
    };
    if matches!(value.kind, ExprKind::Propagate { .. }) {
        return Err("`try let` と `keep let` には `else` を付けられません");
    }
    let value = match type_annotation {
        Some(annotation) => annotate(value, annotation),
        None => value,
    };
    let start = statement.span.start;
    let else_span = else_block.span;
    let span = Span::new(start, else_span.end);
    let success = Expr::block(Vec::new(), Span::new(else_span.end, else_span.end));
    let arms = vec![
        arm(pattern.clone(), success, pattern.span, false),
        arm(
            Pattern {
                span: else_span,
                kind: PatternKind::Wildcard,
            },
            else_block,
            else_span,
            true,
        ),
    ];
    Ok(Stmt {
        terminated_with_semicolon: statement.terminated_with_semicolon,
        kind: StmtKind::Expr {
            expr: Box::new(Expr {
                span,
                kind: ExprKind::Match {
                    target: Box::new(value),
                    arms,
                },
            }),
        },
        span,
    })
}

/// 後ろから順に、各 `let ... else` の後続の文を成功側の腕へ移す。
pub(super) fn nest(mut statements: Vec<Stmt>) -> Vec<Stmt> {
    let mut index = statements.len();
    while index > 0 {
        index -= 1;
        if !is_let_else(&statements[index]) {
            continue;
        }
        let rest = statements.split_off(index + 1);
        let Some(end) = rest.last().map(|last| last.span.end) else {
            continue;
        };
        let start = rest[0].span.start;
        let statement = &mut statements[index];
        statement.span.end = end;
        statement.terminated_with_semicolon = false;
        if let StmtKind::Expr { expr } = &mut statement.kind {
            expr.span.end = end;
            if let ExprKind::Match { arms, .. } = &mut expr.kind {
                arms[0].span.end = end;
                arms[0].body = Expr::block(rest, Span::new(start, end));
            }
        }
    }
    statements
}

fn is_let_else(statement: &Stmt) -> bool {
    matches!(&statement.kind, StmtKind::Expr { expr }
        if matches!(&expr.kind, ExprKind::Match { arms, .. }
            if arms.last().is_some_and(|arm| arm.requires_exit)))
}

fn arm(pattern: Pattern, body: Expr, span: Span, requires_exit: bool) -> MatchArm {
    MatchArm {
        pattern,
        guard: None,
        guard_used_if: false,
        body,
        alias: None,
        requires_exit,
        span,
    }
}

fn annotate(value: Expr, annotation: super::TypeAnnot) -> Expr {
    let span = value.span;
    let name = Ident {
        name: ANNOTATED_VALUE.into(),
        span,
    };
    let binding = Stmt {
        terminated_with_semicolon: false,
        span,
        kind: StmtKind::Decl {
            decl: Box::new(Decl {
                attrs: Vec::new(),
                visibility: Visibility::Private,
                kind: DeclKind::Let {
                    comptime: false,
                    pattern: Pattern {
                        span,
                        kind: PatternKind::Var(name.clone()),
                    },
                    value,
                    type_annotation: Some(annotation),
                },
                span,
            }),
        },
    };
    let result = Stmt {
        terminated_with_semicolon: false,
        span,
        kind: StmtKind::Expr {
            expr: Box::new(Expr {
                span,
                kind: ExprKind::Identifier(name),
            }),
        },
    };
    Expr::block(vec![binding, result], span)
}
