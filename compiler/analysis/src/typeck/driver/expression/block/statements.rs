//! Infers statements while preserving dictionary reference and typed statement collection order.
use super::super::super::{
    check_bool_condition, expr_exits_control_flow, infer_binding_with_value, infer_decl,
    infer_expr_with_expected, infer_expr_with_state, lower_typed_pattern, visit_pattern_bindings,
    BuiltinType, Decl, DeclKind, ExprKind, InferState, Pattern, PatternKind, Stmt, StmtKind, Type,
    TypeEnv, TypecheckViolation, TypedExprDraft, TypedExprKindDraft, TypedStmtDraft,
    TypedStmtKindDraft,
};
use super::super::assign;
use super::BlockInferenceResult;

impl BlockInferenceResult {
    pub(super) fn infer_statement(
        &mut self,
        stmt: &Stmt,
        expected: Option<&Type>,
        last: bool,
        state: &mut InferState<'_, '_>,
    ) {
        if self.terminated {
            state
                .violations
                .push(TypecheckViolation::control_flow_unreachable(stmt.span));
        }
        match &stmt.kind {
            StmtKind::Decl { decl } => self.infer_declaration(stmt, decl, state),
            StmtKind::Expr { expr } => {
                let expr_result = if last && !stmt.terminated_with_semicolon {
                    infer_expr_with_expected(expr, expected, state)
                } else {
                    super::super::propagate::statement(
                        expr,
                        state,
                        last && stmt.terminated_with_semicolon,
                    )
                };
                self.ty = expr_result.ty.clone();
                self.dict_ref_ids.extend(expr_result.dict_ref_ids.clone());
                self.statements.push(TypedStmtDraft {
                    span: stmt.span,
                    kind: TypedStmtKindDraft::Expr {
                        expr: Box::new(expr_result.clone()),
                    },
                });
                let always_exits = expr_result.ty.is_never();
                self.tail_expr = Some(expr_result);
                if matches!(expr.kind, ExprKind::Return { .. })
                    || (!state.loop_context.targets.is_empty() && always_exits)
                {
                    self.terminated = true;
                }
            }
            StmtKind::Assign { target, value } => {
                let (statement, dicts) = assign::infer_statement(stmt.span, target, value, state);
                self.dict_ref_ids.extend(dicts);
                self.statements.push(statement);
            }
            StmtKind::Expect { condition } | StmtKind::Require { condition } => {
                let condition_result = infer_expr_with_state(condition, state);
                check_bool_condition(
                    condition.span,
                    &condition_result.ty,
                    state.violations,
                    state.context,
                );
                self.dict_ref_ids
                    .extend(condition_result.dict_ref_ids.clone());
                let kind = match &stmt.kind {
                    StmtKind::Expect { .. } => TypedStmtKindDraft::Expect {
                        condition: Box::new(condition_result),
                    },
                    StmtKind::Require { .. } => TypedStmtKindDraft::Require {
                        condition: Box::new(condition_result),
                    },
                    _ => unreachable!(),
                };
                self.statements.push(TypedStmtDraft {
                    span: stmt.span,
                    kind,
                });
                self.ty = Type::builtin(BuiltinType::Unit);
                self.tail_expr = None;
            }
            StmtKind::Defer { expr } => {
                let previous = std::mem::replace(&mut state.context.in_defer, true);
                let enclosing_loop = std::mem::take(state.loop_context);
                let defer_result = infer_expr_with_state(expr, state);
                *state.loop_context = enclosing_loop;
                state.context.in_defer = previous;
                self.dict_ref_ids.extend(defer_result.dict_ref_ids.clone());
                self.defer_exprs.push(defer_result.clone());
                self.statements.push(TypedStmtDraft {
                    span: stmt.span,
                    kind: TypedStmtKindDraft::Defer {
                        expr: Box::new(defer_result.clone()),
                    },
                });
            }
        }
    }

