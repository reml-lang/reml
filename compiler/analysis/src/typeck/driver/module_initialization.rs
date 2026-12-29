//! Derives the value dependencies that must be evaluated during initialization from typed MIR.

use super::{
    collect_pattern_binding_spans, lower_typed_pattern, mir, typed, HashMap, HashSet, Ident,
    LiteralKind, Pattern, Span, Type, TypeEnv, TypecheckReport, TypecheckStatus,
    TypecheckViolation,
};
use mir::{MirExpr, MirExprId, MirExprKind, MirStmtKind};
use std::collections::BTreeSet;

pub(super) fn lower_pattern_binding(
    pattern: &Pattern,
    value: typed::TypedExpr,
    value_ty: &Type,
    mutable: bool,
    env: &mut TypeEnv,
    local_references: &mut HashSet<Span>,
) -> Vec<typed::TypedModuleBinding> {
    use typed::{TypedExprKind, TypedModuleBinding, TypedStmt, TypedStmtKind};

    let mut seen = HashSet::new();
    let mut elements = Vec::new();
    for (name, span) in collect_pattern_binding_spans(pattern) {
        if !seen.insert(name.clone()) {
            continue;
        }
        if let Some(binding) = env.lookup(&name) {
            let ty = binding.scheme.ty.identity_label();
            env.mark_module_value(&name);
            local_references.insert(span);
            elements.push((name, span, ty));
        }
    }
    if elements.is_empty() {
        return Vec::new();
    }

    // 初期化とパターン照合を一度だけ行い、その結果を既存のモジュール束縛に保存する。
    let span = pattern.span;
    let shared_name = format!("$binding${}", span.start);
    let tuple_ty = format!(
        "Tuple<{}>",
        elements
            .iter()
            .map(|(_, _, ty)| ty.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let shared = identifier(shared_name.clone(), span, tuple_ty.clone());
    let mut bindings = Vec::with_capacity(elements.len() + 1);
    let dict_ref_ids = value.dict_ref_ids.clone();
    let tuple = typed_expr(
        span,
        tuple_ty.clone(),
        TypedExprKind::Tuple {
            elements: elements
                .iter()
                .map(|(name, span, ty)| identifier(name.clone(), *span, ty.clone()))
                .collect(),
        },
    );
    let block = TypedExprKind::Block {
        comptime: false,
        statements: vec![TypedStmt {
            span,
            kind: TypedStmtKind::Let {
                pattern: lower_typed_pattern(pattern, env, Some(value_ty)),
                value,
            },
        }],
        tail: Some(Box::new(tuple)),
        defers: Vec::new(),
    };
    bindings.push(TypedModuleBinding {
        name: shared_name,
        span,
        mutable: false,
        ty: tuple_ty.clone(),
        value: typed::TypedExpr {
            dict_ref_ids,
            ..typed_expr(span, tuple_ty, block)
        },
    });
    for (index, (name, span, ty)) in elements.into_iter().enumerate() {
        let projection = TypedExprKind::TupleAccess {
            target: Box::new(shared.clone()),
            index: index as u32,
        };
        bindings.push(TypedModuleBinding {
            name,
            span,
            mutable,
            ty: ty.clone(),
            value: typed_expr(span, ty, projection),
        });
    }
    bindings
}

fn identifier(name: String, span: Span, ty: String) -> typed::TypedExpr {
    typed_expr(
        span,
        ty,
        typed::TypedExprKind::Identifier {
            ident: Ident { name, span },
        },
    )
}

fn typed_expr(span: Span, ty: String, kind: typed::TypedExprKind) -> typed::TypedExpr {
    typed::TypedExpr {
        span,
        ty,
        kind,
        std_api_id: None,
        runtime_call_id: None,
        factory_layout: None,
        dict_ref_ids: Vec::new(),
    }
}

#[derive(Default)]
struct References<'a> {
    bindings: BTreeSet<&'a str>,
    calls: BTreeSet<&'a str>,
}

struct Body<'a> {
    exprs: HashMap<MirExprId, &'a MirExpr>,
    locals: Option<&'a HashSet<Span>>,
}

