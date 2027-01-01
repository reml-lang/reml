//! Handles block scope, tail exits, defer, and ownership transfer.
use super::super::{
    aggregate_projection_is_owned, control_flow_result_is_owned, direct_local_name, emit_block_statement_instrs,
    emit_current_scope_managed_releases, emit_defer_lifo_instrs, emit_managed_value_retain,
    emit_raw_string_owner_call, emit_returned_parameter_retain, emit_typed_fallback_value,
    emit_unit_value, emit_value_expr, expr_binding_requires_managed_retain,
    map_type_token_to_llvm, raw_string_identifier_is_borrowed,
    EmittedValue, LlvmBuilder, LlvmInstr, MirExpr, MirExprId, MirExprKind, MirStmt,
};
use std::collections::HashMap;

pub(in crate::codegen) fn emit(
    expr_id: MirExprId,
    ty: &str,
    statements: &[MirStmt],
    tail: &Option<MirExprId>,
    defer_lifo: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    ssa.push_block_scope();
    let stmt_instrs = emit_block_statement_instrs(statements, *tail, expr_map, ssa);
    if let Some(value) = try_exit(tail, &stmt_instrs, defer_lifo, expr_map, ssa) {
        return value;
    }
    let mut tail_value = if let Some(tail_id) = tail {
        emit_value_expr(*tail_id, expr_map, ssa)
    } else {
        emit_unit_value(ssa)
    };
    if !stmt_instrs.is_empty() {
        let mut instrs = stmt_instrs;
        instrs.append(&mut tail_value.instrs);
        tail_value.instrs = instrs;
    }
    promote_projection(tail, &mut tail_value, expr_map, ssa);
    emit_defer_lifo_instrs(defer_lifo, expr_map, ssa, &mut tail_value.instrs);
    tail_value = coerce_result(expr_id, ty, tail_value, ssa);
    let escaped = tail.and_then(|tail_id| direct_local_name(tail_id, expr_map));
    retain_returned_value(tail, escaped.as_deref(), &mut tail_value, expr_map, ssa);
    tail_value
        .instrs
        .extend(emit_current_scope_managed_releases(escaped.as_deref(), ssa));
    ssa.pop_scope();
    tail_value
}

fn exit_return(
    tail_id: &MirExprId,
    returned: &Option<MirExprId>,
    stmt_instrs: &[LlvmInstr],
    defer_lifo: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let escaped = returned.and_then(|value_id| direct_local_name(value_id, expr_map));
    let mut value = if let Some(value_id) = returned {
        emit_value_expr(*value_id, expr_map, ssa)
    } else {
        emit_unit_value(ssa)
    };
    if !stmt_instrs.is_empty() {
        let mut instrs = stmt_instrs.to_vec();
        instrs.append(&mut value.instrs);
        value.instrs = instrs;
    }
    if escaped.is_some() {
        retain_returned_value(returned, escaped.as_deref(), &mut value, expr_map, ssa);
    } else {
        promote_projection(returned, &mut value, expr_map, ssa);
    }
    emit_defer_lifo_instrs(defer_lifo, expr_map, ssa, &mut value.instrs);
    value
        .instrs
        .extend(emit_current_scope_managed_releases(escaped.as_deref(), ssa));
    value
        .instrs
        .push(LlvmInstr::Comment(format!("return expr#{tail_id}")));
    ssa.pop_scope();
    value
}

fn exit_propagate(
    tail_id: &MirExprId,
    expr: &MirExprId,
    stmt_instrs: &[LlvmInstr],
    defer_lifo: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let mut value = emit_value_expr(*expr, expr_map, ssa);
    if !stmt_instrs.is_empty() {
        let mut instrs = stmt_instrs.to_vec();
        instrs.append(&mut value.instrs);
        value.instrs = instrs;
    }
    emit_defer_lifo_instrs(defer_lifo, expr_map, ssa, &mut value.instrs);
    let escaped = direct_local_name(*expr, expr_map);
    value
        .instrs
        .extend(emit_current_scope_managed_releases(escaped.as_deref(), ssa));
    value
        .instrs
        .push(LlvmInstr::Comment(format!("propagate expr#{tail_id}")));
    ssa.pop_scope();
    value
}

fn exit_panic(
    tail_id: &MirExprId,
    argument: &Option<MirExprId>,
    stmt_instrs: &[LlvmInstr],
    defer_lifo: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let mut value = if let Some(arg_id) = argument {
        emit_value_expr(*arg_id, expr_map, ssa)
    } else {
        emit_unit_value(ssa)
    };
    if !stmt_instrs.is_empty() {
        let mut instrs = stmt_instrs.to_vec();
        instrs.append(&mut value.instrs);
        value.instrs = instrs;
    }
    emit_defer_lifo_instrs(defer_lifo, expr_map, ssa, &mut value.instrs);
    value
        .instrs
        .extend(emit_current_scope_managed_releases(None, ssa));
    value
        .instrs
        .push(LlvmInstr::Comment(format!("panic expr#{tail_id}")));
    ssa.pop_scope();
    value
}

