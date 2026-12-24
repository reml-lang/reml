//! Walks the AST for attribute diagnostics. The caller owns the diagnostic vector, and each check borrows the nodes it needs.

use super::ast::{
    self, ActorSpecDecl, Attribute, Decl, DeclKind, Expr, ExprKind, ExternItem, HandleExpr,
    HandlerDecl, HandlerEntry, ImplDecl, ImplItem, InlineAsmExpr, InterpolatedStringSegment,
    Literal, LiteralKind, LlvmIrExpr, MacroDecl, MatchArm, Module, ModuleBody, Stmt, StmtKind,
    TraitDecl,
};
use super::{validate_extern_ownership_subjects, validate_registered_attributes};
use crate::attribute_registry::AttributeTarget;
use crate::diagnostic::{DiagnosticDomain, DiagnosticSeverity, FrontendDiagnostic};
use crate::error::Recoverability;

/// Checks the common contract for built-in attributes and the syntax specific to `@intrinsic`.
pub(super) fn collect_attribute_diagnostics(
    module: &Module,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    if let Some(header) = &module.header {
        validate_attrs(&header.attrs, AttributeTarget::Module, diagnostics);
    }
    for effect in &module.effects {
        validate_attrs(&effect.attrs, AttributeTarget::Effect, diagnostics);
        for operation in &effect.operations {
            validate_attrs(
                &operation.attrs,
                AttributeTarget::EffectOperation,
                diagnostics,
            );
        }
    }
    for function in &module.functions {
        validate_attrs(&function.attrs, AttributeTarget::Function, diagnostics);
        inspect_expr(&function.body, diagnostics);
    }
    for active in &module.active_patterns {
        validate_attrs(&active.attrs, AttributeTarget::ActivePattern, diagnostics);
        inspect_expr(&active.body, diagnostics);
    }
    for decl in &module.decls {
        inspect_decl(decl, diagnostics);
    }
    for expr in &module.exprs {
        inspect_expr(expr, diagnostics);
    }
}

fn report_intrinsic_error(
    attr: &Attribute,
    message: impl Into<String>,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    let diagnostic = FrontendDiagnostic::new(message)
        .with_severity(DiagnosticSeverity::Error)
        .with_domain(DiagnosticDomain::Parser)
        .with_code("native.intrinsic.invalid_syntax")
        .with_recoverability(Recoverability::Recoverable)
        .with_span(attr.span);
    diagnostics.push(diagnostic);
}

fn intrinsic_literal_arg(attr: &Attribute) -> Option<&str> {
    if attr.args.len() != 1 {
        return None;
    }
    match &attr.args[0].kind {
        ExprKind::Literal(Literal {
            value: LiteralKind::String { value, .. },
        }) => Some(value.as_str()),
        _ => None,
    }
}

fn validate_intrinsic_attr(
    attr: &Attribute,
    allow_on_target: bool,
    target_label: &str,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    if attr.name.name != "intrinsic" {
        return;
    }
    if !allow_on_target {
        report_intrinsic_error(
            attr,
            format!("`@intrinsic` は関数宣言にのみ付与できます（対象: {target_label}）。"),
            diagnostics,
        );
        return;
    }
    if intrinsic_literal_arg(attr).is_none() {
        report_intrinsic_error(
            attr,
            "`@intrinsic(\"llvm.sqrt.f64\")` の形式で intrinsic 名を指定してください。",
            diagnostics,
        );
    }
}

fn validate_attrs(
    attrs: &[Attribute],
    target: AttributeTarget,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    validate_registered_attributes(attrs, target, diagnostics);
    for attr in attrs {
        validate_intrinsic_attr(
            attr,
            matches!(
                target,
                AttributeTarget::Function
                    | AttributeTarget::ImplFunction
                    | AttributeTarget::TraitItem
            ),
            target.label(),
            diagnostics,
        );
    }
}

