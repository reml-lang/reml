//! Reports missing `with` keywords in handle expressions. Borrows the AST and writes to the caller's diagnostic vector.
use super::ast::{
    Decl, DeclKind, Expr, ExprKind, InlineAsmExpr, InterpolatedStringSegment, LlvmIrExpr, MatchArm,
    Module, ModuleBody, Stmt, StmtKind,
};
use crate::diagnostic::{DiagnosticDomain, DiagnosticNote, DiagnosticSeverity, FrontendDiagnostic};
use crate::error::Recoverability;
/// Adds diagnostics for missing `with` keywords in handle expressions.
pub(super) fn collect_effect_handler_diagnostics(
    module: &Module,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    let already_reported = diagnostics.iter().any(|diag| {
        diag.code
            .as_deref()
            .map(|code| code == "effects.handler.missing_with")
            .unwrap_or(false)
            || diag
                .codes
                .iter()
                .any(|code| code == "effects.handler.missing_with")
    });
    if already_reported {
        return;
    }
    for function in &module.functions {
        record(&function.body, diagnostics);
    }
    for active_pattern in &module.active_patterns {
        for param in &active_pattern.params {
            if let Some(default) = &param.default {
                record(default, diagnostics);
            }
        }
        record(&active_pattern.body, diagnostics);
    }
    for decl in &module.decls {
        record_decl(decl, diagnostics);
    }
    for expr in &module.exprs {
        record(expr, diagnostics);
    }
}

fn record(expr: &Expr, diagnostics: &mut Vec<FrontendDiagnostic>) {
    record_handle(expr, diagnostics);
    match &expr.kind {
        ExprKind::Literal(_)
        | ExprKind::FixityLiteral(_)
        | ExprKind::Identifier(_)
        | ExprKind::ModulePath(_)
        | ExprKind::TypeSelection { .. }
        | ExprKind::WitnessSelection { .. } => {}
        ExprKind::InterpolatedString { segments, .. } => record_segments(segments, diagnostics),
        ExprKind::Call { callee, args } => record_call(callee, args, diagnostics),
        ExprKind::PerformCall { call } => record(&call.argument, diagnostics),
        ExprKind::Resume { value } => record(value, diagnostics),
        ExprKind::InlineAsm(asm) => record_asm(asm, diagnostics),
        ExprKind::LlvmIr(ir) => record_llvm_inputs(ir, diagnostics),
        ExprKind::Lambda { body, .. }
        | ExprKind::Loop { body }
        | ExprKind::Unsafe { body }
        | ExprKind::Defer { body }
        | ExprKind::EffectBlock { body, .. }
        | ExprKind::Async { body, .. } => record(body, diagnostics),
        ExprKind::AsCast { expr: inner, .. } => record(inner, diagnostics),
        ExprKind::Pipe { left, right, .. } | ExprKind::Binary { left, right, .. } => {
            record(left, diagnostics);
            record(right, diagnostics);
        }
        ExprKind::Unary { expr: inner, .. }
        | ExprKind::Rec { expr: inner }
        | ExprKind::Propagate { expr: inner, .. }
        | ExprKind::Return { value: Some(inner) } => record(inner, diagnostics),
        ExprKind::Await { expr: inner }
        | ExprKind::Spawn { expr: inner }
        | ExprKind::Join { expr: inner }
        | ExprKind::Yield { expr: inner } => record(inner, diagnostics),
        ExprKind::Break { value } => {
            if let Some(inner) = value {
                record(inner, diagnostics);
            }
        }
        ExprKind::Return { value: None } | ExprKind::Continue => {}
        ExprKind::RecordUpdate { target, fields } => {
            record(target, diagnostics);
            for field in fields {
                record(&field.value, diagnostics);
            }
        }
        ExprKind::FieldAccess { target, .. }
        | ExprKind::TupleAccess { target, .. }
        | ExprKind::Index { target, .. } => record(target, diagnostics),
        ExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        } => record_if_branches(condition, then_branch, else_branch, diagnostics),
        ExprKind::Match { target, arms } => record_match_arms(target, arms, diagnostics),
        ExprKind::While {
            condition, body, ..
        } => {
            record(condition, diagnostics);
            record(body, diagnostics);
        }
        ExprKind::For { start, end, .. } => {
            record(start, diagnostics);
            record(end, diagnostics);
        }
        ExprKind::Block { statements, .. } => record_block(statements, diagnostics),
        ExprKind::Assign { target, value } => {
            record(target, diagnostics);
            record(value, diagnostics);
        }
        ExprKind::Handle { .. } => {}
    }
}