fn try_exit(
    tail: &Option<MirExprId>,
    stmt_instrs: &[LlvmInstr],
    defer_lifo: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let tail_id = tail.as_ref()?;
    let tail_expr = expr_map.get(tail_id)?;
    match &tail_expr.kind {
        MirExprKind::Return { value } => Some(exit_return(
            tail_id,
            value,
            stmt_instrs,
            defer_lifo,
            expr_map,
            ssa,
        )),
        MirExprKind::Propagate { expr } => Some(exit_propagate(
            tail_id,
            expr,
            stmt_instrs,
            defer_lifo,
            expr_map,
            ssa,
        )),
        MirExprKind::Panic { argument } => Some(exit_panic(
            tail_id,
            argument,
            stmt_instrs,
            defer_lifo,
            expr_map,
            ssa,
        )),
        _ => None,
    }
}

fn promote_projection(
    tail: &Option<MirExprId>,
    tail_value: &mut EmittedValue,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) {
    // Record, tuple, and index projections borrow from the original aggregate. When one
    // leaves a block or function as its result, give the result its own owner before
    // releasing the original scope. A tail identifier transfers ownership as an escaping
    // local, so this step only applies to projections.
    if tail.is_some_and(|tail_id| {
        expr_map.get(&tail_id).is_some_and(|tail_expr| {
            !aggregate_projection_is_owned(tail_expr, expr_map, ssa)
                && matches!(
                    tail_expr.kind,
                    MirExprKind::FieldAccess { .. }
                        | MirExprKind::TupleAccess { .. }
                        | MirExprKind::Index { .. }
                )
        })
    }) {
        let source_ty = tail
            .and_then(|tail_id| expr_map.get(&tail_id))
            .map(|tail_expr| tail_expr.ty.as_str());
        if tail_value.ty == ssa.string_type() {
            tail_value
                .instrs
                .extend(emit_raw_string_owner_call(&tail_value.operand, true, ssa));
        } else {
            tail_value.instrs.extend(emit_managed_value_retain(
                &tail_value.operand,
                &tail_value.ty,
                source_ty,
                ssa,
            ));
        }
    }
}

fn coerce_result(
    expr_id: MirExprId,
    ty: &str,
    mut tail_value: EmittedValue,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let expected_ty = map_type_token_to_llvm(ty, ssa).unwrap_or_else(|| ssa.pointer_type());
    if tail_value.ty != expected_ty {
        let mut fallback = emit_typed_fallback_value(
            ssa,
            expected_ty,
            format!(
                "block expr#{expr_id} type mismatch {} -> fallback",
                tail_value.ty
            ),
        );
        let mut instrs = tail_value.instrs;
        instrs.append(&mut fallback.instrs);
        fallback.instrs = instrs;
        tail_value = fallback;
    }
    tail_value
}

fn retain_returned_value(
    tail: &Option<MirExprId>,
    escaped: Option<&str>,
    tail_value: &mut EmittedValue,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) {
    if tail_value.ty == ssa.string_type()
        && escaped.map_or_else(
            || {
                tail.is_some_and(|tail_id| {
                    expr_binding_requires_managed_retain(tail_id, expr_map, ssa)
                })
            },
            |name| raw_string_identifier_is_borrowed(name, ssa),
        )
    {
        tail_value
            .instrs
            .extend(emit_raw_string_owner_call(&tail_value.operand, true, ssa));
    } else if tail_value.ty == ssa.pointer_type() {
        let source_ty = tail
            .and_then(|tail_id| expr_map.get(&tail_id))
            .map(|tail_expr| tail_expr.ty.as_str());
        // 所有者を一人に限る値は、外側の変数から移す。残すと、変数と結果の両方が解放する。
        let moved = escaped.is_some_and(|name| {
            source_ty.is_some_and(|ty| {
                ssa.ctor_registry.owns_sync(ty)
                    || ssa.ctor_registry.owns_storage(ty)
                    || ssa.ctor_registry.owns_file(ty)
            }) && !ssa
                .scopes
                .last()
                .is_some_and(|scope| scope.contains_key(name))
                && ssa.relinquish_unique_local(name, &mut tail_value.instrs)
        });
        if moved {
            return;
        }
        if escaped.is_some_and(|name| {
            if source_ty.is_some_and(|ty| control_flow_result_is_owned(ty, ssa)) {
                !ssa.scopes
                    .last()
                    .is_some_and(|scope| scope.contains_key(name))
            } else {
                ssa.resolve_param(name).is_some()
            }
        }) {
            tail_value.instrs.extend(emit_returned_parameter_retain(
                &tail_value.operand,
                &tail_value.ty,
                source_ty,
                ssa,
            ));
        }
    }
}
