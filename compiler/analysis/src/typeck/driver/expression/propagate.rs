//! Infers propagation expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    infer_expr_with_state, make_typed, BuiltinType, ContextKind, Expr, ExprKind, InferState,
    PropagateCarrier, PropagateRequirement, Type, TypecheckViolation, TypedExprDraft,
    TypedExprKindDraft,
};

use super::super::{expand_type_aliases, task_escape, task_type, infer_expr_with_expected, TypecheckViolationKind};
use crate::parser::ast::Propagation;

pub(in crate::typeck::driver) fn active(state: &InferState<'_, '_>) -> bool {
    state.loop_context.try_block.is_some() && !state.context.in_defer
}

pub(super) fn warn(expr: &Expr, state: &mut InferState<'_, '_>, code: &'static str, message: &str) {
    let mut diagnostic = TypecheckViolation::record_field_error(expr.span, code, message.into());
    diagnostic.kind = TypecheckViolationKind::PropagationLint;
    diagnostic.notes.clear();
    state.violations.push(diagnostic);
}

fn error(expr: &Expr, state: &mut InferState<'_, '_>, code: &'static str, message: &str) {
    let mut diagnostic = TypecheckViolation::record_field_error(expr.span, code, message.into());
    diagnostic.notes.clear();
    state.violations.push(diagnostic);
}

// 合流点で同じ値を二度開かない。復帰して合流しない経路は数えない。
#[derive(PartialEq, Eq)]
enum Tail {
    Raw,
    Opened,
    Mixed,
    Exit,
}

fn merge(a: Tail, b: Tail) -> Tail {
    match (a, b) {
        (Tail::Exit, x) | (x, Tail::Exit) => x,
        (x, y) if x == y => x,
        _ => Tail::Mixed,
    }
}

fn tail(expr: &Expr) -> Tail {
    match &expr.kind {
        ExprKind::Propagate {
            mode: Propagation::Keep,
            ..
        } => Tail::Raw,
        ExprKind::Propagate { .. } => Tail::Opened,
        ExprKind::Pipe {
            left,
            right,
            backward_operator,
        } => {
            let last = if backward_operator.is_some() {
                left
            } else {
                right
            };
            match &last.kind {
                ExprKind::Propagate { expr, .. } if matches!(expr.kind, ExprKind::Call { .. }) => {
                    Tail::Opened
                }
                ExprKind::Pipe {
                    backward_operator: Some(_),
                    ..
                } => tail(last),
                _ => Tail::Raw,
            }
        }
        ExprKind::Block { statements, .. } => statements
            .last()
            .and_then(|stmt| stmt.tail_expr())
            .map_or(Tail::Raw, tail),
        ExprKind::Unsafe { body } => tail(body),
        ExprKind::IfElse {
            then_branch,
            else_branch: Some(other),
            ..
        } => merge(tail(then_branch), tail(other)),
        ExprKind::Match { arms, .. } => arms
            .iter()
            .map(|arm| tail(&arm.body))
            .fold(Tail::Exit, merge),
        ExprKind::Return { .. } | ExprKind::Break { .. } | ExprKind::Continue => Tail::Exit,
        _ => Tail::Raw,
    }
}

pub(super) fn warn_lost_error(
    pattern: &super::super::Pattern,
    target: &Expr,
    ty: &Type,
    state: &mut InferState<'_, '_>,
) {
    use crate::parser::ast::PatternKind;
    if !matches!(target.kind, ExprKind::Call { .. } | ExprKind::Pipe { .. })
        || !matches!(&pattern.kind, PatternKind::Constructor { name, .. }
            if name.name.rsplit('.').next() == Some("Ok"))
    {
        return;
    }
    let ty = expand_type_aliases(ty, state.env, state.violations);
    if matches!(ty, Type::App { constructor, arguments } if constructor == "Result" && arguments.len() == 2)
    {
        warn(target, state, "pattern.result.unhandled_error",
            "この照合では一時的な `Result` の `Err` を取り出せません。失敗を扱うには `match`、伝播するには `try` を検討してください");
    }
}

fn carrier(ty: &Type) -> bool {
    matches!(ty, Type::App { constructor, arguments } if
        (constructor == "Result" && arguments.len() == 2) ||
        (constructor == "Option" && arguments.len() == 1))
}

pub(in crate::typeck::driver) fn site(
    expr: &Expr,
    expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    if !active(state) || matches!(expr.kind, ExprKind::Propagate { .. }) {
        return infer_expr_with_expected(expr, expected, state);
    }
    // 期待型によって外側の型や伝播回数を変えない。
    expect_success(expr, expected, state);
    let result = infer_expr_with_state(expr, state);
    let ty = state.solver.substitution().apply(&result.ty);
    let ty = expand_type_aliases(&ty, state.env, state.violations);
    let disposition = tail(expr);
    if carrier(&ty) {
        match disposition {
            Tail::Mixed => error(
                expr,
                state,
                "type.propagate.mixed_paths",
                "分岐ごとに伝播の有無が異なります。すべての経路で `try` の位置を明記してください",
            ),
            Tail::Raw => return infer_operand(expr, result, state),
            _ => {}
        }
    } else if let Type::Var(var) = ty {
        let declared = state
            .context
            .type_generics
            .is_some_and(|params| params.values().any(|v| *v == var));
        if !declared && disposition == Tail::Raw {
            error(expr, state, "type.propagate.ambiguous",
                "結果の外側の型を判定できません。引数の型を明記するか、ブロック外で型を決めるか、`keep let` で保持してください");
        }
    }
    result
}

