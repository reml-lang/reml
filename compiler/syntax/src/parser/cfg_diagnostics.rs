//! AST traversal and target registry for cfg diagnostics. Configuration only builds the registry. The legacy traversal entry point remains disconnected.
use super::ast::{
    Attribute, BinaryOp, EffectCall, Expr, ExprKind, HandleExpr, HandlerEntry, InlineAsmExpr,
    InterpolatedStringSegment, Literal, LiteralKind, LlvmIrExpr, MatchArm, Module, Stmt, StmtKind,
};
use super::RunConfig;
use crate::diagnostic::{DiagnosticDomain, DiagnosticNote, DiagnosticSeverity, FrontendDiagnostic};
use crate::error::Recoverability;
use serde_json::Value;
use std::collections::HashSet;
/// Evaluates `@cfg` attributes and reports invalid targets.
#[allow(dead_code)]
fn collect_cfg_diagnostics(
    module: &Module,
    run_config: &RunConfig,
    diagnostics: &mut Vec<FrontendDiagnostic>,
) {
    let registry = CfgTargetRegistry::from_run_config(run_config);
    if registry.is_empty() {
        return;
    }
    if let Some(header) = &module.header {
        evaluate_cfg_attributes(&header.attrs, diagnostics, &registry);
    }
    for active_pattern in &module.active_patterns {
        evaluate_cfg_attributes(&active_pattern.attrs, diagnostics, &registry);
    }
    for decl in &module.decls {
        evaluate_cfg_attributes(&decl.attrs, diagnostics, &registry);
    }
    for effect in &module.effects {
        for op in &effect.operations {
            evaluate_cfg_attributes(&op.attrs, diagnostics, &registry);
        }
    }
    for function in &module.functions {
        evaluate_cfg_attributes(&function.attrs, diagnostics, &registry);
        inspect_cfg_expr(&function.body, diagnostics, &registry);
    }
    for active_pattern in &module.active_patterns {
        inspect_cfg_expr(&active_pattern.body, diagnostics, &registry);
    }
    for expr in &module.exprs {
        inspect_cfg_expr(expr, diagnostics, &registry);
    }
}

/// Visits expressions that may contain a `@cfg` target.
#[allow(dead_code)]
fn inspect_cfg_expr(
    expr: &Expr,
    diagnostics: &mut Vec<FrontendDiagnostic>,
    registry: &CfgTargetRegistry,
) {
    match &expr.kind {
        ExprKind::InterpolatedString { segments, .. } => {
            inspect_cfg_segments(segments, diagnostics, registry)
        }
        ExprKind::Block {
            attrs, statements, ..
        } => inspect_cfg_block(attrs, statements, diagnostics, registry),
        ExprKind::Lambda { body, .. }
        | ExprKind::Loop { body }
        | ExprKind::Unsafe { body }
        | ExprKind::Defer { body }
        | ExprKind::EffectBlock { body, .. }
        | ExprKind::Async { body, .. }
        | ExprKind::AsCast { expr: body, .. }
        | ExprKind::Return {
            value: Some(body), ..
        } => inspect_cfg_expr(body, diagnostics, registry),
        ExprKind::Pipe { left, right, .. }
        | ExprKind::Binary { left, right, .. }
        | ExprKind::Assign {
            target: left,
            value: right,
        } => {
            inspect_cfg_expr(left, diagnostics, registry);
            inspect_cfg_expr(right, diagnostics, registry);
        }
        ExprKind::Unary { expr: inner, .. }
        | ExprKind::Rec { expr: inner }
        | ExprKind::Propagate { expr: inner, .. }
        | ExprKind::Await { expr: inner }
        | ExprKind::Spawn { expr: inner }
        | ExprKind::Join { expr: inner }
        | ExprKind::Yield { expr: inner }
        | ExprKind::PerformCall {
            call: EffectCall {
                argument: inner, ..
            },
        }
        | ExprKind::Resume { value: inner }
        | ExprKind::FieldAccess { target: inner, .. }
        | ExprKind::TupleAccess { target: inner, .. }
        | ExprKind::Index { target: inner, .. } => {
            inspect_cfg_expr(inner, diagnostics, registry);
        }
        ExprKind::InlineAsm(asm) => inspect_cfg_asm(asm, diagnostics, registry),
        ExprKind::LlvmIr(ir) => inspect_cfg_llvm_inputs(ir, diagnostics, registry),
        ExprKind::Call { callee, args } => inspect_cfg_call(callee, args, diagnostics, registry),
        ExprKind::RecordUpdate { target, fields } => {
            inspect_cfg_expr(target, diagnostics, registry);
            for field in fields {
                inspect_cfg_expr(&field.value, diagnostics, registry);
            }
        }
        ExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        } => inspect_cfg_if_branches(condition, then_branch, else_branch, diagnostics, registry),
        ExprKind::Match { target, arms } => {
            inspect_cfg_match_arms(target, arms, diagnostics, registry)
        }
        ExprKind::While {
            condition, body, ..
        } => {
            inspect_cfg_expr(condition, diagnostics, registry);
            inspect_cfg_expr(body, diagnostics, registry);
        }
        ExprKind::For { start, end, .. } => {
            inspect_cfg_expr(start, diagnostics, registry);
            inspect_cfg_expr(end, diagnostics, registry);
        }
        ExprKind::Handle { handle } => {
            inspect_cfg_handler_operations(handle, diagnostics, registry)
        }
        ExprKind::Identifier(_)
        | ExprKind::ModulePath(_)
        | ExprKind::TypeSelection { .. }
        | ExprKind::WitnessSelection { .. }
        | ExprKind::Literal(_)
        | ExprKind::FixityLiteral(_)
        | ExprKind::Break { value: None }
        | ExprKind::Return { value: None }
        | ExprKind::Continue => {}
        ExprKind::Break { value: Some(inner) } => {
            inspect_cfg_expr(inner, diagnostics, registry);
        }
    }
}