fn inspect_expr(expr: &Expr, diagnostics: &mut Vec<FrontendDiagnostic>) {
    match &expr.kind {
        ExprKind::InterpolatedString { segments, .. } => inspect_segments(segments, diagnostics),
        ExprKind::Block {
            attrs, statements, ..
        } => inspect_block(attrs, statements, diagnostics),
        ExprKind::Call { callee, args } => inspect_call(callee, args, diagnostics),
        ExprKind::PerformCall { call } => inspect_expr(&call.argument, diagnostics),
        ExprKind::Resume { value } => inspect_expr(value, diagnostics),
        ExprKind::InlineAsm(asm) => inspect_asm(asm, diagnostics),
        ExprKind::LlvmIr(ir) => inspect_llvm_inputs(ir, diagnostics),
        ExprKind::Lambda { body, .. }
        | ExprKind::Loop { body }
        | ExprKind::Unsafe { body }
        | ExprKind::Defer { body }
        | ExprKind::EffectBlock { body, .. }
        | ExprKind::Async { body, .. } => inspect_expr(body, diagnostics),
        ExprKind::AsCast { expr: inner, .. } => inspect_expr(inner, diagnostics),
        ExprKind::Pipe { left, right, .. } | ExprKind::Binary { left, right, .. } => {
            inspect_expr(left, diagnostics);
            inspect_expr(right, diagnostics);
        }
        ExprKind::Unary { expr: inner, .. }
        | ExprKind::Rec { expr: inner }
        | ExprKind::Propagate { expr: inner, .. }
        | ExprKind::Return { value: Some(inner) } => inspect_expr(inner, diagnostics),
        ExprKind::Await { expr: inner }
        | ExprKind::Spawn { expr: inner }
        | ExprKind::Join { expr: inner }
        | ExprKind::Yield { expr: inner } => inspect_expr(inner, diagnostics),
        ExprKind::Break { value } => {
            if let Some(inner) = value {
                inspect_expr(inner, diagnostics);
            }
        }
        ExprKind::Return { value: None } | ExprKind::Continue => {}
        ExprKind::RecordUpdate { target, fields } => {
            inspect_expr(target, diagnostics);
            for field in fields {
                inspect_expr(&field.value, diagnostics);
            }
        }
        ExprKind::FieldAccess { target, .. }
        | ExprKind::TupleAccess { target, .. }
        | ExprKind::Index { target, .. } => inspect_expr(target, diagnostics),
        ExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        } => inspect_if_branches(condition, then_branch, else_branch, diagnostics),
        ExprKind::Match { target, arms } => inspect_match_arms(target, arms, diagnostics),
        ExprKind::While {
            condition, body, ..
        } => {
            inspect_expr(condition, diagnostics);
            inspect_expr(body, diagnostics);
        }
        ExprKind::For { start, end, .. } => {
            inspect_expr(start, diagnostics);
            inspect_expr(end, diagnostics);
        }
        ExprKind::Assign { target, value } => {
            inspect_expr(target, diagnostics);
            inspect_expr(value, diagnostics);
        }
        ExprKind::Handle { handle } => inspect_handler_expr(handle, diagnostics),
        ExprKind::Literal(_)
        | ExprKind::FixityLiteral(_)
        | ExprKind::Identifier(_)
        | ExprKind::ModulePath(_)
        | ExprKind::TypeSelection { .. }
        | ExprKind::WitnessSelection { .. } => {}
    }
}

fn inspect_stmt(stmt: &Stmt, diagnostics: &mut Vec<FrontendDiagnostic>) {
    match &stmt.kind {
        StmtKind::Decl { decl } => inspect_decl(decl, diagnostics),
        StmtKind::Expr { expr } | StmtKind::Defer { expr } => inspect_expr(expr, diagnostics),
        StmtKind::Expect { condition } | StmtKind::Require { condition } => {
            inspect_expr(condition, diagnostics)
        }
        StmtKind::Assign { target, value } => {
            inspect_expr(target, diagnostics);
            inspect_expr(value, diagnostics);
        }
    }
}