pub(super) fn statement(
    expr: &Expr,
    state: &mut InferState<'_, '_>,
    discard: bool,
) -> TypedExprDraft {
    let result = site(expr, None, state);
    if active(state) && matches!(result.kind, TypedExprKindDraft::Propagate { .. }) {
        let ty = state.solver.substitution().apply(&result.ty);
        if !discard
            && !matches!(ty, Type::Builtin(BuiltinType::Unit | BuiltinType::Unknown))
            && !ty.is_never()
        {
            error(
                expr,
                state,
                "type.propagate.unused_success",
                "成功値を変数で受けるか、`let _ =` で明示的に捨ててください",
            );
        }
        if !matches!(expr.kind, ExprKind::Propagate { .. }) && tail(expr) == Tail::Raw {
            warn(expr, state, "migration.try_block.intermediate",
                "この操作の失敗で関数から戻ります。保持する場合は `keep let`、その場で扱う場合は `match`、末尾だけなら `let result = { … }` の後に `try result` を使用してください");
        }
    }
    result
}

/// `let p: P = try decode(value)` の `P` を、呼び出しの型引数を決めるために伝える。
fn expect_success(expr: &Expr, expected: Option<&Type>, state: &mut InferState<'_, '_>) {
    state.stats.expected_success = expected
        .filter(|_| matches!(expr.kind, ExprKind::Call { .. }))
        .map(|ty| (expr.span, ty.clone()));
}

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Propagate { expr: inner, mode } = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    match mode {
        Propagation::Keep => {
            if !active(state) {
                error(
                    expr,
                    state,
                    "type.propagate.keep_outside",
                    "`keep let` と `keep var` は `try { … }` の自動伝播範囲で使用してください",
                );
            }
            infer_expr_with_state(inner, state)
        }
        Propagation::Block => {
            let start = state.stats.propagate_requirements.len();
            let before = state.violations.len();
            let previous = state.loop_context.try_block.replace(expr.span);
            let mut result = site(inner, None, state);
            if tail(inner) == Tail::Exit {
                result.ty = Type::app("Never", Vec::new());
            }
            state.loop_context.try_block = previous;
            if state.stats.propagate_requirements.len() == start && state.violations.len() == before
            {
                if state
                    .context
                    .root_return_ty
                    .is_some_and(|ty| !carrier(ty) && !matches!(ty, Type::Var(_)))
                    || state.context.kind != ContextKind::Function
                    || state.context.in_defer
                {
                    state
                        .violations
                        .push(TypecheckViolation::propagate_outside_boundary(
                            expr.span,
                            state.context.name.map(str::to_owned),
                        ));
                } else {
                    warn(
                        expr,
                        state,
                        "type.propagate.empty_block",
                        "伝播する操作がありません。通常のブロックにできます",
                    );
                }
            }
            result
        }
        Propagation::Explicit if matches!(inner.kind, ExprKind::Spawn { .. }) => {
            infer_spawn(expr, inner, expected, state)
        }
        Propagation::Binding | Propagation::Explicit => {
            let before = state.violations.len();
            expect_success(inner, expected, state);
            let result = infer_expr_with_state(inner, state);
            let hint = match &result.kind {
                TypedExprKindDraft::FieldAccess { target, field } => {
                    Some((target, format!(".{}", field.name)))
                }
                TypedExprKindDraft::Index { target, .. } => Some((target, "[i]".into())),
                TypedExprKindDraft::Call { callee, .. } => Some((callee, "(…)".into())),
                _ => None,
            }
            .and_then(|(target, suffix)| {
                let ty = state.solver.substitution().apply(&target.ty);
                if !carrier(&ty) {
                    return None;
                }
                let name = match &target.kind {
                    TypedExprKindDraft::Call { callee, args, .. } if args.is_empty() => {
                        match &callee.kind {
                            TypedExprKindDraft::Identifier { ident, .. } => {
                                format!("{}()", ident.name)
                            }
                            _ => "式".into(),
                        }
                    }
                    _ => "式".into(),
                };
                Some(format!(
                    " 成功値への操作なら `(try {name}){suffix}` のように括弧で囲んでください。"
                ))
            });
            let opened = infer_operand(expr, result, state);
            if let (Some(hint), Some(problem)) = (
                hint,
                state.violations[before..]
                    .iter_mut()
                    .filter(|v| !matches!(v.kind, TypecheckViolationKind::PropagationLint))
                    .min_by_key(|v| v.code != "type.propagate.operand_invalid"),
            ) {
                problem.message.push_str(&hint);
            }
            opened
        }
    }
}

