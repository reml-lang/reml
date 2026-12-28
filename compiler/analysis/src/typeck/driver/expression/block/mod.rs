//! Builds the block scope and typed expression. The statements module aggregates statements and handles the tail expression.
use super::super::{
    infer_expr_with_state, make_typed, typed, BuiltinType, Expr, ExprKind, InferState, Stmt, Type,
    TypedExprDraft, TypedExprKindDraft, TypedStmtDraft, TypedStmtKindDraft,
};
mod statements;

struct BlockInferenceResult {
    ty: Type,
    dict_ref_ids: Vec<typed::DictRefId>,
    tail_expr: Option<TypedExprDraft>,
    defer_exprs: Vec<TypedExprDraft>,
    statements: Vec<TypedStmtDraft>,
    terminated: bool,
}

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Block {
        statements,
        comptime,
        ..
    } = &expr.kind
    else {
        unreachable!("式dispatchの担当不一致")
    };
    let result = infer_statements(statements, expected, state);
    make_typed(
        expr,
        TypedExprKindDraft::Block {
            comptime: *comptime,
            statements: result.statements,
            tail: result.tail_expr.map(Box::new),
            defers: result.defer_exprs,
        },
        result.ty,
        result.dict_ref_ids,
    )
}

/// Infers a block generated for `expr`: statements, then `body`, then the value of `tail`.
pub(in crate::typeck::driver) fn infer_generated(
    expr: &Expr,
    statements: &[Stmt],
    body: impl FnOnce(&mut InferState<'_, '_>) -> TypedExprDraft,
    tail: &Expr,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let mut env = state.env.enter_scope();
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
    let mut result = BlockInferenceResult {
        ty: Type::builtin(BuiltinType::Unknown),
        dict_ref_ids: Vec::new(),
        tail_expr: None,
        defer_exprs: Vec::new(),
        statements: Vec::new(),
        terminated: false,
    };
    for statement in statements {
        result.infer_statement(statement, None, false, &mut state);
    }
    let body = body(&mut state);
    result.dict_ref_ids.extend(body.dict_ref_ids.clone());
    result.statements.push(TypedStmtDraft {
        span: expr.span,
        kind: TypedStmtKindDraft::Expr {
            expr: Box::new(body),
        },
    });
    let tail = infer_expr_with_state(tail, &mut state);
    result.dict_ref_ids.extend(tail.dict_ref_ids.clone());
    let ty = tail.ty.clone();
    make_typed(
        expr,
        TypedExprKindDraft::Block {
            comptime: false,
            statements: result.statements,
            tail: Some(Box::new(tail)),
            defers: result.defer_exprs,
        },
        ty,
        result.dict_ref_ids,
    )
}

fn infer_statements(
    statements: &[Stmt],
    expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> BlockInferenceResult {
    let mut block_env = state.env.enter_scope();
    let mut block_state = InferState {
        env: &mut block_env,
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
    let mut result = BlockInferenceResult {
        ty: Type::builtin(BuiltinType::Unknown),
        dict_ref_ids: Vec::new(),
        tail_expr: None,
        defer_exprs: Vec::new(),
        statements: Vec::new(),
        terminated: false,
    };
    for (index, stmt) in statements.iter().enumerate() {
        if index == 0 {
            if let Some(init) = super::list_items::begin(stmt, expected, &mut block_state) {
                result.statements.push(init);
                continue;
            }
        }
        let saved = block_state.loop_context.unreachable_at;
        if result.terminated {
            let depth = block_state.loop_context.targets.len();
            block_state.loop_context.unreachable_at = Some(saved.map_or(depth, |at| at.min(depth)));
        }
        let expected =
            expected.filter(|_| index + 1 == statements.len() && !stmt.terminated_with_semicolon);
        result.infer_statement(
            stmt,
            expected,
            index + 1 == statements.len(),
            &mut block_state,
        );
        block_state.loop_context.unreachable_at = saved;
    }
    result.finish(statements);
    result
}