impl<'a> Body<'a> {
    fn name(&self, id: MirExprId) -> Option<&'a str> {
        let expression = self.exprs.get(&id)?;
        let MirExprKind::Identifier { ident } = &expression.kind else {
            return None;
        };
        if expression.std_api_id.is_some()
            || self.locals.is_some_and(|spans| spans.contains(&ident.span))
        {
            return None;
        }
        Some(&ident.name)
    }

    fn bool_literal(&self, id: MirExprId) -> Option<bool> {
        match &self.exprs.get(&id)?.kind {
            MirExprKind::Literal(literal) => match literal.value {
                LiteralKind::Bool { value } => Some(value),
                _ => None,
            },
            _ => None,
        }
    }

    // The return value indicates whether evaluation can be assumed to continue to the following expression.
    fn visit(&self, id: MirExprId, refs: &mut References<'a>) -> bool {
        let Some(expr) = self.exprs.get(&id) else {
            return false;
        };
        match &expr.kind {
            MirExprKind::Identifier { .. } => {
                refs.bindings.extend(self.name(id));
                true
            }
            MirExprKind::Call {
                callee,
                args,
                extern_binding,
            } => {
                if !self.visit(*callee, refs) || !args.iter().all(|id| self.visit(*id, refs)) {
                    return false;
                }
                if extern_binding.is_none()
                    && expr.std_api_id.is_none()
                    && expr.runtime_call_id.is_none()
                {
                    refs.calls.extend(self.name(*callee));
                }
                true
            }
            MirExprKind::Block {
                statements, tail, ..
            } => {
                statements.iter().all(|stmt| match &stmt.kind {
                    MirStmtKind::Let { value, .. }
                    | MirStmtKind::Expr { expr: value }
                    | MirStmtKind::Expect { condition: value } => self.visit(*value, refs),
                    MirStmtKind::Assign { target, value } => {
                        self.visit(*target, refs) && self.visit(*value, refs)
                    }
                    MirStmtKind::Require { condition } => {
                        self.visit(*condition, refs);
                        false
                    }
                    MirStmtKind::Defer { .. } => true,
                }) && tail.is_none_or(|tail| self.visit(tail, refs))
            }
            MirExprKind::IfElse {
                condition,
                then_branch,
                else_branch,
            } => {
                if !self.visit(*condition, refs) {
                    return false;
                }
                if let Some(test) = self.bool_literal(*condition) {
                    return self.visit(if test { *then_branch } else { *else_branch }, refs);
                }
                let mut left = References::default();
                let mut right = References::default();
                let left_continues = self.visit(*then_branch, &mut left);
                let right_continues = self.visit(*else_branch, &mut right);
                refs.bindings
                    .extend(left.bindings.intersection(&right.bindings).copied());
                refs.calls
                    .extend(left.calls.intersection(&right.calls).copied());
                left_continues && right_continues
            }
            MirExprKind::Binary {
                operator,
                left,
                right,
            } => {
                if !self.visit(*left, refs) {
                    return false;
                }
                match operator.as_str() {
                    "&&" | "and" if self.bool_literal(*left) != Some(true) => true,
                    "||" | "or" if self.bool_literal(*left) != Some(false) => true,
                    _ => self.visit(*right, refs),
                }
            }
            MirExprKind::AsCast { expr, .. }
            | MirExprKind::FunctionAddress { function: expr }
            | MirExprKind::FieldAccess { target: expr, .. }
            | MirExprKind::TupleAccess { target: expr, .. }
            | MirExprKind::ArrayLength { target: expr }
            | MirExprKind::ArrayRepeat { value: expr, .. }
            | MirExprKind::Unsafe { body: expr }
            | MirExprKind::EffectBlock { body: expr } => self.visit(*expr, refs),
            MirExprKind::Index { target, index } => {
                self.visit(*target, refs) && self.visit(*index, refs)
            }
            MirExprKind::Tuple { elements }
            | MirExprKind::Array { elements }
            | MirExprKind::FormatCall { args: elements, .. }
            | MirExprKind::LlvmIr {
                inputs: elements, ..
            } => elements.iter().all(|id| self.visit(*id, refs)),
            MirExprKind::Record { fields, .. } => {
                fields.iter().all(|field| self.visit(field.value, refs))
            }
            MirExprKind::Return { value } | MirExprKind::Panic { argument: value } => {
                if let Some(value) = value {
                    self.visit(*value, refs);
                }
                false
            }
            MirExprKind::Loop { body } | MirExprKind::BreakValue { value: body } => {
                self.visit(*body, refs);
                false
            }
            MirExprKind::Match { target, .. }
            | MirExprKind::While {
                condition: target, ..
            }
            | MirExprKind::WhileMatch { matched: target }
            | MirExprKind::IterOpen { source: target }
            | MirExprKind::IterNext { cursor: target }
            | MirExprKind::For {
                iterator: target, ..
            }
            | MirExprKind::Propagate { expr: target } => {
                self.visit(*target, refs);
                false
            }
            // Constructing the value and evaluating its body are independent.
            MirExprKind::Literal(_) | MirExprKind::Lambda { .. } | MirExprKind::Async { .. } => {
                true
            }
            _ => false,
        }
    }
}