/// Visits statements that may contain a `@cfg` target.
#[allow(dead_code)]
fn inspect_cfg_stmt(
    stmt: &Stmt,
    diagnostics: &mut Vec<FrontendDiagnostic>,
    registry: &CfgTargetRegistry,
) {
    match &stmt.kind {
        StmtKind::Decl { decl } => evaluate_cfg_attributes(&decl.attrs, diagnostics, registry),
        StmtKind::Expr { expr } => inspect_cfg_expr(expr, diagnostics, registry),
        StmtKind::Assign { target, value } => {
            inspect_cfg_expr(target, diagnostics, registry);
            inspect_cfg_expr(value, diagnostics, registry);
        }
        StmtKind::Defer { expr } => inspect_cfg_expr(expr, diagnostics, registry),
        StmtKind::Expect { condition } | StmtKind::Require { condition } => {
            inspect_cfg_expr(condition, diagnostics, registry)
        }
    }
}

/// Evaluates a `@cfg` attribute and adds any diagnostics.
#[allow(dead_code)]
fn evaluate_cfg_attributes(
    attrs: &[Attribute],
    diagnostics: &mut Vec<FrontendDiagnostic>,
    registry: &CfgTargetRegistry,
) {
    for attr in attrs {
        if attr.name.name != "cfg" {
            continue;
        }
        for expr in &attr.args {
            if let Some(target_value) = extract_target_literal(expr) {
                if !registry.is_allowed(&target_value) {
                    diagnostics.push(build_cfg_target_diagnostic(attr, &target_value, registry));
                }
            }
        }
    }
}

/// Extracts the string from a `target = "..."` argument.
#[allow(dead_code)]
fn extract_target_literal(expr: &Expr) -> Option<String> {
    if let ExprKind::Binary {
        operator,
        left,
        right,
    } = &expr.kind
    {
        if matches!(operator, BinaryOp::Eq) && is_target_ident(left) {
            return literal_string(right);
        }
    } else if let ExprKind::Assign { target, value } = &expr.kind {
        if is_target_ident(target) {
            return literal_string(value);
        }
    }
    None
}

/// Checks whether the expression names `target`.
#[allow(dead_code)]
fn is_target_ident(expr: &Expr) -> bool {
    matches!(&expr.kind, ExprKind::Identifier(ident) if ident.name == "target")
}

/// Extracts a string literal.
#[allow(dead_code)]
fn literal_string(expr: &Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::Literal(Literal {
            value: LiteralKind::String { value, .. },
        }) => Some(value.clone()),
        _ => None,
    }
}

/// Builds a diagnostic for an invalid `@cfg` target.
#[allow(dead_code)]
fn build_cfg_target_diagnostic(
    attr: &Attribute,
    value: &str,
    registry: &CfgTargetRegistry,
) -> FrontendDiagnostic {
    let message = format!("未定義ターゲット `{value}` を参照する `@cfg` は評価できません。");
    let mut diagnostic = FrontendDiagnostic::new(message)
        .with_code("language.cfg.unsatisfied_branch")
        .with_severity(DiagnosticSeverity::Error)
        .with_domain(DiagnosticDomain::Parser)
        .with_span(attr.span)
        .with_recoverability(Recoverability::Fatal);
    if let Some(example) = registry.example_label() {
        let note_message =
            format!("`target = \"{example}\"` などサポート済みのプロファイルを利用してください。");
        diagnostic.add_note(DiagnosticNote::new("cfg.target.example", note_message));
    }
    diagnostic
}

/// The targets allowed in `@cfg`.
#[allow(dead_code)]
struct CfgTargetRegistry {
    allowed: HashSet<String>,
}

#[allow(dead_code)]
impl CfgTargetRegistry {
    /// Builds the allowed target set from the run configuration.
    fn from_run_config(run_config: &RunConfig) -> Self {
        let mut allowed = HashSet::new();
        if let Some(target_ext) = run_config.extension("target") {
            record_target_profiles(target_ext, &mut allowed);
        }
        allowed.insert("cli".to_string());
        Self { allowed }
    }

