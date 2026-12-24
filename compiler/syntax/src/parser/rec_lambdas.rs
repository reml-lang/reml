//! Checks the shape and assignment position of rec expressions using borrowed AST nodes and diagnostics.
use super::ast::{
    Decl, DeclKind, Expr, ExprKind, HandlerEntry, InlineAsmExpr, InterpolatedStringSegment,
    LlvmIrExpr, MatchArm, Module, Stmt, StmtKind,
};
use crate::diagnostic::{DiagnosticDomain, DiagnosticSeverity, FrontendDiagnostic};
use crate::error::Recoverability;
use crate::span::Span;
/// Detects invalid uses of `rec`.
pub(super) fn collect_rec_lambda_diagnostics(
    module: &Module,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    for function in &module.functions {
        walk_expr(&function.body, diagnostics);
    }
    for active in &module.active_patterns {
        walk_expr(&active.body, diagnostics);
    }
    for decl in &module.decls {
        walk_decl(decl, diagnostics);
    }
    for expr in &module.exprs {
        walk_expr(expr, diagnostics);
    }
}

fn rec_invalid_form(span: Span) -> FrontendDiagnostic {
    FrontendDiagnostic::new("`rec` の後ろは識別子のみ許可されます。")
        .with_severity(DiagnosticSeverity::Error)
        .with_domain(DiagnosticDomain::Parser)
        .with_code("parser.rec.invalid_form")
        .with_recoverability(Recoverability::Recoverable)
        .with_span(span)
}

fn rec_unsupported_position(span: Span) -> FrontendDiagnostic {
    FrontendDiagnostic::new("`rec` を代入対象として使用できません。")
        .with_severity(DiagnosticSeverity::Error)
        .with_domain(DiagnosticDomain::Parser)
        .with_code("parser.rec.unsupported_position")
        .with_recoverability(Recoverability::Recoverable)
        .with_span(span)
}

fn walk_expr(expr: &Expr, diagnostics: &mut Vec<FrontendDiagnostic>) {
    match &expr.kind {
        ExprKind::InterpolatedString { segments, .. } => walk_segments(segments, diagnostics),
        ExprKind::Lambda {
            params: _, body, ..
        } => {
            walk_expr(body, diagnostics);
        }
        ExprKind::Rec { expr: inner } => walk_rec_reference(inner, diagnostics),
        ExprKind::Assign { target, value } => walk_assignment(target, value, diagnostics),
        ExprKind::Call { callee, args } => walk_call(callee, args, diagnostics),
        ExprKind::PerformCall { call } => walk_expr(&call.argument, diagnostics),
        ExprKind::Resume { value } => walk_expr(value, diagnostics),
        ExprKind::InlineAsm(asm) => walk_asm(asm, diagnostics),
        ExprKind::LlvmIr(ir) => walk_llvm_inputs(ir, diagnostics),
        ExprKind::Pipe { left, right, .. } | ExprKind::Binary { left, right, .. } => {
            walk_expr(left, diagnostics);
            walk_expr(right, diagnostics);
        }
        ExprKind::AsCast { expr: inner, .. } => walk_expr(inner, diagnostics),
        ExprKind::Unary { expr: inner, .. }
        | ExprKind::Propagate { expr: inner, .. }
        | ExprKind::Return { value: Some(inner) }
        | ExprKind::Await { expr: inner }
        | ExprKind::Spawn { expr: inner }
        | ExprKind::Join { expr: inner }
        | ExprKind::Yield { expr: inner } => walk_expr(inner, diagnostics),
        ExprKind::Break { value: Some(inner) } => walk_expr(inner, diagnostics),
        ExprKind::RecordUpdate { target, fields } => {
            walk_expr(target, diagnostics);
            for field in fields {
                walk_expr(&field.value, diagnostics);
            }
        }
        ExprKind::FieldAccess { target, .. }
        | ExprKind::TupleAccess { target, .. }
        | ExprKind::Index { target, .. } => walk_expr(target, diagnostics),
        ExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        } => walk_if_branches(condition, then_branch, else_branch, diagnostics),
        ExprKind::Match { target, arms } => walk_match_arms(target, arms, diagnostics),
        ExprKind::While {
            condition, body, ..
        } => {
            walk_expr(condition, diagnostics);
            walk_expr(body, diagnostics);
        }
        ExprKind::For { start, end, .. } => {
            walk_expr(start, diagnostics);
            walk_expr(end, diagnostics);
        }
        ExprKind::Loop { body }
        | ExprKind::Unsafe { body }
        | ExprKind::Defer { body }
        | ExprKind::EffectBlock { body, .. }
        | ExprKind::Async { body, .. } => walk_expr(body, diagnostics),
        ExprKind::Block {
            statements, defers, ..
        } => walk_block(statements, defers, diagnostics),
        ExprKind::Break { value: None }
        | ExprKind::Return { value: None }
        | ExprKind::Continue
        | ExprKind::Literal(_)
        | ExprKind::FixityLiteral(_)
        | ExprKind::Identifier(_)
        | ExprKind::ModulePath(_)
        | ExprKind::TypeSelection { .. }
        | ExprKind::WitnessSelection { .. }
        | ExprKind::Handle { .. } => {}
    }
}

