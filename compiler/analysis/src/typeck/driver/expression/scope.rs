//! `scope` 式と `race` 式を推論する。
use super::super::{
    expr_exits_control_flow, infer_expr_with_state, make_typed, root_value_expr_span, task_escape,
    typed, BuiltinType, Expr, ExprKind, Ident, InferState, Literal, LiteralKind, MatchArm, Pattern,
    PatternKind, Scheme, Span, Type, TypedExprDraft, TypedExprKindDraft, TypedStmtDraft,
    TypedStmtKindDraft,
};
use typed::TaskOperation;
use crate::parser::ast::RaceArm;

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    name: Option<&Ident>,
    body: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    record_outer_uses(body, state);
    let mut env = state.env.enter_scope();
    if let Some(name) = name {
        env.insert(
            name.name.clone(),
            Scheme::simple(Type::app("TaskScope", Vec::new())),
        );
    }
    state
        .loop_context
        .scopes
        .push(state.loop_context.targets.len());
    let mut result = {
        let mut state = InferState {
            env: &mut env,
            var_gen: state.var_gen,
            solver: state.solver,
            constraints: state.constraints,
            stats: state.stats,
            metrics: state.metrics,
            violations: state.violations,
            dict_refs: state.dict_refs,
            context: state.context,
            loop_context: state.loop_context,
        };
        infer_expr_with_state(body, &mut state)
    };
    state.loop_context.scopes.pop();
    // 本体が `return` で終わるときは、`return` の側で調べる。
    if !expr_exits_control_flow(body) {
        let span = root_value_expr_span(body);
        task_escape::record(result.ty.clone(), span, task_escape::Route::Value, state);
    }
    result.span = expr.span;
    run_in_scope(expr, name, result, !expr_exits_control_flow(body))
}

/// 本体を、終わり方によらずタスクを閉じるブロックで包む。
///
/// 本体の `defer` は、タスクの後始末が終わってから動かす。そのため、それぞれの先頭でも閉じる。
/// 閉じる操作は、二度目からは何もしない。
fn run_in_scope(
    expr: &Expr,
    name: Option<&Ident>,
    body: TypedExprDraft,
    completes: bool,
) -> TypedExprDraft {
    let scope = Generated::new(expr, "scope");
    let ty = body.ty.clone();
    let dicts = body.dict_ref_ids.clone();
    let mut opening = scope.open();
    if let Some(name) = name {
        opening.insert(1, scope.bind(&name.name, scope.token()));
    }
    let (statements, tail, defers) = match body.kind {
        TypedExprKindDraft::Block {
            comptime: false,
            statements,
            tail,
            defers,
        } => (statements, tail, defers),
        _ => (Vec::new(), Some(Box::new(body)), Vec::new()),
    };
    let close_first = |deferred: TypedExprDraft| {
        let ty = deferred.ty.clone();
        let dicts = deferred.dict_ref_ids.clone();
        let close = scope.statement(scope.task(TaskOperation::ScopeClose));
        scope.block(vec![close], Some(deferred), Vec::new(), ty, dicts)
    };
    let mut statements: Vec<_> = statements
        .into_iter()
        .map(|statement| match statement.kind {
            TypedStmtKindDraft::Defer { expr } => TypedStmtDraft {
                kind: TypedStmtKindDraft::Defer {
                    expr: Box::new(close_first(*expr)),
                },
                ..statement
            },
            kind => TypedStmtDraft { kind, ..statement },
        })
        .collect();
    let defers = defers.into_iter().map(&close_first).collect();
    let mut tail = tail.map(|tail| *tail);
    if completes {
        let finish = scope.statement(scope.task(TaskOperation::ScopeFinish));
        if let Some(value) = tail.take() {
            let ty = value.ty.clone();
            statements.push(scope.bind("$scope_value", value));
            tail = Some(scope.identifier("$scope_value", ty));
        }
        statements.push(finish);
    }
    let body = scope.block(statements, tail, defers, ty.clone(), Vec::new());
    let close = scope.task(TaskOperation::ScopeClose);
    scope.block(opening, Some(body), vec![close], ty, dicts)
}