fn decl_target(decl: &Decl) -> AttributeTarget {
    match &decl.kind {
        DeclKind::Let { .. } => AttributeTarget::Let,
        DeclKind::Var { .. } => AttributeTarget::Var,
        DeclKind::Const { .. } => AttributeTarget::Const,
        DeclKind::Fn { .. } => AttributeTarget::FunctionSignature,
        DeclKind::Test(_) => AttributeTarget::Test,
        DeclKind::Type { .. } => AttributeTarget::Type,
        DeclKind::Struct(_) => AttributeTarget::Struct,
        DeclKind::Enum(_) => AttributeTarget::Enum,
        DeclKind::Trait(_) => AttributeTarget::Trait,
        DeclKind::Impl(_) => AttributeTarget::Impl,
        DeclKind::Extern { .. } => AttributeTarget::ExternBlock,
        DeclKind::Effect(_) => AttributeTarget::Effect,
        DeclKind::Handler(_) => AttributeTarget::Handler,
        DeclKind::Module(_) => AttributeTarget::ModuleDeclaration,
        DeclKind::Macro(_) => AttributeTarget::Macro,
        DeclKind::ActorSpec(_) => AttributeTarget::ActorSpec,
    }
}

fn inspect_decl(decl: &Decl, diagnostics: &mut Vec<FrontendDiagnostic>) {
    validate_attrs(&decl.attrs, decl_target(decl), diagnostics);
    match &decl.kind {
        DeclKind::Extern { functions, .. } => inspect_extern_functions(functions, diagnostics),
        DeclKind::Handler(handler) => inspect_handler_decl(handler, diagnostics),
        DeclKind::Module(module_decl) => {
            inspect_module_body(&module_decl.body, diagnostics);
        }
        DeclKind::Macro(macro_decl) => inspect_macro_decl(macro_decl, diagnostics),
        DeclKind::ActorSpec(actor_spec) => inspect_actor_spec(actor_spec, diagnostics),
        DeclKind::Let { value, .. }
        | DeclKind::Var { value, .. }
        | DeclKind::Const { value, .. } => {
            inspect_expr(value, diagnostics);
        }
        DeclKind::Effect(effect) => {
            for op in &effect.operations {
                validate_attrs(&op.attrs, AttributeTarget::EffectOperation, diagnostics);
            }
        }
        DeclKind::Trait(trait_decl) => inspect_trait_items(trait_decl, diagnostics),
        DeclKind::Impl(impl_decl) => inspect_impl_items(impl_decl, diagnostics),
        _ => {}
    }
}

fn inspect_module_body(body: &ModuleBody, diagnostics: &mut Vec<FrontendDiagnostic>) {
    for effect in &body.effects {
        validate_attrs(&effect.attrs, AttributeTarget::Effect, diagnostics);
        for operation in &effect.operations {
            validate_attrs(
                &operation.attrs,
                AttributeTarget::EffectOperation,
                diagnostics,
            );
        }
    }
    for function in &body.functions {
        validate_attrs(&function.attrs, AttributeTarget::Function, diagnostics);
        inspect_expr(&function.body, diagnostics);
    }
    for active in &body.active_patterns {
        validate_attrs(&active.attrs, AttributeTarget::ActivePattern, diagnostics);
        inspect_expr(&active.body, diagnostics);
    }
    for decl in &body.decls {
        inspect_decl(decl, diagnostics);
    }
    for expr in &body.exprs {
        inspect_expr(expr, diagnostics);
    }
}

fn inspect_segments(
    segments: &[InterpolatedStringSegment],
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    for segment in segments {
        if let InterpolatedStringSegment::Expr { expr } = segment {
            inspect_expr(expr, diagnostics);
        }
    }
}

fn inspect_block(
    attrs: &[Attribute],
    statements: &[Stmt],
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    validate_attrs(attrs, AttributeTarget::Block, diagnostics);
    for stmt in statements {
        inspect_stmt(stmt, diagnostics);
    }
}

fn inspect_call(callee: &Expr, args: &[Expr], diagnostics: &mut Vec<FrontendDiagnostic>) {
    inspect_expr(callee, diagnostics);
    for arg in args {
        inspect_expr(arg, diagnostics);
    }
}

fn inspect_asm(asm: &InlineAsmExpr, diagnostics: &mut Vec<FrontendDiagnostic>) {
    for output in &asm.outputs {
        inspect_expr(&output.target, diagnostics);
    }
    for input in &asm.inputs {
        inspect_expr(&input.expr, diagnostics);
    }
}

fn inspect_llvm_inputs(ir: &LlvmIrExpr, diagnostics: &mut Vec<FrontendDiagnostic>) {
    for input in &ir.inputs {
        inspect_expr(input, diagnostics);
    }
}