    fn infer_declaration(&mut self, stmt: &Stmt, decl: &Decl, state: &mut InferState<'_, '_>) {
        match &decl.kind {
            DeclKind::Let {
                pattern,
                value,
                type_annotation,
                ..
            } => {
                let (value_result, stmt_refs) = infer_binding_with_value(
                    pattern,
                    value,
                    state,
                    type_annotation.as_ref(),
                    false,
                );
                self.dict_ref_ids.extend(stmt_refs.clone());
                let value_ty = state.solver.substitution().apply(&value_result.ty);
                record_bound_value_spans(pattern, &value_result, state.env);
                self.statements.push(TypedStmtDraft {
                    span: stmt.span,
                    kind: TypedStmtKindDraft::Let {
                        pattern: lower_typed_pattern(pattern, state.env, Some(&value_ty)),
                        value: Box::new(value_result),
                    },
                });
            }
            DeclKind::Const {
                name,
                value,
                type_annotation,
                ..
            } => {
                let pattern = Pattern {
                    span: name.span,
                    kind: PatternKind::Var(name.clone()),
                };
                let (value_result, stmt_refs) =
                    infer_binding_with_value(&pattern, value, state, Some(type_annotation), false);
                record_bound_value_spans(&pattern, &value_result, state.env);
                self.dict_ref_ids.extend(stmt_refs.clone());
                self.statements.push(TypedStmtDraft {
                    span: stmt.span,
                    kind: TypedStmtKindDraft::Let {
                        pattern: lower_typed_pattern(&pattern, state.env, None),
                        value: Box::new(value_result),
                    },
                });
            }
            DeclKind::Var {
                pattern,
                value,
                type_annotation,
            } => {
                let (value_result, stmt_refs) =
                    infer_binding_with_value(pattern, value, state, type_annotation.as_ref(), true);
                visit_pattern_bindings(pattern, &mut |ident, _| {
                    state.env.record_local_var_span(&ident.name, ident.span);
                });
                self.dict_ref_ids.extend(stmt_refs.clone());
                let value_ty = state.solver.substitution().apply(&value_result.ty);
                self.statements.push(TypedStmtDraft {
                    span: stmt.span,
                    kind: TypedStmtKindDraft::Var {
                        pattern: lower_typed_pattern(pattern, state.env, Some(&value_ty)),
                        value: Box::new(value_result),
                    },
                });
            }
            _ => {
                let stmt_refs = infer_decl(decl, state, None);
                self.dict_ref_ids.extend(stmt_refs);
            }
        }
    }

    pub(super) fn finish(&mut self, statements: &[Stmt]) {
        // The parser represents a block's tail as a StmtKind::Expr. In the typed AST and MIR,
        // keep an effectful tail expression only in the tail position so it runs once.
        let last = statements.last();
        if last.and_then(Stmt::tail_expr).is_some() {
            if matches!(
                self.statements.last().map(|stmt| &stmt.kind),
                Some(TypedStmtKindDraft::Expr { .. })
            ) {
                self.statements.pop();
            }
        } else {
            self.tail_expr = None;
            // 明示的に終えた return も、返却値の型を関数側と照合する。
            let exits = matches!(last.map(|stmt| &stmt.kind), Some(StmtKind::Expr { expr })
                if self.ty.is_never() || expr_exits_control_flow(expr));
            if !exits {
                self.ty = Type::builtin(BuiltinType::Unit);
            }
        }
    }
}

/// 効果検査が不変束縛から初期化式へ辿れるように、リテラル内の要素も対応付ける。
fn record_bound_value_spans(pattern: &Pattern, value: &TypedExprDraft, env: &mut TypeEnv) {
    match (&pattern.kind, &value.kind) {
        (PatternKind::Var(name), _) => record_bound_value(&name.name, value, env),
        (PatternKind::Binding { name, pattern, .. }, _) => {
            record_bound_value(&name.name, value, env);
            record_bound_value_spans(pattern, value, env);
        }
        (PatternKind::Tuple { elements }, TypedExprKindDraft::Tuple { elements: values }) => {
            for (element, value) in elements.iter().zip(values) {
                record_bound_value_spans(element, value, env);
            }
        }
        (PatternKind::Record { fields, .. }, TypedExprKindDraft::Record { fields: values, .. }) => {
            for field in fields {
                let Some((_, value)) = values.iter().find(|(label, _)| label == &field.key.name)
                else {
                    continue;
                };
                if let Some(pattern) = &field.value {
                    record_bound_value_spans(pattern, value, env);
                } else {
                    record_bound_value(&field.key.name, value, env);
                }
            }
        }
        _ => {}
    }
}

fn record_bound_value(name: &str, value: &TypedExprDraft, env: &mut TypeEnv) {
    env.record_local_value_span(name, value.span);
}