/// 展開で作る式。元の式の位置を持つ。
struct Generated<'a> {
    expr: &'a Expr,
    /// スコープの値を入れる変数。利用者の名前とは重ならない。
    token: String,
}

impl<'a> Generated<'a> {
    fn new(expr: &'a Expr, kind: &str) -> Self {
        Self {
            expr,
            token: format!("${kind}{}", expr.span.start),
        }
    }

    fn typed(&self, kind: TypedExprKindDraft, ty: Type) -> TypedExprDraft {
        make_typed(self.expr, kind, ty, Vec::new())
    }

    fn identifier(&self, name: &str, ty: Type) -> TypedExprDraft {
        let ident = Ident {
            name: name.to_owned(),
            span: self.expr.span,
        };
        self.typed(TypedExprKindDraft::Identifier { ident }, ty)
    }

    fn token(&self) -> TypedExprDraft {
        self.identifier(&self.token, Type::app("TaskScope", Vec::new()))
    }

    /// このスコープを対象とする操作。
    fn task(&self, operation: TaskOperation) -> TypedExprDraft {
        let ty = match operation {
            TaskOperation::RaceWait => Type::builtin(BuiltinType::Int),
            _ => Type::builtin(BuiltinType::Unit),
        };
        let argument = Some(Box::new(self.token()));
        self.typed(TypedExprKindDraft::TaskOp { operation, argument }, ty)
    }

    fn statement(&self, expr: TypedExprDraft) -> TypedStmtDraft {
        TypedStmtDraft {
            span: self.expr.span,
            kind: TypedStmtKindDraft::Expr {
                expr: Box::new(expr),
            },
        }
    }

    fn bind(&self, name: &str, value: TypedExprDraft) -> TypedStmtDraft {
        TypedStmtDraft {
            span: self.expr.span,
            kind: TypedStmtKindDraft::Let {
                pattern: typed::TypedPattern {
                    span: self.expr.span,
                    ty: None,
                    kind: typed::TypedPatternKind::Var {
                        name: name.to_owned(),
                    },
                },
                value: Box::new(value),
            },
        }
    }

    /// スコープを始め、退出時に閉じる処理を予約する。
    fn open(&self) -> Vec<TypedStmtDraft> {
        let enter = self.typed(
            TypedExprKindDraft::TaskOp {
                operation: TaskOperation::ScopeEnter,
                argument: None,
            },
            Type::app("TaskScope", Vec::new()),
        );
        vec![
            self.bind(&self.token, enter),
            TypedStmtDraft {
                span: self.expr.span,
                kind: TypedStmtKindDraft::Defer {
                    expr: Box::new(self.task(TaskOperation::ScopeClose)),
                },
            },
        ]
    }

    fn block(
        &self,
        statements: Vec<TypedStmtDraft>,
        tail: Option<TypedExprDraft>,
        defers: Vec<TypedExprDraft>,
        ty: Type,
        dicts: Vec<typed::DictRefId>,
    ) -> TypedExprDraft {
        let mut block = self.typed(
            TypedExprKindDraft::Block {
                comptime: false,
                statements,
                tail: tail.map(Box::new),
                defers,
            },
            ty,
        );
        block.dict_ref_ids = dicts;
        block
    }
}

/// 枝を `match 0 with | 0 -> match join (spawn scope { 式 }) with | パターン -> 右側 | …` として推論する。
///
/// 枝の型の一致、パターンの網羅性、枝の効果を、今ある検査で調べるための形である。
/// 推論した後に [`run_race`] が、すべての枝を始めてから選んだ番号で分岐する形へ組み替える。
pub(in crate::typeck::driver) fn infer_race(
    expr: &Expr,
    arms: &[RaceArm],
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let last = arms.len().saturating_sub(1);
    let branches = arms
        .iter()
        .enumerate()
        .map(|(index, arm)| {
            let work = Expr {
                kind: ExprKind::Join {
                    expr: Box::new(Expr {
                        kind: ExprKind::Spawn {
                            expr: Box::new(Expr {
                                // 枝の中で起動したタスクは、その枝が終わるまでに終わらせる。
                                kind: ExprKind::Scope {
                                    name: None,
                                    body: Box::new(arm.work.clone()),
                                },
                                ..arm.work.clone()
                            }),
                        },
                        ..arm.work.clone()
                    }),
                },
                ..arm.work.clone()
            };
            let body = match &arm.body {
                Some(body) => {
                    let pattern = arm.pattern.clone().unwrap_or(Pattern {
                        kind: PatternKind::Wildcard,
                        span: arm.work.span,
                    });
                    branch(arm.span, work, vec![(pattern, body.clone())])
                }
                None => work,
            };
            let kind = if index == last {
                PatternKind::Wildcard
            } else {
                PatternKind::Literal(number(index).1)
            };
            (
                Pattern {
                    kind,
                    span: arm.span,
                },
                body,
            )
        })
        .collect();
    let (target, _) = number(0);
    let target = Expr {
        span: Span::new(expr.span.start, expr.span.start),
        ..target
    };
    let result = infer_expr_with_state(&branch(expr.span, target, branches), state);
    run_race(expr, result)
}