fn record_module_body(body: &ModuleBody, diagnostics: &mut Vec<FrontendDiagnostic>) {
    for function in &body.functions {
        record(&function.body, diagnostics);
    }
    for active_pattern in &body.active_patterns {
        for param in &active_pattern.params {
            if let Some(default) = &param.default {
                record(default, diagnostics);
            }
        }
        record(&active_pattern.body, diagnostics);
    }
    for decl in &body.decls {
        record_decl(decl, diagnostics);
    }
    for expr in &body.exprs {
        record(expr, diagnostics);
    }
}

fn record_handle(expr: &Expr, diagnostics: &mut Vec<FrontendDiagnostic>) {
    if let ExprKind::Handle { handle } = &expr.kind {
        if !handle.with_keyword {
            let mut diagnostic = FrontendDiagnostic::new(
                "`handle expr with handler` 構文で `with` キーワードが欠落しています。",
            )
            .with_severity(DiagnosticSeverity::Error)
            .with_domain(DiagnosticDomain::Parser)
            .with_code("effects.handler.missing_with")
            .with_recoverability(Recoverability::Recoverable)
            .with_span(handle.handler.span);
            diagnostic.add_note(DiagnosticNote::new(
                "effects.handler.fix",
                "`handle emit() with handler Console { ... }` の形式へ修正してください。",
            ));
            diagnostics.push(diagnostic);
        }
        record(&handle.target, diagnostics);
    }
}

fn record_segments(
    segments: &[InterpolatedStringSegment],
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    for segment in segments {
        if let InterpolatedStringSegment::Expr { expr } = segment {
            record(expr, diagnostics);
        }
    }
}

fn record_call(callee: &Expr, args: &[Expr], diagnostics: &mut Vec<FrontendDiagnostic>) {
    record(callee, diagnostics);
    for arg in args {
        record(arg, diagnostics);
    }
}

fn record_asm(asm: &InlineAsmExpr, diagnostics: &mut Vec<FrontendDiagnostic>) {
    for output in &asm.outputs {
        record(&output.target, diagnostics);
    }
    for input in &asm.inputs {
        record(&input.expr, diagnostics);
    }
}

fn record_llvm_inputs(ir: &LlvmIrExpr, diagnostics: &mut Vec<FrontendDiagnostic>) {
    for input in &ir.inputs {
        record(input, diagnostics);
    }
}

fn record_if_branches(
    condition: &Expr,
    then_branch: &Expr,
    else_branch: &Option<Box<Expr>>,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    record(condition, diagnostics);
    record(then_branch, diagnostics);
    if let Some(branch) = else_branch {
        record(branch, diagnostics);
    }
}

fn record_match_arms(target: &Expr, arms: &[MatchArm], diagnostics: &mut Vec<FrontendDiagnostic>) {
    record(target, diagnostics);
    for arm in arms {
        if let Some(guard) = &arm.guard {
            record(guard, diagnostics);
        }
        record(&arm.body, diagnostics);
    }
}

fn record_block(statements: &[Stmt], diagnostics: &mut Vec<FrontendDiagnostic>) {
    for stmt in statements {
        record_stmt(stmt, diagnostics);
    }
}

fn record_stmt(stmt: &Stmt, diagnostics: &mut Vec<FrontendDiagnostic>) {
    match &stmt.kind {
        StmtKind::Decl { decl } => match &decl.kind {
            DeclKind::Let { value, .. }
            | DeclKind::Var { value, .. }
            | DeclKind::Const { value, .. } => record(value, diagnostics),
            _ => {}
        },
        StmtKind::Expr { expr } | StmtKind::Defer { expr } => record(expr, diagnostics),
        StmtKind::Expect { condition } | StmtKind::Require { condition } => {
            record(condition, diagnostics)
        }
        StmtKind::Assign { target, value } => {
            record(target, diagnostics);
            record(value, diagnostics);
        }
    }
}

fn record_decl(decl: &Decl, diagnostics: &mut Vec<FrontendDiagnostic>) {
    match &decl.kind {
        DeclKind::Let { value, .. }
        | DeclKind::Var { value, .. }
        | DeclKind::Const { value, .. } => record(value, diagnostics),
        DeclKind::Module(module_decl) => {
            record_module_body(&module_decl.body, diagnostics);
        }
        DeclKind::Macro(macro_decl) => {
            for param in &macro_decl.params {
                if let Some(default) = &param.default {
                    record(default, diagnostics);
                }
            }
            record(&macro_decl.body, diagnostics);
        }
        DeclKind::ActorSpec(actor_spec) => {
            for param in &actor_spec.params {
                if let Some(default) = &param.default {
                    record(default, diagnostics);
                }
            }
            record(&actor_spec.body, diagnostics);
        }
        _ => {}
    }
}

#[cfg(test)]
#[path = "effect_handlers_tests.rs"]
mod tests;
