//! Intra-procedural escape analysis for short-lived records.
//!
//! A record can live on the stack only when nothing keeps its address after the
//! function returns or across loop iterations. The analysis accepts the one
//! shape it can verify: an immutable `let name = { ... }` outside a loop whose
//! name is used only to read fields. Any other use keeps the record on the heap,
//! so a new expression kind cannot silently let a stack address escape.

use super::*;

/// Returns the `Record` expressions in `exprs` that can be stack-allocated.
pub(in crate::codegen) fn compute_non_escaping_allocs(exprs: &[MirExpr]) -> HashSet<MirExprId> {
    let expr_map: HashMap<MirExprId, &MirExpr> = exprs.iter().map(|expr| (expr.id, expr)).collect();
    let mut field_targets = HashSet::new();
    let mut loop_exprs = HashSet::new();
    for expr in exprs {
        match &expr.kind {
            MirExprKind::FieldAccess { target, .. } => {
                field_targets.insert(*target);
            }
            MirExprKind::While { condition, body } => {
                collect_subtree_ids(*condition, &expr_map, &mut loop_exprs);
                collect_subtree_ids(*body, &expr_map, &mut loop_exprs);
            }
            MirExprKind::WhileMatch { matched } | MirExprKind::Loop { body: matched } => {
                collect_subtree_ids(*matched, &expr_map, &mut loop_exprs);
            }
            _ => {}
        }
    }

    // Names whose value is used as a whole somewhere in the function.
    let mut escaping_names = HashSet::new();
    for expr in exprs {
        match &expr.kind {
            MirExprKind::Identifier { summary } if !field_targets.contains(&expr.id) => {
                escaping_names.insert(
                    extract_local_name_from_summary(summary)
                        .unwrap_or_else(|| summary.trim().to_string()),
                );
            }
            MirExprKind::Lambda { captures, .. } => {
                escaping_names.extend(captures.iter().map(|capture| capture.name.clone()));
            }
            _ => {}
        }
    }

    let mut non_escaping = HashSet::new();
    for expr in exprs {
        let MirExprKind::Block { statements, .. } = &expr.kind else {
            continue;
        };
        for statement in statements {
            let MirStmtKind::Let {
                pattern,
                value,
                mutable: false,
            } = &statement.kind
            else {
                continue;
            };
            let MirPatternKind::Var { name } = &pattern.kind else {
                continue;
            };
            let is_record = expr_map.get(value).is_some_and(|value| {
                matches!(&value.kind, MirExprKind::Record { fields, .. }
                    if !fields.is_empty() && fields.len() <= 12)
            });
            if is_record && !escaping_names.contains(name) && !loop_exprs.contains(value) {
                non_escaping.insert(*value);
            }
        }
    }
    non_escaping
}

fn collect_subtree_ids(
    root: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    out: &mut HashSet<MirExprId>,
) {
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        if !out.insert(id) {
            continue;
        }
        let Some(expr) = expr_map.get(&id) else {
            continue;
        };
        match &expr.kind {
            MirExprKind::AsCast { expr: inner, .. }
            | MirExprKind::Propagate { expr: inner }
            | MirExprKind::Rec { target: inner, .. }
            | MirExprKind::FieldAccess { target: inner, .. }
            | MirExprKind::TupleAccess { target: inner, .. }
            | MirExprKind::ArrayRepeat { value: inner, .. }
            | MirExprKind::EffectBlock { body: inner }
            | MirExprKind::Unsafe { body: inner } => stack.push(*inner),
            MirExprKind::FormatCall { args, .. }
            | MirExprKind::Tuple { elements: args }
            | MirExprKind::Array { elements: args } => stack.extend(args.iter().copied()),
            MirExprKind::Record { fields, .. } => {
                stack.extend(fields.iter().map(|field| field.value));
            }
            MirExprKind::Index { target, index } => {
                stack.push(*target);
                stack.push(*index);
            }
            MirExprKind::Call { callee, args } => {
                stack.push(*callee);
                stack.extend(args.iter().copied());
            }
            MirExprKind::Block {
                statements,
                tail,
                defers,
                defer_lifo,
            } => {
                for stmt in statements {
                    match &stmt.kind {
                        MirStmtKind::Let { value, .. }
                        | MirStmtKind::Expr { expr: value }
                        | MirStmtKind::Defer { expr: value } => stack.push(*value),
                        MirStmtKind::Assign { target, value } => {
                            stack.push(*target);
                            stack.push(*value);
                        }
                    }
                }
                if let Some(tail) = tail {
                    stack.push(*tail);
                }
                stack.extend(defers.iter().copied());
                stack.extend(defer_lifo.iter().copied());
            }
            MirExprKind::Return { value: Some(v) } | MirExprKind::Panic { argument: Some(v) } => {
                stack.push(*v)
            }
            MirExprKind::Binary { left, right, .. } => {
                stack.push(*left);
                stack.push(*right);
            }
            MirExprKind::Match { target, arms, .. } => {
                stack.push(*target);
                for arm in arms {
                    if let Some(guard) = arm.guard {
                        stack.push(guard);
                    }
                    stack.push(arm.body);
                }
            }
            MirExprKind::IfElse {
                condition,
                then_branch,
                else_branch,
            } => {
                stack.push(*condition);
                stack.push(*then_branch);
                stack.push(*else_branch);
            }
            MirExprKind::While { condition, body } => {
                stack.push(*condition);
                stack.push(*body);
            }
            MirExprKind::WhileMatch { matched }
            | MirExprKind::Loop { body: matched }
            | MirExprKind::BreakValue { value: matched } => {
                stack.push(*matched);
            }
            _ => {}
        }
    }
}