/// 枝の計算を先にすべて始め、選んだ枝では値を取り出すだけにする。
fn run_race(expr: &Expr, mut result: TypedExprDraft) -> TypedExprDraft {
    let race = Generated::new(expr, "race");
    let TypedExprKindDraft::Match { target, arms, .. } = &mut result.kind else {
        return result;
    };
    let mut statements = race.open();
    for arm in arms {
        let joined = match &mut arm.body.kind {
            TypedExprKindDraft::Match { target, .. } => target,
            _ => &mut arm.body,
        };
        let take = TypedExprKindDraft::TaskOp {
            operation: TaskOperation::RaceTake,
            argument: None,
        };
        let TypedExprKindDraft::Join { expr: task } = std::mem::replace(&mut joined.kind, take)
        else {
            unreachable!("枝の計算は join の形で推論した")
        };
        joined.std_api_id = None;
        // 枝の計算と同じ位置を使うと、位置から式を引く検査が取り違える。
        joined.span = expr.span;
        let TypedExprKindDraft::Spawn { expr: work } = task.kind else {
            unreachable!("枝の計算は spawn の形で推論した")
        };
        statements.push(race.statement(race.typed(
            TypedExprKindDraft::TaskOp {
                operation: TaskOperation::RaceArm,
                argument: Some(work),
            },
            Type::builtin(BuiltinType::Unit),
        )));
    }
    let close = race.task(TaskOperation::ScopeClose);
    let wait = TypedExprDraft {
        ty: target.ty.clone(),
        ..race.task(TaskOperation::RaceWait)
    };
    let ty = target.ty.clone();
    **target = race.block(statements, Some(wait), vec![close], ty, Vec::new());
    result
}

fn number(value: usize) -> (Expr, Literal) {
    let literal = Literal {
        value: LiteralKind::Int {
            value: value as i128,
            raw: value.to_string(),
            base: crate::parser::ast::IntBase::Base10,
        },
    };
    (Expr::literal(literal.clone(), Span::default()), literal)
}

fn branch(span: Span, target: Expr, arms: Vec<(Pattern, Expr)>) -> Expr {
    let arms = arms
        .into_iter()
        .map(|(pattern, body)| MatchArm {
            span: pattern.span,
            pattern,
            guard: None,
            guard_used_if: false,
            body,
            alias: None,
            requires_exit: false,
        })
        .collect();
    Expr {
        kind: ExprKind::Match {
            target: Box::new(target),
            arms,
        },
        span,
    }
}

/// `scope` の外で宣言した名前のうち、`Task` を入れられるものを記録する。
fn record_outer_uses(body: &Expr, state: &mut InferState<'_, '_>) {
    let uses = super::captures::outer_uses(body, &state.stats.local_bindings);
    for (names, written) in [(uses.written, true), (uses.read, false)] {
        for (name, span) in names {
            if state.env.resolves_to_module_scope(&name) {
                continue;
            }
            let Some(ty) = state.env.lookup(&name).map(|item| item.scheme.ty.clone()) else {
                continue;
            };
            let route = if written {
                task_escape::Route::Assign(name)
            } else {
                task_escape::Route::Sink(name)
            };
            task_escape::record(ty, span, route, state);
        }
    }
}