pub(super) fn reject_cycles(report: &mut TypecheckReport, entry_owner: Option<&str>) {
    if !report.can_publish_mir() || report.mir.module_bindings.is_empty() {
        return;
    }
    let bindings: HashMap<_, _> = report
        .mir
        .module_bindings
        .iter()
        .map(|binding| (binding.name.as_str(), binding))
        .collect();
    let functions: HashMap<_, _> = report
        .mir
        .functions
        .iter()
        .filter(|function| !function.is_async)
        .map(|function| {
            let body = Body {
                exprs: function.exprs.iter().map(|expr| (expr.id, expr)).collect(),
                locals: report.local_references.get(&function.name),
            };
            let mut refs = References::default();
            body.visit(function.body, &mut refs);
            (function.name.as_str(), refs)
        })
        .collect();
    let mut edges = HashMap::new();
    for binding in &report.mir.module_bindings {
        let mut seen = HashSet::new();
        let mut pending = vec![binding.function.as_str()];
        let mut dependencies = BTreeSet::new();
        while let Some(name) = pending.pop() {
            if seen.insert(name) {
                if let Some(refs) = functions.get(name) {
                    dependencies.extend(
                        refs.bindings
                            .iter()
                            .copied()
                            .filter(|name| bindings.contains_key(name)),
                    );
                    pending.extend(refs.calls.iter().copied());
                }
            }
        }
        edges.insert(binding.name.as_str(), dependencies);
    }

    let mut complete = HashSet::new();
    for binding in &report.mir.module_bindings {
        if let Some(cycle) = find_cycle(&binding.name, &edges, &mut Vec::new(), &mut complete) {
            let span = cycle.iter().find_map(|name| {
                let from_entry = entry_owner.is_none_or(|owner| {
                    name.rsplit_once('.')
                        .is_some_and(|(module, _)| module == owner)
                });
                from_entry.then(|| bindings[name].span)
            });
            report
                .violations
                .push(TypecheckViolation::module_initialization_cycle(
                    span, &cycle,
                ));
            report.status = TypecheckStatus::Partial;
            break;
        }
    }
}

fn find_cycle<'a>(
    name: &'a str,
    edges: &HashMap<&'a str, BTreeSet<&'a str>>,
    path: &mut Vec<&'a str>,
    complete: &mut HashSet<&'a str>,
) -> Option<Vec<&'a str>> {
    if let Some(start) = path.iter().position(|active| *active == name) {
        let mut cycle = path[start..].to_vec();
        cycle.push(name);
        return Some(cycle);
    }
    if complete.contains(name) {
        return None;
    }
    path.push(name);
    for dependency in &edges[name] {
        if let Some(cycle) = find_cycle(dependency, edges, path, complete) {
            return Some(cycle);
        }
    }
    path.pop();
    complete.insert(name);
    None
}