/// `try spawn 式` を推論する。式の `Err` は `scope` が今の関数へ返し、値は成功の `Task` になる。
fn infer_spawn(
    expr: &Expr,
    spawn: &Expr,
    expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    if let (ExprKind::Spawn { expr: work }, Some(Type::App { constructor, arguments })) = (
        &spawn.kind,
        expected.map(|ty| state.solver.substitution().apply(ty)),
    ) {
        if constructor == "Task" && arguments.len() == 1 {
            expect_success(work, Some(&arguments[0]), state);
        }
    }
    let task = infer_expr_with_state(spawn, state);
    let result = match state.solver.substitution().apply(&task.ty) {
        Type::App { arguments, .. } if arguments.len() == 1 => arguments[0].clone(),
        _ => Type::builtin(BuiltinType::Unknown),
    };
    let result = if carrier(&result) {
        result
    } else {
        expand_type_aliases(&result, state.env, state.violations)
    };
    let success = match &result {
        Type::App { constructor, arguments } if constructor == "Result" && arguments.len() == 2 => {
            if state.loop_context.scopes.is_empty() {
                error(expr, state, "language.spawn.try_outside_scope",
                    "`try spawn` の失敗を受け取る `scope` がありません。同じ関数、ラムダ、タスクの中の `scope` に書いてください");
            } else if state.context.kind != ContextKind::Function
                || state.context.handler_return_ty.is_some()
                || state.context.root_expr_span.is_none()
            {
                state.violations.push(TypecheckViolation::propagate_outside_boundary(
                    expr.span,
                    state.context.name.map(str::to_owned),
                ));
            } else {
                task_escape::leaving(&arguments[1], expr.span, task_escape::Route::Error, state);
                state.stats.propagate_requirements.push(PropagateRequirement {
                    span: expr.span,
                    carrier: PropagateCarrier::Result {
                        error: arguments[1].clone(),
                    },
                });
            }
            arguments[0].clone()
        }
        Type::Builtin(BuiltinType::Unknown) => Type::builtin(BuiltinType::Unknown),
        other => {
            let label = other.label();
            error(expr, state, "language.spawn.try_requires_result",
                &format!("`try spawn` の式の型は `Result<T, E>` でなければなりませんが、`{label}` です。失敗しない式は `spawn` で起動してください"));
            state.var_gen.fresh_type()
        }
    };
    let dicts = task.dict_ref_ids.clone();
    make_typed(
        expr,
        TypedExprKindDraft::Propagate {
            expr: Box::new(task),
        },
        task_type(success),
        dicts,
    )
}

pub(super) fn infer_operand(
    expr: &Expr,
    result: TypedExprDraft,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    {
        let dicts = result.dict_ref_ids.clone();
        let resolved = state.solver.substitution().apply(&result.ty);
        // 外側が既知なら成功値の名前を残す。内部のレコードまで展開すると、
        // 提供元のフィールド順が構造型の名前順で上書きされる。
        let resolved = if carrier(&resolved) {
            resolved
        } else {
            expand_type_aliases(&resolved, state.env, state.violations)
        };
        let (ty, carrier) = match &resolved {
            Type::App {
                constructor,
                arguments,
            } if constructor.as_ref() == "Result" && arguments.len() == 2 => (
                arguments[0].clone(),
                Some(PropagateCarrier::Result {
                    error: arguments[1].clone(),
                }),
            ),
            Type::App {
                constructor,
                arguments,
            } if constructor.as_ref() == "Option" && arguments.len() == 1 => {
                (arguments[0].clone(), Some(PropagateCarrier::Option))
            }
            Type::Var(_) | Type::Builtin(BuiltinType::Unknown) => {
                state
                    .violations
                    .push(TypecheckViolation::propagate_operand_invalid(
                        expr.span(),
                        resolved.clone(),
                        state.context.name.map(|name| name.to_string()),
                    ));
                (Type::builtin(BuiltinType::Unknown), None)
            }
            _ => {
                state
                    .violations
                    .push(TypecheckViolation::propagate_operand_invalid(
                        expr.span(),
                        resolved.clone(),
                        state.context.name.map(|name| name.to_string()),
                    ));
                (Type::builtin(BuiltinType::Unknown), None)
            }
        };
        if state.context.in_defer {
            state
                .violations
                .push(TypecheckViolation::defer_control_escape(
                    expr.span(),
                    "try",
                    state.context.name,
                ));
        } else if let Some(carrier) = carrier {
            if state.context.kind != ContextKind::Function
                || state.context.handler_return_ty.is_some()
                || state.context.root_expr_span.is_none()
            {
                state
                    .violations
                    .push(TypecheckViolation::propagate_outside_boundary(
                        expr.span(),
                        state.context.name.map(|name| name.to_string()),
                    ));
            } else {
                if let PropagateCarrier::Result { error } = &carrier {
                    task_escape::leaving(error, expr.span, task_escape::Route::Error, state);
                }
                state
                    .stats
                    .propagate_requirements
                    .push(PropagateRequirement {
                        span: expr.span(),
                        carrier,
                    });
            }
        }
        make_typed(
            expr,
            TypedExprKindDraft::Propagate {
                expr: Box::new(result),
            },
            ty,
            dicts,
        )
    }
}
