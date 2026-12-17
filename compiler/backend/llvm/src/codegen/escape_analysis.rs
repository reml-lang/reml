//! Conservative intra-procedural escape analysis for short-lived aggregates.
//!
//! Identifies `Record` (and similar aggregate) allocations whose lifetime is
//! strictly bounded by the enclosing function and never cross into a loop,
//! closure capture, mutable variable, heap container, escaping call, or return
//! value, so codegen can place them on the stack instead of heap-allocating.

use super::*;

/// Computes the set of `MirExprId`s in `exprs` that are guaranteed not to
/// escape the current function or outlive a single loop iteration.
pub(in crate::codegen) fn compute_non_escaping_allocs(
    exprs: &[MirExpr],
    body: MirExprId,
) -> HashSet<MirExprId> {
    let expr_map: HashMap<MirExprId, &MirExpr> =
        exprs.iter().map(|expr| (expr.id, expr)).collect();
    let mut escaping_exprs = HashSet::new();
    let mut escaping_vars = HashSet::new();
    let mut loop_exprs = HashSet::new();
    let mut var_inits: HashMap<String, Vec<MirExprId>> = HashMap::new();

    // Anything in return position escapes the function.
    for id in explicit_return::value_positions(body, &expr_map) {
        mark_expr_escaping(id, &expr_map, &mut escaping_exprs, &mut escaping_vars);
    }

    for expr in exprs {
        match &expr.kind {
            MirExprKind::Block { statements, .. } => {
                for stmt in statements {
                    match &stmt.kind {
                        MirStmtKind::Let {
                            pattern,
                            value,
                            mutable,
                        } => {
                            if *mutable {
                                mark_expr_escaping(
                                    *value,
                                    &expr_map,
                                    &mut escaping_exprs,
                                    &mut escaping_vars,
                                );
                            } else if let Some(name) = single_var_pattern_name(pattern) {
                                var_inits.entry(name).or_default().push(*value);
                            } else {
                                mark_expr_escaping(
                                    *value,
                                    &expr_map,
                                    &mut escaping_exprs,
                                    &mut escaping_vars,
                                );
                            }
                        }
                        MirStmtKind::Assign { value, .. } | MirStmtKind::Defer { expr: value } => {
                            mark_expr_escaping(
                                *value,
                                &expr_map,
                                &mut escaping_exprs,
                                &mut escaping_vars,
                            );
                        }
                        MirStmtKind::Expr { .. } => {}
                    }
                }
            }
            MirExprKind::Record { fields, .. } => {
                for field in fields {
                    mark_expr_escaping(
                        field.value,
                        &expr_map,
                        &mut escaping_exprs,
                        &mut escaping_vars,
                    );
                }
            }
            MirExprKind::Tuple { elements } | MirExprKind::Array { elements } => {
                for element in elements {
                    mark_expr_escaping(
                        *element,
                        &expr_map,
                        &mut escaping_exprs,
                        &mut escaping_vars,
                    );
                }
            }
            MirExprKind::Call { callee, args } => {
                mark_expr_escaping(*callee, &expr_map, &mut escaping_exprs, &mut escaping_vars);
                for arg in args {
                    mark_expr_escaping(*arg, &expr_map, &mut escaping_exprs, &mut escaping_vars);
                }
            }
            MirExprKind::Lambda { captures, .. } => {
                for capture in captures {
                    escaping_vars.insert(capture.name.clone());
                }
            }
            MirExprKind::Return { value: Some(value) }
            | MirExprKind::Propagate { expr: value } => {
                mark_expr_escaping(*value, &expr_map, &mut escaping_exprs, &mut escaping_vars);
            }
            MirExprKind::Panic {
                argument: Some(value),
            }
            | MirExprKind::Rec { target: value, .. } => {
                mark_expr_escaping(*value, &expr_map, &mut escaping_exprs, &mut escaping_vars);
            }
            MirExprKind::FormatCall { args, .. } => {
                for arg in args {
                    mark_expr_escaping(*arg, &expr_map, &mut escaping_exprs, &mut escaping_vars);
                }
            }
            MirExprKind::While { condition, body } => {
                collect_subtree_ids(*condition, &expr_map, &mut loop_exprs);
                collect_subtree_ids(*body, &expr_map, &mut loop_exprs);
            }
            MirExprKind::WhileMatch { matched } | MirExprKind::Loop { body: matched } => {
                collect_subtree_ids(*matched, &expr_map, &mut loop_exprs);
            }
            MirExprKind::BreakValue { value } => {
                mark_expr_escaping(*value, &expr_map, &mut escaping_exprs, &mut escaping_vars);
            }
            _ => {}
        }
    }

    // Propagate variable escapes back to their initializing expressions.
    for name in &escaping_vars {
        if let Some(inits) = var_inits.get(name) {
            for init in inits {
                mark_expr_escaping(*init, &expr_map, &mut escaping_exprs, &mut escaping_vars.clone());
            }
        }
    }

    let mut non_escaping = HashSet::new();
    for expr in exprs {
        if let MirExprKind::Record { fields, .. } = &expr.kind {
            if !fields.is_empty()
                && fields.len() <= 12
                && !escaping_exprs.contains(&expr.id)
                && !loop_exprs.contains(&expr.id)
            {
                non_escaping.insert(expr.id);
            }
        }
    }
    non_escaping
}

fn single_var_pattern_name(pattern: &MirPattern) -> Option<String> {
    match &pattern.kind {
        MirPatternKind::Var { name } => Some(name.clone()),
        _ => None,
    }
}

fn mark_expr_escaping(
    id: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    escaping_exprs: &mut HashSet<MirExprId>,
    escaping_vars: &mut HashSet<String>,
) {
    let mut stack = vec![id];
    while let Some(current) = stack.pop() {
        if !escaping_exprs.insert(current) {
            continue;
        }
        let Some(expr) = expr_map.get(&current) else {
            continue;
        };
        match &expr.kind {
            MirExprKind::Identifier { summary } => {
                if let Some(name) = extract_local_name_from_summary(summary) {
                    escaping_vars.insert(name);
                }
            }
            MirExprKind::Block { tail: Some(tail), .. } => {
                stack.push(*tail);
            }
            MirExprKind::IfElse {
                then_branch,
                else_branch,
                ..
            } => {
                stack.push(*then_branch);
                stack.push(*else_branch);
            }
            MirExprKind::Match { arms, .. } => {
                for arm in arms {
                    stack.push(arm.body);
                }
            }
            MirExprKind::EffectBlock { body } | MirExprKind::Unsafe { body } => {
                stack.push(*body);
            }
            _ => {}
        }
    }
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
            MirExprKind::Return { value: Some(v) }
            | MirExprKind::Panic { argument: Some(v) } => stack.push(*v),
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
