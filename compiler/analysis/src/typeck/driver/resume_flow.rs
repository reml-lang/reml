//! 操作節における継続のワンショット制約を検査する。
use super::{
    push_typed_expr_children, typed, visit_typed_expr, Literal, LiteralKind, TypecheckViolation,
};
use typed::{TypedExpr, TypedExprKind as Expr, TypedStmtKind as Stmt};

#[derive(Clone, Copy, Eq, PartialEq)]
enum Continuation {
    Available,
    Consumed,
    Exits,
}

impl Continuation {
    fn merge(self, other: Self) -> Self {
        match (self, other) {
            (Self::Exits, state) | (state, Self::Exits) => state,
            (Self::Consumed, Self::Consumed) => Self::Consumed,
            _ => Self::Available,
        }
    }
}

pub(super) fn check(module: &typed::TypedModule) -> Vec<TypecheckViolation> {
    let roots = module
        .functions
        .iter()
        .map(|item| &item.body)
        .chain(module.active_patterns.iter().map(|item| &item.body))
        .chain(module.actor_specs.iter().map(|item| &item.body))
        .chain(module.tests.iter().map(|item| &item.body))
        .chain(module.module_bindings.iter().map(|item| &item.value));
    let mut violations = Vec::new();
    for root in roots {
        visit_typed_expr(root, &mut |expr| {
            if let Expr::Handle { handler, .. } = &expr.kind {
                for entry in &handler.entries {
                    if let typed::TypedHandlerEntry::Operation { body, .. } = entry {
                        analyze(body, Continuation::Available, &mut violations);
                    }
                }
            }
        });
    }
    violations.sort_by_key(|item| item.span.map(|span| (span.start, span.end)));
    violations.dedup_by_key(|item| item.span);
    violations
}

fn analyze(
    expr: &TypedExpr,
    state: Continuation,
    violations: &mut Vec<TypecheckViolation>,
) -> Continuation {
    use Continuation::{Available, Consumed, Exits};
    if state == Exits {
        return state;
    }
    let check = |expr, state, violations: &mut Vec<_>| analyze(expr, state, violations);
    match &expr.kind {
        Expr::Resume { value } => match check(value, state, violations) {
            Consumed => {
                violations.push(TypecheckViolation::handler_resume_already_used(expr.span));
                Exits
            }
            Available => Consumed,
            Exits => Exits,
        },
        Expr::Block {
            statements, tail, ..
        } => {
            let mut state = state;
            for stmt in statements {
                state = match &stmt.kind {
                    Stmt::Let { value, .. } | Stmt::Var { value, .. } => {
                        check(value, state, violations)
                    }
                    Stmt::Expr { expr } => check(expr, state, violations),
                    Stmt::Assign { target, value, .. } => {
                        let state = check(target, state, violations);
                        check(value, state, violations)
                    }
                    Stmt::Expect { condition } | Stmt::Require { condition } => {
                        check(condition, state, violations)
                    }
                    Stmt::Defer { .. } => state,
                };
            }
            if let Some(tail) = tail {
                state = check(tail, state, violations);
            }
            for stmt in statements.iter().rev() {
                if let Stmt::Defer { expr } = &stmt.kind {
                    state = check(expr, state, violations);
                }
            }
            state
        }
        Expr::IfElse {
            condition,
            then_branch,
            else_branch,
        } => {
            let state = check(condition, state, violations);
            match bool_literal(condition) {
                Some(true) => check(then_branch, state, violations),
                Some(false) => check(else_branch, state, violations),
                None => check(then_branch, state, violations).merge(check(
                    else_branch,
                    state,
                    violations,
                )),
            }
        }
        Expr::Match { target, arms, .. } => {
            let state = check(target, state, violations);
            arms.iter().fold(Exits, |merged, arm| {
                let with_guard = arm
                    .guard
                    .as_ref()
                    .map_or(state, |guard| check(guard, state, violations));
                merged.merge(check(&arm.body, with_guard, violations))
            })
        }
        Expr::Binary {
            operator,
            left,
            right,
        } if matches!(operator.as_str(), "&&" | "||") => {
            let state = check(left, state, violations);
            let short_circuit_value = operator == "||";
            match bool_literal(left) {
                Some(value) if value == short_circuit_value => state,
                Some(_) => check(right, state, violations),
                None => state.merge(check(right, state, violations)),
            }
        }
        Expr::While {
            condition, body, ..
        } => {
            let state = check(condition, state, violations);
            if bool_literal(condition) != Some(false) {
                check(body, state, violations);
            }
            state
        }
        Expr::For { iterator, body, .. } => {
            let state = check(iterator, state, violations);
            check(body, state, violations);
            state
        }
        Expr::Handle { target, .. } => {
            check(target, state, violations);
            state
        }
        Expr::Return { value } => {
            if let Some(value) = value {
                check(value, state, violations);
            }
            Exits
        }
        Expr::LoopControl { .. } => Exits,
        Expr::Call {
            callee,
            args,
            evaluation_order,
            ..
        } => {
            let mut state = check(callee, state, violations);
            if evaluation_order.is_empty() {
                for argument in args {
                    state = check(argument, state, violations);
                }
            } else {
                for index in evaluation_order {
                    state = check(&args[*index], state, violations);
                }
            }
            if let Expr::Lambda { body, .. } = &callee.kind {
                state.merge(check(body, state, violations))
            } else {
                state
            }
        }
        _ => {
            let mut children = Vec::new();
            push_typed_expr_children(expr, false, &mut children);
            children
                .into_iter()
                .fold(state, |state, child| check(child, state, violations))
        }
    }
}

fn bool_literal(expr: &TypedExpr) -> Option<bool> {
    match &expr.kind {
        Expr::Literal(Literal {
            value: LiteralKind::Bool { value },
        }) => Some(*value),
        _ => None,
    }
}