fn walk_stmt(stmt: &Stmt, diagnostics: &mut Vec<FrontendDiagnostic>) {
    match &stmt.kind {
        StmtKind::Decl { decl } => match &decl.kind {
            DeclKind::Let { value, .. }
            | DeclKind::Var { value, .. }
            | DeclKind::Const { value, .. } => walk_expr(value, diagnostics),
            _ => {}
        },
        StmtKind::Expr { expr } | StmtKind::Defer { expr } => walk_expr(expr, diagnostics),
        StmtKind::Expect { condition } | StmtKind::Require { condition } => {
            walk_expr(condition, diagnostics)
        }
        StmtKind::Assign { target, value } => walk_assignment(target, value, diagnostics),
    }
}

fn walk_decl(decl: &Decl, diagnostics: &mut Vec<FrontendDiagnostic>) {
    match &decl.kind {
        DeclKind::Let { value, .. }
        | DeclKind::Var { value, .. }
        | DeclKind::Const { value, .. } => walk_expr(value, diagnostics),
        DeclKind::Handler(handler) => {
            for entry in &handler.entries {
                if let HandlerEntry::Operation { body, .. } = entry {
                    walk_expr(body, diagnostics);
                }
            }
        }
        _ => {}
    }
}

fn walk_segments(
    segments: &[InterpolatedStringSegment],
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    for segment in segments {
        if let InterpolatedStringSegment::Expr { expr } = segment {
            walk_expr(expr, diagnostics);
        }
    }
}

fn walk_rec_reference(inner: &Expr, diagnostics: &mut Vec<FrontendDiagnostic>) {
    if !matches!(inner.kind, ExprKind::Identifier(_)) {
        diagnostics.push(rec_invalid_form(inner.span));
    }
    walk_expr(inner, diagnostics);
}

fn walk_assignment(target: &Expr, value: &Expr, diagnostics: &mut Vec<FrontendDiagnostic>) {
    if matches!(target.kind, ExprKind::Rec { .. }) {
        diagnostics.push(rec_unsupported_position(target.span));
    }
    walk_expr(target, diagnostics);
    walk_expr(value, diagnostics);
}

fn walk_call(callee: &Expr, args: &[Expr], diagnostics: &mut Vec<FrontendDiagnostic>) {
    walk_expr(callee, diagnostics);
    for arg in args {
        walk_expr(arg, diagnostics);
    }
}

fn walk_asm(asm: &InlineAsmExpr, diagnostics: &mut Vec<FrontendDiagnostic>) {
    for output in &asm.outputs {
        walk_expr(&output.target, diagnostics);
    }
    for input in &asm.inputs {
        walk_expr(&input.expr, diagnostics);
    }
}

fn walk_llvm_inputs(ir: &LlvmIrExpr, diagnostics: &mut Vec<FrontendDiagnostic>) {
    for input in &ir.inputs {
        walk_expr(input, diagnostics);
    }
}

fn walk_if_branches(
    condition: &Expr,
    then_branch: &Expr,
    else_branch: &Option<Box<Expr>>,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    walk_expr(condition, diagnostics);
    walk_expr(then_branch, diagnostics);
    if let Some(branch) = else_branch.as_deref() {
        walk_expr(branch, diagnostics);
    }
}

fn walk_match_arms(target: &Expr, arms: &[MatchArm], diagnostics: &mut Vec<FrontendDiagnostic>) {
    walk_expr(target, diagnostics);
    for arm in arms {
        if let Some(guard) = &arm.guard {
            walk_expr(guard, diagnostics);
        }
        walk_expr(&arm.body, diagnostics);
    }
}

fn walk_block(statements: &[Stmt], defers: &[Expr], diagnostics: &mut Vec<FrontendDiagnostic>) {
    for stmt in statements {
        walk_stmt(stmt, diagnostics);
    }
    for defer in defers {
        walk_expr(defer, diagnostics);
    }
}

#[cfg(test)]
#[path = "rec_lambdas_tests.rs"]
mod tests;