fn inspect_if_branches(
    condition: &Expr,
    then_branch: &Expr,
    else_branch: &Option<Box<Expr>>,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    inspect_expr(condition, diagnostics);
    inspect_expr(then_branch, diagnostics);
    if let Some(branch) = else_branch {
        inspect_expr(branch, diagnostics);
    }
}

fn inspect_match_arms(target: &Expr, arms: &[MatchArm], diagnostics: &mut Vec<FrontendDiagnostic>) {
    inspect_expr(target, diagnostics);
    for arm in arms {
        if let Some(guard) = &arm.guard {
            inspect_expr(guard, diagnostics);
        }
        inspect_expr(&arm.body, diagnostics);
    }
}

fn inspect_handler_expr(handle: &HandleExpr, diagnostics: &mut Vec<FrontendDiagnostic>) {
    inspect_expr(&handle.target, diagnostics);
    for entry in &handle.handler.entries {
        match entry {
            HandlerEntry::Operation { attrs, body, .. } => {
                validate_attrs(attrs, AttributeTarget::HandlerOperation, diagnostics);
                inspect_expr(body, diagnostics);
            }
            HandlerEntry::Return { body, .. } => inspect_expr(body, diagnostics),
        }
    }
}

fn inspect_extern_functions(functions: &[ExternItem], diagnostics: &mut Vec<FrontendDiagnostic>) {
    for func in functions {
        validate_attrs(&func.attrs, AttributeTarget::ExternFunction, diagnostics);
        validate_extern_ownership_subjects(func, diagnostics);
    }
}

fn inspect_handler_decl(handler: &HandlerDecl, diagnostics: &mut Vec<FrontendDiagnostic>) {
    for entry in &handler.entries {
        match entry {
            HandlerEntry::Operation { attrs, body, .. } => {
                validate_attrs(attrs, AttributeTarget::HandlerOperation, diagnostics);
                inspect_expr(body, diagnostics);
            }
            HandlerEntry::Return { body, .. } => inspect_expr(body, diagnostics),
        }
    }
}

fn inspect_macro_decl(macro_decl: &MacroDecl, diagnostics: &mut Vec<FrontendDiagnostic>) {
    for param in &macro_decl.params {
        if let Some(default) = &param.default {
            inspect_expr(default, diagnostics);
        }
    }
    inspect_expr(&macro_decl.body, diagnostics);
}

fn inspect_actor_spec(actor_spec: &ActorSpecDecl, diagnostics: &mut Vec<FrontendDiagnostic>) {
    for param in &actor_spec.params {
        if let Some(default) = &param.default {
            inspect_expr(default, diagnostics);
        }
    }
    inspect_expr(&actor_spec.body, diagnostics);
}

fn inspect_trait_items(trait_decl: &TraitDecl, diagnostics: &mut Vec<FrontendDiagnostic>) {
    for item in &trait_decl.items {
        match &item.kind {
            ast::TraitItemKind::Function { default_body, .. } => {
                validate_attrs(&item.attrs, AttributeTarget::TraitMethod, diagnostics);
                if let Some(body) = default_body {
                    inspect_expr(body, diagnostics);
                }
            }
            ast::TraitItemKind::AssociatedConst { default, .. } => {
                validate_attrs(&item.attrs, AttributeTarget::TraitItem, diagnostics);
                if let Some(value) = default {
                    inspect_expr(value, diagnostics);
                }
            }
            ast::TraitItemKind::AssociatedType { .. } => {
                validate_attrs(&item.attrs, AttributeTarget::TraitItem, diagnostics);
            }
        }
    }
}

fn inspect_impl_items(impl_decl: &ImplDecl, diagnostics: &mut Vec<FrontendDiagnostic>) {
    for item in &impl_decl.items {
        match item {
            ImplItem::Function(function) => {
                validate_attrs(&function.attrs, AttributeTarget::ImplFunction, diagnostics);
                inspect_expr(&function.body, diagnostics);
            }
            ImplItem::Decl(nested) => inspect_decl(nested, diagnostics),
        }
    }
}

#[cfg(test)]
#[path = "attribute_diagnostics_tests.rs"]
mod tests;