    /// Checks whether the target is allowed.
    fn is_allowed(&self, requested: &str) -> bool {
        let normalized = requested.to_ascii_lowercase();
        self.allowed
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(&normalized))
    }

    /// Checks whether the allowed target set is empty.
    fn is_empty(&self) -> bool {
        self.allowed.is_empty()
    }

    /// Returns example targets for a diagnostic.
    fn example_label(&self) -> Option<String> {
        if self.allowed.contains("cli") {
            return Some("cli".to_string());
        }
        self.allowed.iter().next().cloned()
    }
}

fn inspect_cfg_segments(
    segments: &[InterpolatedStringSegment],
    diagnostics: &mut Vec<FrontendDiagnostic>,
    registry: &CfgTargetRegistry,
) {
    for segment in segments {
        if let InterpolatedStringSegment::Expr { expr } = segment {
            inspect_cfg_expr(expr, diagnostics, registry);
        }
    }
}

fn inspect_cfg_block(
    attrs: &[Attribute],
    statements: &[Stmt],
    diagnostics: &mut Vec<FrontendDiagnostic>,
    registry: &CfgTargetRegistry,
) {
    evaluate_cfg_attributes(attrs, diagnostics, registry);
    for stmt in statements {
        inspect_cfg_stmt(stmt, diagnostics, registry);
    }
}

fn inspect_cfg_asm(
    asm: &InlineAsmExpr,
    diagnostics: &mut Vec<FrontendDiagnostic>,
    registry: &CfgTargetRegistry,
) {
    for output in &asm.outputs {
        inspect_cfg_expr(&output.target, diagnostics, registry);
    }
    for input in &asm.inputs {
        inspect_cfg_expr(&input.expr, diagnostics, registry);
    }
}

fn inspect_cfg_llvm_inputs(
    ir: &LlvmIrExpr,
    diagnostics: &mut Vec<FrontendDiagnostic>,
    registry: &CfgTargetRegistry,
) {
    for input in &ir.inputs {
        inspect_cfg_expr(input, diagnostics, registry);
    }
}

fn inspect_cfg_call(
    callee: &Expr,
    args: &[Expr],
    diagnostics: &mut Vec<FrontendDiagnostic>,
    registry: &CfgTargetRegistry,
) {
    inspect_cfg_expr(callee, diagnostics, registry);
    for arg in args {
        inspect_cfg_expr(arg, diagnostics, registry);
    }
}

fn inspect_cfg_if_branches(
    condition: &Expr,
    then_branch: &Expr,
    else_branch: &Option<Box<Expr>>,
    diagnostics: &mut Vec<FrontendDiagnostic>,
    registry: &CfgTargetRegistry,
) {
    inspect_cfg_expr(condition, diagnostics, registry);
    inspect_cfg_expr(then_branch, diagnostics, registry);
    if let Some(else_branch) = else_branch {
        inspect_cfg_expr(else_branch, diagnostics, registry);
    }
}

fn inspect_cfg_match_arms(
    target: &Expr,
    arms: &[MatchArm],
    diagnostics: &mut Vec<FrontendDiagnostic>,
    registry: &CfgTargetRegistry,
) {
    inspect_cfg_expr(target, diagnostics, registry);
    for arm in arms {
        inspect_cfg_expr(&arm.body, diagnostics, registry);
        if let Some(guard) = &arm.guard {
            inspect_cfg_expr(guard, diagnostics, registry);
        }
    }
}

fn inspect_cfg_handler_operations(
    handle: &HandleExpr,
    diagnostics: &mut Vec<FrontendDiagnostic>,
    registry: &CfgTargetRegistry,
) {
    inspect_cfg_expr(&handle.target, diagnostics, registry);
    for entry in &handle.handler.entries {
        if let HandlerEntry::Operation { attrs, body, .. } = entry {
            evaluate_cfg_attributes(attrs, diagnostics, registry);
            inspect_cfg_expr(body, diagnostics, registry);
        }
    }
}

fn record_target_profiles(target_ext: &Value, allowed: &mut HashSet<String>) {
    if let Some(profile_id) = target_ext.get("profile_id").and_then(Value::as_str) {
        allowed.insert(profile_id.to_string());
    }
    if let Some(detected) = target_ext.get("detected") {
        if let Some(profile_id) = detected.get("profile_id").and_then(Value::as_str) {
            allowed.insert(profile_id.to_string());
        }
    }
    if let Some(extra) = target_ext.get("extra").and_then(Value::as_object) {
        if let Some(value) = extra.get("target").and_then(Value::as_str) {
            allowed.insert(value.to_string());
        }
    }
}

#[cfg(test)]
#[path = "cfg_diagnostics_tests.rs"]
mod tests;
